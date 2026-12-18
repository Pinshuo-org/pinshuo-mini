//! Computation of the routing table and capability status.
//!
//! [`compute`] and [`capability_status`] are pure functions: the input is each backend's most recent registration and observations,
//! and the output is the external status. The rules are as follows:
//! - Exactly one backend declares pinyin, and its protocol version is compatible: route to it. The status is that backend's health;
//!   when the transport is not connected it is unavailable, with the disconnect reason.
//! - Two or more backends declare pinyin: neither is routed to, and the status is unavailable (declaration conflict). One is never silently chosen.
//!   Mini connects only one pinyin backend and does no multi-backend merging.
//! - No backend declares it: if a backend with an incompatible protocol version declares it, the reason is protocol incompatibility; if some backend has not yet confirmed its capabilities,
//!   the reason is that backend's connection state; otherwise it is not registered.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use pinshuo_proto::engine::engine_service_client::EngineServiceClient;
use pinshuo_proto::engine::{GetCapabilitiesResponse, ProtocolVersion};
use pinshuo_proto::{Issue, ENGINE_PROTOCOL_MAJOR};
use tokio::sync::Notify;
use tonic::transport::Channel;

use crate::backend::Failure;
use crate::config::BackendConfig;
use crate::status::{BackendStatus, Capability, CapabilityStatus, ServiceState, Snapshot, StatusReason};

/// What the backend declared during capability discovery.
#[derive(Debug, Clone)]
pub(crate) struct Declaration {
    pub engine_id: String,
    /// The version the backend reports for itself (free-form); only for display and troubleshooting.
    pub engine_version: String,
    pub protocol_version: u32,
    pub protocol_minor: u32,
    /// Labels and annotations declared by the backend, kept as-is (including keys the Gateway does not recognize).
    pub labels: BTreeMap<String, String>,
    pub annotations: BTreeMap<String, String>,
    pub capabilities: BTreeSet<Capability>,
}

impl Declaration {
    /// Checks the declaration against the spec and returns the issues (for logging only).
    pub fn issues(&self) -> Vec<Issue> {
        let mut response = GetCapabilitiesResponse::new(self.engine_id.clone());
        response.protocol = Some(ProtocolVersion {
            major: self.protocol_version,
            minor: self.protocol_minor,
        });
        response.engine_version = self.engine_version.clone();
        response.labels = self.labels.clone().into_iter().collect();
        response.annotations = self.annotations.clone().into_iter().collect();
        response.validate()
    }

    pub fn compatible(&self) -> bool {
        self.protocol_version == ENGINE_PROTOCOL_MAJOR
    }

    pub fn declares(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }
}

/// The result of the backend's most recent health check (already mapped to the external status).
#[derive(Debug, Clone)]
pub(crate) struct Observed {
    pub state: ServiceState,
    pub reason: StatusReason,
    pub detail: String,
}

/// One backend in the registry.
pub(crate) struct Slot {
    pub id: String,
    pub address: String,
    /// `Some` when connected and capability discovery has completed; `None` after a disconnect.
    pub client: Option<EngineServiceClient<Channel>>,
    /// Connection generation: incremented for each new connection. A handle applies only to the generation in effect when it was created,
    /// so a failure on an old handle does not hurt a backend that has already reconnected.
    pub generation: u64,
    /// Wake-up signal dedicated to this connection. It is replaced after a disconnect, so wake-ups left over from the old connection do not affect the next one.
    pub wake: Arc<Notify>,
    /// The declaration from the most recent successful discovery. Kept after a disconnect.
    pub declaration: Option<Declaration>,
    /// The result of the most recent health check after connecting.
    pub health: Option<Observed>,
    /// The reason when not connected.
    pub down: Failure,
}

impl Slot {
    pub fn new(config: &BackendConfig) -> Self {
        Self {
            id: config.id.clone(),
            address: config.address.to_string(),
            client: None,
            generation: 0,
            wake: Arc::new(Notify::new()),
            declaration: None,
            health: None,
            down: Failure::new(StatusReason::Starting, "connecting to backend"),
        }
    }

