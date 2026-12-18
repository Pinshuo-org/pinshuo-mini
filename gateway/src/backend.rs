//! Connection, capability discovery, health checks and reconnection for one backend. Each backend has one background task.
//!
//! Every step has a timeout: connecting, GetCapabilities and GetHealth that time out count as failures and are never waited on indefinitely.
//! After a failure, reconnect with backoff until the backend recovers; after recovery, capabilities are discovered again and the backend returns to available.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use hyper_util::rt::TokioIo;
use pinshuo_proto::engine::engine_service_client::EngineServiceClient;
use pinshuo_proto::engine::{
    GetCapabilitiesRequest, GetCapabilitiesResponse, GetHealthRequest, GetHealthResponse,
    HealthReason, HealthState,
};
use pinshuo_proto::{Level, ENGINE_PROTOCOL_MAJOR};
use tokio::net::{TcpStream, UnixStream};
use tokio::sync::{oneshot, Notify};
use tonic::transport::{Channel, Endpoint, Uri};
use tonic::{Code, Response, Status};
use tower::service_fn;

use crate::config::{BackendAddress, BackendConfig};
use crate::gateway::Inner;
use crate::route::{Declaration, Observed};
use crate::status::{Capability, ServiceState, StatusReason};

/// The reason and description of one failure. The description contains no recognized text or pinyin content.
#[derive(Debug, Clone)]
pub(crate) struct Failure {
    pub reason: StatusReason,
    pub detail: String,
}

impl Failure {
    pub(crate) fn new(reason: StatusReason, detail: impl Into<String>) -> Self {
        Self {
            reason,
            detail: detail.into(),
        }
    }

    pub(crate) fn timeout(limit: Duration) -> Self {
        Self::new(
            StatusReason::Timeout,
            format!("request did not return within {} ms", limit.as_millis()),
        )
    }

    /// Converts a gRPC status into a failure. Only the status code is recorded, not the text returned by the backend.
    pub(crate) fn from_status(status: &Status) -> Self {
        match status.code() {
            Code::DeadlineExceeded => {
                Self::new(StatusReason::Timeout, "backend returned DEADLINE_EXCEEDED")
            }
            code if is_transport_code(code) => Self::new(
                StatusReason::Unreachable,
                format!("backend connection interrupted (gRPC {code:?})"),
            ),
            code => Self::new(StatusReason::Failed, format!("backend returned an error (gRPC {code:?})")),
        }
    }
}

/// These status codes indicate a transport-level failure: the connection must be dropped and re-established.
pub(crate) fn is_transport_code(code: Code) -> bool {
    matches!(
        code,
        Code::Unavailable | Code::Unknown | Code::Cancelled | Code::DeadlineExceeded
    )
}

/// The result obtained once discovery and the health check both pass.
pub(crate) struct Established {
    pub client: EngineServiceClient<Channel>,
    pub declaration: Declaration,
    pub health: Observed,
}

/// Main loop of the backend task. `ready` is sent when the first attempt ends (success or failure); the Gateway waits for it at startup.
pub(crate) async fn supervise(inner: Arc<Inner>, index: usize, ready: oneshot::Sender<()>) {
    let config = inner.config(index);
    let epoch = inner.epoch_counter(index);
    let mut ready = Some(ready);
    let mut backoff = Backoff::new(config.retry_initial(), config.retry_max());
    loop {
        match establish(&config, &epoch).await {
            Ok(established) if established.declaration.compatible() => {
                backoff.reset();
                log_declaration(&config.id, &established.declaration);
                let client = established.client.clone();
                let wake = inner.set_connected(
                    index,
                    established.client,
                    established.declaration,
                    established.health,
                );
                signal(&mut ready);
                // Health-check loop: when it returns, the reason for the disconnect has already been recorded.
                monitor(&inner, index, &config, client, &wake).await;
            }
            Ok(established) => {
                // Incompatible protocol version: record the declaration and the reason, do not route, and retry later (the backend may be upgraded).
                let detail = format!(
                    "backend {} uses engine protocol major version {}; the Gateway only supports major version {}",
                    established.declaration.engine_id,
                    established.declaration.protocol_version,
                    ENGINE_PROTOCOL_MAJOR
                );
                inner.set_incompatible(index, established.declaration, detail);
            }
            Err(failure) => inner.set_down(index, failure),
        }
        signal(&mut ready);
        tokio::time::sleep(backoff.next_delay()).await;
    }
}

