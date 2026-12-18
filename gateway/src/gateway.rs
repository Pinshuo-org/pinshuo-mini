//! Gateway handle: starts background tasks, queries and subscribes to status, and obtains a backend handle for a capability.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use pinshuo_proto::engine::engine_service_client::EngineServiceClient;
use tokio::sync::{oneshot, watch, Notify};
use tokio::task::JoinHandle;
use tonic::transport::Channel;

use crate::backend::{self, is_transport_code, Failure};
use crate::config::{BackendConfig, GatewayConfig};
use crate::error::{CallError, GatewayError};
use crate::route::{self, Declaration, Observed, Slot};
use crate::status::{Capability, CapabilityStatus, ServiceState, Snapshot, StatusReason};

/// A running Gateway. Dropping it stops all background tasks.
pub struct Gateway {
    inner: Arc<Inner>,
    rx: watch::Receiver<Snapshot>,
    tasks: Vec<JoinHandle<()>>,
    config: GatewayConfig,
}

/// The backend connection a capability is currently routed to: registration index, supervision generation and backend generation.
///
/// - `generation`: the number of times the supervision task has established a connection for this backend. Incremented on each reconnect after a health check or call detects a disconnect.
/// - `epoch`: the generation of this backend. Incremented for each new transport connection (TCP or Unix socket), by the connector (see `backend::connect`);
///   also incremented when a health check reports this backend unavailable (see `Inner::mark_unavailable`).
///   When tonic reconnects transparently between two calls, the supervision task does not know (it observes no disconnect), but the transport connection is necessarily rebuilt and the epoch necessarily increments.
///   So it can detect that "the backend restarted within a health-check interval" by itself, without relying on the health check seeing it as unavailable or on an instance identifier in the contract.
///   Even if the backend did not reconnect and only reported being unavailable, the epoch changes, so a composition does not continue on a recovered backend.
///
/// When the connection drops, reconnects, the backend becomes unavailable, or the capability becomes unavailable, it is no longer equal to a `Link` obtained earlier.
/// The frontend session (`frontend::pinyin`) uses it to decide whether its pinyin composition still belongs to the current connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Link {
    index: usize,
    generation: u64,
    epoch: u64,
}

/// Registry and status publishing. Background tasks update backend state through it; external code reads through it.
pub(crate) struct Inner {
    slots: Mutex<Vec<Slot>>,
    tx: watch::Sender<Snapshot>,
    configs: Vec<BackendConfig>,
    /// The epoch of each backend; the index is the same as the registration index. See [`Link::epoch`].
    epoch: Vec<Arc<AtomicU64>>,
}

impl Inner {
    pub(crate) fn lock(&self) -> MutexGuard<'_, Vec<Slot>> {
        // Code holding the lock never panics; even if it is poisoned, the registry contents are still valid, so take them directly.
        self.slots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn update(&self, index: usize, change: impl FnOnce(&mut Slot)) {
        let mut slots = self.lock();
        change(&mut slots[index]);
        let snapshot = route::compute(&slots);
        self.tx.send_replace(snapshot);
    }

    pub(crate) fn config(&self, index: usize) -> BackendConfig {
        self.configs[index].clone()
    }

    /// Epoch counter for a backend. Handed to the connector, which increments it for each new connection.
    pub(crate) fn epoch_counter(&self, index: usize) -> Arc<AtomicU64> {
        self.epoch[index].clone()
    }

    fn epoch_now(&self, index: usize) -> u64 {
        self.epoch[index].load(Ordering::SeqCst)
    }

    /// Incremented when a health check reports the backend unavailable. If the backend recovers on the same connection, the composition no longer belongs to it either.
    /// A disconnect, protocol incompatibility or call failure makes the supervision task re-establish the connection, and the connector increments the epoch; it is not counted again here.
    fn mark_unavailable(&self, index: usize) {
        self.epoch[index].fetch_add(1, Ordering::SeqCst);
    }

    /// Records a new connection and increments the epoch. Returns the wake-up signal dedicated to this connection, which is handed to the health-check loop.
    pub(crate) fn set_connected(
        &self,
        index: usize,
        client: EngineServiceClient<Channel>,
        declaration: Declaration,
        health: Observed,
    ) -> Arc<Notify> {
        let wake = Arc::new(Notify::new());
        self.update(index, |slot| {
            slot.generation += 1;
            slot.wake = wake.clone();
            slot.client = Some(client);
            slot.declaration = Some(declaration);
            slot.health = Some(health);
        });
        wake
    }