    /// Declares the capability and has a compatible protocol version: takes part in routing and conflict checks.
    pub fn declares_usable(&self, capability: Capability) -> bool {
        self.declaration
            .as_ref()
            .is_some_and(|d| d.compatible() && d.declares(capability))
    }

    fn incompatible_declares(&self, capability: Capability) -> bool {
        self.declaration
            .as_ref()
            .is_some_and(|d| !d.compatible() && d.declares(capability))
    }
}

/// Computes all status.
pub(crate) fn compute(slots: &[Slot]) -> Snapshot {
    Snapshot {
        capabilities: Capability::ALL
            .into_iter()
            .map(|capability| capability_status(capability, slots))
            .collect(),
        backends: slots.iter().map(backend_status).collect(),
    }
}

/// Computes the status and route of one capability.
pub(crate) fn capability_status(capability: Capability, slots: &[Slot]) -> CapabilityStatus {
    let scoped: Vec<&Slot> = slots.iter().collect();
    let declarers: Vec<&Slot> = scoped
        .iter()
        .copied()
        .filter(|slot| slot.declares_usable(capability))
        .collect();

    let (state, reason, detail, route) = match declarers.as_slice() {
        [] => {
            if let Some(slot) = scoped
                .iter()
                .find(|slot| slot.incompatible_declares(capability))
            {
                (
                    ServiceState::Unavailable,
                    StatusReason::ProtocolMismatch,
                    slot.down.detail.clone(),
                    None,
                )
            } else if let Some(slot) = scoped.iter().find(|slot| slot.declaration.is_none()) {
                (
                    ServiceState::Unavailable,
                    slot.down.reason,
                    format!("backend {} has not confirmed its capabilities yet: {}", slot.id, slot.down.detail),
                    None,
                )
            } else {
                (
                    ServiceState::Unavailable,
                    StatusReason::NotConfigured,
                    "no registered backend declares this capability".to_string(),
                    None,
                )
            }
        }
        [slot] => {
            let (state, reason, detail) = if slot.client.is_none() {
                (
                    ServiceState::Unavailable,
                    slot.down.reason,
                    slot.down.detail.clone(),
                )
            } else {
                observed_or_starting(&slot.health)
            };
            (state, reason, detail, Some(slot.id.clone()))
        }
        many => {
            let ids: Vec<&str> = many.iter().map(|slot| slot.id.as_str()).collect();
            (
                ServiceState::Unavailable,
                StatusReason::Conflict,
                format!(
                    "backends {} all declare this capability; each capability may be provided by only one backend",
                    ids.join("、")
                ),
                None,
            )
        }
    };

    CapabilityStatus {
        capability,
        state,
        reason,
        detail,
        route,
    }
}

fn backend_status(slot: &Slot) -> BackendStatus {
    let (state, reason, detail) = if slot.client.is_none() {
        (
            ServiceState::Unavailable,
            slot.down.reason,
            slot.down.detail.clone(),
        )
    } else {
        observed_or_starting(&slot.health)
    };
    let declaration = slot.declaration.as_ref();
    BackendStatus {
        id: slot.id.clone(),
        address: slot.address.clone(),
        connected: slot.client.is_some(),
        engine_id: declaration.map(|d| d.engine_id.clone()),
        protocol_version: declaration.map(|d| d.protocol_version),
        protocol_minor: declaration.map(|d| d.protocol_minor),
        engine_version: declaration.map(|d| d.engine_version.clone()),
        labels: declaration.map(|d| d.labels.clone()).unwrap_or_default(),
        annotations: declaration.map(|d| d.annotations.clone()).unwrap_or_default(),
        capabilities: declaration
            .map(|d| d.capabilities.iter().copied().collect())
            .unwrap_or_default(),
        state,
        reason,
        detail,
    }
}

fn observed_or_starting(health: &Option<Observed>) -> (ServiceState, StatusReason, String) {
    match health {
        Some(observed) => (observed.state, observed.reason, observed.detail.clone()),
        None => (
            ServiceState::Unavailable,
            StatusReason::Starting,
            "checking health status".to_string(),
        ),
    }
}