/// After connecting, logs the backend's declaration: engine, version, protocol, labels and features, plus anything in it that is non-compliant or suspicious.
/// Only identifiers, versions and keys are logged, never recognized text or input content. The Gateway is lenient about declarations: problems are only logged, and the backend is not rejected.
fn log_declaration(id: &str, declaration: &Declaration) {
    let labels = join_pairs(declaration.labels.iter(), "=");
    let features = declaration
        .annotations
        .iter()
        .filter_map(|(key, value)| {
            key.strip_prefix("feature.pinshuo.dev/")
                .map(|name| format!("{name}={value}"))
        })
        .collect::<Vec<_>>()
        .join(",");
    eprintln!(
        "backend {id} connected: engine {}, version {}, protocol {}.{}, labels [{labels}], features [{features}]",
        declaration.engine_id,
        if declaration.engine_version.is_empty() {
            "not reported"
        } else {
            &declaration.engine_version
        },
        declaration.protocol_version,
        declaration.protocol_minor,
    );
    for issue in declaration.issues() {
        let level = match issue.level {
            Level::Error => "non-compliant",
            Level::Warn => "suspicious",
        };
        match &issue.key {
            Some(key) => eprintln!("backend {id} declaration {level}: {key}: {}", issue.message),
            None => eprintln!("backend {id} declaration {level}: {}", issue.message),
        }
    }
}