    pub(crate) fn set_health(&self, index: usize, health: Observed) {
        self.update(index, |slot| {
            // Accept a health result only while still connected; an old result after a disconnect does not overwrite the disconnect reason.
            if slot.client.is_some() {
                if health.state == ServiceState::Unavailable {
                    self.mark_unavailable(index);
                }
                slot.health = Some(health);
            }
        });
    }

    pub(crate) fn set_down(&self, index: usize, failure: Failure) {
        self.update(index, |slot| {
            slot.client = None;
            slot.health = None;
            slot.down = failure;
        });
    }

    pub(crate) fn set_incompatible(&self, index: usize, declaration: Declaration, detail: String) {
        self.update(index, |slot| {
            slot.client = None;
            slot.health = None;
            slot.declaration = Some(declaration);
            slot.down = Failure::new(StatusReason::ProtocolMismatch, detail);
        });
    }

    /// A caller found the backend disconnected or timed out during a request: marks it unavailable and wakes the health-check loop of that connection to reconnect.
    ///
    /// Applies only to the connection generation in effect when the handle was created. A mismatched generation means the backend has already reconnected, so this failure belongs to the old connection and is ignored;
    /// if the connection is already down, the state is already unavailable, so it is also ignored: the reason is not overwritten and no task is woken.
    pub(crate) fn report_failure(&self, index: usize, generation: u64, failure: Failure) {
        let mut slots = self.lock();
        let slot = &mut slots[index];
        if slot.generation != generation || slot.client.is_none() {
            return;
        }
        slot.client = None;
        slot.health = None;
        slot.down = failure;
        slot.wake.notify_one();
        self.tx.send_replace(route::compute(&slots));
    }
}

impl Gateway {
    /// Registers backends, starts the background tasks, and waits for each backend to complete its first attempt (success or failure).
    ///
    /// If a backend is temporarily unavailable, startup still succeeds; that backend's capabilities show as unavailable and recover automatically once it comes online.
    /// Returns [`GatewayError::Conflict`] if two backends declare the same capability.
    pub async fn start(config: GatewayConfig) -> Result<Gateway, GatewayError> {
        let slots: Vec<Slot> = config.backend.iter().map(Slot::new).collect();
        let (tx, rx) = watch::channel(route::compute(&slots));
        let epoch = (0..config.backend.len())
            .map(|_| Arc::new(AtomicU64::new(0)))
            .collect();
        let inner = Arc::new(Inner {
            slots: Mutex::new(slots),
            tx,
            configs: config.backend.clone(),
            epoch,
        });

        let mut gateway = Gateway {
            inner: inner.clone(),
            rx,
            tasks: Vec::new(),
            config,
        };
        let mut first_attempts = Vec::new();
        for index in 0..gateway.config.backend.len() {
            let (ready_tx, ready_rx) = oneshot::channel();
            gateway.tasks.push(tokio::spawn(backend::supervise(
                inner.clone(),
                index,
                ready_tx,
            )));
            first_attempts.push(ready_rx);
        }
        // Every attempt has a timeout, so this never waits forever. If the task ends abnormally the receiver gets an error, which is ignored.
        for attempt in first_attempts {
            let _ = attempt.await;
        }
        gateway.check_startup_conflicts()?;
        Ok(gateway)
    }

    fn check_startup_conflicts(&self) -> Result<(), GatewayError> {
        let slots = self.inner.lock();
        for capability in Capability::ALL {
            let ids: Vec<&str> = slots
                .iter()
                .filter(|slot| slot.declares_usable(capability))
                .map(|slot| slot.id.as_str())
                .collect();
            if ids.len() > 1 {
                let backends = ids.join("、");
                return Err(GatewayError::Conflict {
                    capability,
                    backends,
                });
            }
        }
        Ok(())
    }

    /// The configuration used at startup.
    pub fn config(&self) -> &GatewayConfig {
        &self.config
    }

    /// A snapshot of all current status.
    pub fn snapshot(&self) -> Snapshot {
        self.rx.borrow().clone()
    }

    /// The current status of one capability.
    pub fn capability(&self, capability: Capability) -> CapabilityStatus {
        // The snapshot always contains all capabilities, so this does not fail.
        self.snapshot()
            .capability(capability)
            .cloned()
            .unwrap_or(CapabilityStatus {
                capability,
                state: crate::status::ServiceState::Unavailable,
                reason: StatusReason::NotConfigured,
                detail: "status snapshot is missing this capability".to_string(),
                route: None,
            })
    }

    /// Subscribes to status changes. The receiver's `borrow` always gives the latest snapshot; `changed` returns when a new snapshot is available.
    pub fn subscribe(&self) -> watch::Receiver<Snapshot> {
        self.rx.clone()
    }

    /// The backend connection a capability currently lives on. Returns `None` when the capability is unavailable, has no route, or has no connection.
    ///
    /// Reads the registry only; makes no calls.
    pub(crate) fn link_for(&self, capability: Capability) -> Option<Link> {
        let slots = self.inner.lock();
        let status = route::capability_status(capability, &slots);
        if !status.usable() {
            return None;
        }
        let id = status.route?;
        let index = slots.iter().position(|slot| slot.id == id)?;
        let slot = &slots[index];
        slot.client.as_ref()?;
        Some(Link {
            index,
            generation: slot.generation,
            epoch: self.inner.epoch_now(index),
        })
    }

    /// Obtains the client handle of the backend for a capability. Returns an error when the capability is unavailable (any state other than degraded).
    pub fn backend_for(&self, capability: Capability) -> Result<BackendHandle, GatewayError> {
        let slots = self.inner.lock();
        let status = route::capability_status(capability, &slots);
        let unavailable = || GatewayError::Unavailable {
            capability,
            reason: status.reason,
            detail: status.detail.clone(),
        };
        if !status.usable() {
            return Err(unavailable());
        }
        let id = status.route.clone().ok_or_else(unavailable)?;
        let index = slots
            .iter()
            .position(|slot| slot.id == id)
            .ok_or_else(unavailable)?;
        let client = slots[index].client.clone().ok_or_else(unavailable)?;
        Ok(BackendHandle {
            index,
            generation: slots[index].generation,
            epoch: self.inner.epoch_now(index),
            id,
            client,
            timeout: self.inner.configs[index].request_timeout(),
            inner: self.inner.clone(),
        })
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// The client handle of one backend. Calls run with a timeout through [`BackendHandle::call`].
pub struct BackendHandle {
    index: usize,
    /// The connection generation when the handle was created. If the backend reconnects later, failures on this handle no longer affect the new connection.
    generation: u64,
    /// The backend epoch when the handle was created (see [`Link::epoch`]).
    epoch: u64,
    id: String,
    client: EngineServiceClient<Channel>,
    timeout: Duration,
    inner: Arc<Inner>,
}

impl BackendHandle {
    /// Backend identifier.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Request timeout.
    pub fn request_timeout(&self) -> Duration {
        self.timeout
    }

    /// The connection the handle corresponds to. Compared with the result of [`Gateway::link_for`] to tell whether the connection has changed since the handle was obtained.
    pub(crate) fn link(&self) -> Link {
        Link {
            index: self.index,
            generation: self.generation,
            epoch: self.epoch,
        }
    }

    /// The generated gRPC client. The value is a copy and may be used freely.
    pub fn client(&self) -> EngineServiceClient<Channel> {
        self.client.clone()
    }

    /// Runs one backend call with a timeout.
    ///
    /// - Timeout: returns [`CallError::Timeout`]; the backend's capability is marked unavailable (reason: timeout), and the background task reconnects.
    /// - Transport-level failure (unavailable, connection interrupted, etc.): returns [`CallError::Status`]; the capability is marked unavailable and the background task reconnects.
    /// - Other gRPC errors are only returned to the caller and do not change the capability state.
    ///
    /// Business errors (for example ENGINE_UNAVAILABLE returned by the engine) are in the response and are interpreted by the caller; they are not handled here.
    pub async fn call<T, F>(&self, request: F) -> Result<T, CallError>
    where
        F: Future<Output = Result<T, tonic::Status>>,
    {
        match tokio::time::timeout(self.timeout, request).await {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(status)) => {
                let code = status.code();
                if is_transport_code(code) {
                    self.inner.report_failure(
                        self.index,
                        self.generation,
                        Failure::from_status(&status),
                    );
                }
                Err(CallError::Status {
                    backend: self.id.clone(),
                    code,
                })
            }
            Err(_) => {
                self.inner.report_failure(
                    self.index,
                    self.generation,
                    Failure::timeout(self.timeout),
                );
                Err(CallError::Timeout {
                    backend: self.id.clone(),
                    after: self.timeout,
                })
            }
        }
    }
}