fn join_pairs<'a>(pairs: impl Iterator<Item = (&'a String, &'a String)>, sep: &str) -> String {
    pairs
        .map(|(key, value)| format!("{key}{sep}{value}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn signal(ready: &mut Option<oneshot::Sender<()>>) {
    if let Some(tx) = ready.take() {
        // It is normal for sending to fail when the receiver has already stopped waiting; ignore it.
        let _ = tx.send(());
    }
}

/// Periodic health check. Returns when the connection is no longer usable (the failure has been recorded), or when woken by a disconnect reported by a caller.
async fn monitor(
    inner: &Inner,
    index: usize,
    config: &BackendConfig,
    mut client: EngineServiceClient<Channel>,
    wake: &Notify,
) {
    let interval = config.health_interval();
    let limit = config.request_timeout();
    loop {
        tokio::select! {
            // The caller already found the disconnect during a request and recorded the reason; exit here and reconnect.
            _ = wake.notified() => return,
            _ = tokio::time::sleep(interval) => {}
        }
        match check_health(&mut client, limit).await {
            Ok(observed) => inner.set_health(index, observed),
            Err(failure) => {
                inner.set_down(index, failure);
                return;
            }
        }
    }
}

/// Establishes the connection, discovers capabilities and does one health check. Every step has a timeout.
async fn establish(config: &BackendConfig, epoch: &Arc<AtomicU64>) -> Result<Established, Failure> {
    let channel = match tokio::time::timeout(
        config.connect_timeout(),
        connect(&config.address, epoch.clone()),
    )
    .await
    {
        Ok(Ok(channel)) => channel,
        Ok(Err(detail)) => {
            return Err(Failure::new(
                StatusReason::Unreachable,
                format!("cannot connect to backend: {detail}"),
            ))
        }
        Err(_) => {
            return Err(Failure::new(
                StatusReason::Timeout,
                format!("connecting to backend took longer than {} ms", config.connect_timeout_ms),
            ))
        }
    };
    let mut client = EngineServiceClient::new(channel);
    let limit = config.request_timeout();
    let capabilities = bounded(limit, client.get_capabilities(GetCapabilitiesRequest {})).await?;
    let declaration = declaration_from(capabilities)?;
    let health = check_health(&mut client, limit).await?;
    Ok(Established {
        client,
        declaration,
        health,
    })
}

async fn check_health(
    client: &mut EngineServiceClient<Channel>,
    limit: Duration,
) -> Result<Observed, Failure> {
    let response = bounded(limit, client.get_health(GetHealthRequest {})).await?;
    Ok(observe_health(response))
}

/// Waits for one gRPC call, at most `limit`. Timeouts and status errors are both converted into failures.
async fn bounded<T>(
    limit: Duration,
    call: impl Future<Output = Result<Response<T>, Status>>,
) -> Result<T, Failure> {
    match tokio::time::timeout(limit, call).await {
        Ok(Ok(response)) => Ok(response.into_inner()),
        Ok(Err(status)) => Err(Failure::from_status(&status)),
        Err(_) => Err(Failure::timeout(limit)),
    }
}

/// Reads the parts of the declaration the Gateway needs. Lenient: unknown keys and unknown revisions are ignored;
/// only a different protocol major version is judged incompatible afterwards (see `Declaration::compatible`).
fn declaration_from(response: GetCapabilitiesResponse) -> Result<Declaration, Failure> {
    let capabilities = response
        .capabilities()
        .into_iter()
        .map(Capability::from_declared)
        .collect();
    Ok(Declaration {
        protocol_version: response.protocol_major(),
        protocol_minor: response.protocol_minor(),
        engine_version: response.engine_version.clone(),
        labels: response.labels.clone().into_iter().collect(),
        annotations: response.annotations.clone().into_iter().collect(),
        capabilities,
        engine_id: response.engine_id,
    })
}

/// Maps a health response to the external state. Unrecognized values are treated as unavailable; readiness is not assumed.
fn observe_health(response: GetHealthResponse) -> Observed {
    let reason = reason_of(response.reason);
    match HealthState::try_from(response.state) {
        Ok(HealthState::Ready) => Observed {
            state: ServiceState::Available,
            reason: StatusReason::None,
            detail: response.detail,
        },
        Ok(HealthState::Degraded) => Observed {
            state: ServiceState::Degraded,
            reason,
            detail: response.detail,
        },
        Ok(HealthState::Unavailable) => Observed {
            state: ServiceState::Unavailable,
            reason,
            detail: response.detail,
        },
        _ => Observed {
            state: ServiceState::Unavailable,
            reason: StatusReason::Other,
            detail: "backend returned an unknown health state".to_string(),
        },
    }
}

fn reason_of(raw: i32) -> StatusReason {
    match HealthReason::try_from(raw) {
        Ok(HealthReason::Starting) => StatusReason::Starting,
        Ok(HealthReason::Restarting) => StatusReason::Restarting,
        Ok(HealthReason::Failed) => StatusReason::Failed,
        Ok(HealthReason::DependencyMissing) => StatusReason::DependencyMissing,
        Ok(HealthReason::SlowResponse) => StatusReason::SlowResponse,
        _ => StatusReason::Other,
    }
}

/// Establishes the transport connection. Error messages only state the cause and do not include content returned by the backend.
///
/// The connector establishes the TCP or Unix socket connection itself (instead of handing it to tonic's default connector). Each successfully established new connection
/// increments `epoch` (see `Link::epoch`). tonic calls the connector again after a disconnect, so every transparent reconnect is counted.
/// TCP connections match tonic's default behavior: Nagle is disabled (`TCP_NODELAY`).
async fn connect(address: &BackendAddress, epoch: Arc<AtomicU64>) -> Result<Channel, String> {
    match address {
        BackendAddress::Tcp { host, port } => {
            let host = if host.contains(':') {
                format!("[{host}]")
            } else {
                host.clone()
            };
            let target = format!("{host}:{port}");
            let endpoint =
                Endpoint::from_shared(format!("http://{target}")).map_err(|e| e.to_string())?;
            endpoint
                .connect_with_connector(service_fn(move |_: Uri| {
                    let target = target.clone();
                    let epoch = epoch.clone();
                    async move {
                        let stream = TcpStream::connect(target).await?;
                        stream.set_nodelay(true)?;
                        epoch.fetch_add(1, Ordering::SeqCst);
                        Ok::<_, std::io::Error>(TokioIo::new(stream))
                    }
                }))
                .await
                .map_err(|e| e.to_string())
        }
        BackendAddress::Unix(path) => {
            let path = path.clone();
            Endpoint::from_static("http://pinshuo.backend")
                .connect_with_connector(service_fn(move |_: Uri| {
                    let path = path.clone();
                    let epoch = epoch.clone();
                    async move {
                        let stream = UnixStream::connect(path).await?;
                        epoch.fetch_add(1, Ordering::SeqCst);
                        Ok::<_, std::io::Error>(TokioIo::new(stream))
                    }
                }))
                .await
                .map_err(|e| e.to_string())
        }
    }
}

/// Exponential backoff: the first wait is `initial`, doubling afterwards up to the cap `max`. Reset after a successful connection.
struct Backoff {
    initial: Duration,
    max: Duration,
    next: Duration,
}

impl Backoff {
    fn new(initial: Duration, max: Duration) -> Self {
        Self {
            initial,
            max,
            next: initial,
        }
    }

    fn reset(&mut self) {
        self.next = self.initial;
    }

    fn next_delay(&mut self) -> Duration {
        let delay = self.next;
        self.next = (self.next * 2).min(self.max);
        delay
    }
}
