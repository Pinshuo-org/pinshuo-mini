//! Integration tests for the Gateway core: registration, capability discovery, health status, timeouts, protocol incompatibility, conflicts, and disconnect/reconnect.
//!
//! Two kinds of backends:
//! - The wanxiang backend + `MockIme` (a real `EngineService` implementation, no librime needed): verifies discovery and calls against a real backend.
//! - Scripted backend [`Scripted`]: the test can change its declaration, health and latency at any time, to trigger cases the wanxiang backend cannot easily produce
//!   (different protocol major versions, slow responses, declaration conflicts).
//!
//! All waits are bounded (`WAIT`); status changes are awaited through subscriptions, not fixed sleeps.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pinshuo_backend_wanxiang::engine::{Engine, EngineConfig, Health};
use pinshuo_backend_wanxiang::mock::MockIme;
use pinshuo_backend_wanxiang::{start, ListenAddr, WanxiangServer};
use pinshuo_gateway::{
    CallError, Capability, CapabilityStatus, Gateway, GatewayConfig, GatewayError, ServiceState,
    Snapshot, StatusReason,
};
use pinshuo_proto::engine::engine_service_server::{EngineService, EngineServiceServer};
use pinshuo_proto::engine::{
    GetCapabilitiesRequest, GetCapabilitiesResponse, GetHealthRequest, GetHealthResponse,
    HealthReason, HealthState, PinyinCandidatesRequest, PinyinCandidatesResponse,
    PinyinKeyRequest, PinyinKeyResponse, PinyinResetRequest, PinyinResetResponse,
    PinyinSelectRequest, PinyinSelectResponse, ProtocolVersion,
};
use pinshuo_proto::Capability as Declared;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::transport::Server;
use tonic::{Request, Response, Status};

const WAIT: Duration = Duration::from_secs(8);

// ---------------------------------------------------------------------------
// Scripted backend
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Script {
    protocol_major: u32,
    declare_pinyin: bool,
    health: HealthState,
    health_reason: HealthReason,
    /// How long to wait before answering GetHealth.
    health_delay: Duration,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            protocol_major: 1,
            declare_pinyin: true,
            health: HealthState::Ready,
            health_reason: HealthReason::None,
            health_delay: Duration::ZERO,
        }
    }
}

struct ScriptedService {
    name: String,
    script: Arc<Mutex<Script>>,
}

impl ScriptedService {
    fn script(&self) -> Script {
        self.script.lock().unwrap().clone()
    }
}

#[tonic::async_trait]
impl EngineService for ScriptedService {
    async fn get_capabilities(
        &self,
        _: Request<GetCapabilitiesRequest>,
    ) -> Result<Response<GetCapabilitiesResponse>, Status> {
        let script = self.script();
        let mut response = GetCapabilitiesResponse::new(self.name.clone());
        response.protocol = Some(ProtocolVersion {
            major: script.protocol_major,
            minor: 0,
        });
        if script.declare_pinyin {
            response = response.with_capability(Declared::Pinyin);
        }
        Ok(Response::new(response))
    }

    async fn get_health(
        &self,
        _: Request<GetHealthRequest>,
    ) -> Result<Response<GetHealthResponse>, Status> {
        let script = self.script();
        if !script.health_delay.is_zero() {
            tokio::time::sleep(script.health_delay).await;
        }
        Ok(Response::new(GetHealthResponse {
            state: script.health as i32,
            reason: script.health_reason as i32,
            detail: String::new(),
        }))
    }

    async fn pinyin_key(
        &self,
        _: Request<PinyinKeyRequest>,
    ) -> Result<Response<PinyinKeyResponse>, Status> {
        Err(Status::unimplemented("scripted backend does not handle keys"))
    }

    async fn pinyin_select(
        &self,
        _: Request<PinyinSelectRequest>,
    ) -> Result<Response<PinyinSelectResponse>, Status> {
        Err(Status::unimplemented("scripted backend does not handle selection"))
    }

    async fn pinyin_reset(
        &self,
        _: Request<PinyinResetRequest>,
    ) -> Result<Response<PinyinResetResponse>, Status> {
        Err(Status::unimplemented("scripted backend does not handle reset"))
    }

    async fn pinyin_candidates(
        &self,
        _: Request<PinyinCandidatesRequest>,
    ) -> Result<Response<PinyinCandidatesResponse>, Status> {
        Err(Status::unimplemented("scripted backend does not handle reading depth"))
    }
}

/// A scripted backend listening on loopback TCP. Dropping it or calling `stop` releases the port, and `start_at` can restart it on the same port.
struct Scripted {
    addr: SocketAddr,
    script: Arc<Mutex<Script>>,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl Scripted {
    async fn start(name: &str, script: Script) -> Self {
        Self::start_at(name, "127.0.0.1:0".parse().unwrap(), Arc::new(Mutex::new(script))).await
    }

    async fn start_at(name: &str, addr: SocketAddr, script: Arc<Mutex<Script>>) -> Self {
        let listener = TcpListener::bind(addr).await.expect("bind loopback port");
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let service = ScriptedService {
            name: name.to_string(),
            script: script.clone(),
        };
        let task = tokio::spawn(async move {
            let _ = Server::builder()
                .add_service(EngineServiceServer::new(service))
                .serve_with_incoming_shutdown(TcpListenerStream::new(listener), async {
                    let _ = stopped.await;
                })
                .await;
        });
        Self {
            addr,
            script,
            stop: Some(stop),
            task: Some(task),
        }
    }

    fn address(&self) -> String {
        format!("tcp:{}", self.addr)
    }

    fn set(&self, change: impl FnOnce(&mut Script)) {
        change(&mut self.script.lock().unwrap());
    }

    /// Stops the service and waits for the port to be released.
    async fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }

    /// Restarts the service on the same port; the script is kept.
    async fn restart(&mut self, name: &str) {
        self.stop().await;
        let again = Self::start_at(name, self.addr, self.script.clone()).await;
        self.stop = again.stop;
        self.task = again.task;
    }
}

// ---------------------------------------------------------------------------
// Wanxiang backend (MockIme)
// ---------------------------------------------------------------------------

struct Wanxiang {
    server: WanxiangServer,
    engine: Arc<Engine>,
    path: PathBuf,
}

async fn wanxiang_at(path: PathBuf, depth_pages: u32, attach: bool) -> Wanxiang {
    let engine = Arc::new(Engine::new(EngineConfig {
        candidate_depth_pages: depth_pages,
        ..EngineConfig::default()
    }));
    if attach {
        engine.attach(Arc::new(MockIme::new()));
    }
    let server = start(ListenAddr::Unix(path.clone()), engine.clone())
        .await
        .expect("start wanxiang backend");
    Wanxiang { server, engine, path }
}

// ---------------------------------------------------------------------------
// Configuration and waiting
// ---------------------------------------------------------------------------

/// Short-timeout test configuration: 200 ms request timeout, health check every 50 ms, reconnect delay 20 to 100 ms.
fn config(backends: &[(&str, &str)]) -> GatewayConfig {
    let mut text = String::from("[gateway]\nlisten = \"unix:/tmp/pinshuo-test-gateway.sock\"\n");
    for (id, address) in backends {
        text.push_str(&format!(
            "[[backend]]\nid = \"{id}\"\naddress = \"{address}\"\nrequest_timeout_ms = 200\n\
             connect_timeout_ms = 500\nhealth_interval_ms = 50\nretry_initial_ms = 20\nretry_max_ms = 100\n"
        ));
    }
    GatewayConfig::from_toml_str(&text).expect("test configuration is valid")
}

/// Waits until a capability's status satisfies the condition and returns the status at that moment. Panics with the last status after `WAIT`.
async fn wait_capability(
    gateway: &Gateway,
    what: &str,
    mut ok: impl FnMut(&CapabilityStatus) -> bool,
) -> CapabilityStatus {
    let mut updates = gateway.subscribe();
    let result = tokio::time::timeout(WAIT, async {
        loop {
            let status = updates
                .borrow_and_update()
                .capability(Capability::Pinyin)
                .cloned()
                .expect("snapshot includes pinyin");
            if ok(&status) {
                return status;
            }
            updates.changed().await.expect("Gateway still running");
        }
    })
    .await;
    match result {
        Ok(status) => status,
        Err(_) => panic!("timed out waiting for '{what}', last status {:?}", gateway.capability(Capability::Pinyin)),
    }
}

async fn wait_available(gateway: &Gateway) -> CapabilityStatus {
    wait_capability(gateway, "pinyin available", |s| s.state == ServiceState::Available).await
}

async fn wait_unavailable(gateway: &Gateway, reason: StatusReason) -> CapabilityStatus {
    wait_capability(gateway, &format!("pinyin unavailable ({reason:?})"), |s| {
        s.state == ServiceState::Unavailable && s.reason == reason
    })
    .await
}

/// Waits until the Gateway sees a backend disconnect (not connected).
async fn wait_backend_down(gateway: &Gateway, id: &str) {
    let mut updates = gateway.subscribe();
    tokio::time::timeout(WAIT, async {
        loop {
            let down = updates
                .borrow_and_update()
                .backend(id)
                .is_some_and(|backend| !backend.connected);
            if down {
                return;
            }
            updates.changed().await.expect("Gateway still running");
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for backend {id} to disconnect"));
}

fn sock(dir: &tempfile::TempDir, name: &str) -> PathBuf {
    dir.path().join(name)
}

fn unix_address(path: &std::path::Path) -> String {
    format!("unix:{}", path.display())
}

// ---------------------------------------------------------------------------
// Registration and capability discovery (wanxiang backend)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn discovers_pinyin_from_a_ready_wanxiang_backend() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, true).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .expect("start Gateway");

    // The first connection and discovery have completed by the time startup returns.
    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Available);
    assert_eq!(status.reason, StatusReason::None);
    assert_eq!(status.route.as_deref(), Some("wanxiang"));
    assert!(status.usable());

    let snapshot = gateway.snapshot();
    assert_eq!(snapshot.capabilities.len(), 1, "mini has only one capability, pinyin");
    let backend_status = snapshot.backend("wanxiang").expect("wanxiang is registered");
    assert!(backend_status.connected);
    assert_eq!(backend_status.state, ServiceState::Available);
    assert_eq!(backend_status.capabilities, vec![Capability::Pinyin]);
    assert_eq!(backend_status.protocol_version, Some(1));
    assert!(backend_status.engine_id.as_deref().is_some_and(|id| !id.is_empty()));
    assert_eq!(
        backend_status.labels.get("pinshuo.dev/kind").map(String::as_str),
        Some("ime"),
        "declared labels are kept as-is"
    );
    assert!(
        backend_status.annotations.contains_key("feature.pinshuo.dev/pinyin"),
        "declared feature annotations are kept as-is"
    );
    assert_eq!(snapshot.backend("nope"), None);
}

#[tokio::test]
async fn backend_handle_calls_the_real_backend() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, true).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .unwrap();

    let handle = gateway.backend_for(Capability::Pinyin).expect("a handle exists when pinyin is available");
    assert_eq!(handle.id(), "wanxiang");
    assert_eq!(handle.request_timeout(), Duration::from_millis(200));

    let mut client = handle.client();
    let health = handle
        .call(async { client.get_health(GetHealthRequest {}).await.map(|r| r.into_inner()) })
        .await
        .expect("call succeeded");
    assert_eq!(health.state, HealthState::Ready as i32);
}

#[tokio::test]
async fn starting_backend_is_unavailable_until_the_engine_attaches() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, false).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .expect("Gateway still starts while the backend is starting");

    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::Starting);
    assert_eq!(status.route.as_deref(), Some("wanxiang"), "pinyin is declared, so there is a route; it is only temporarily unavailable");
    match gateway.backend_for(Capability::Pinyin) {
        Err(GatewayError::Unavailable { capability, reason, .. }) => {
            assert_eq!(capability, Capability::Pinyin);
            assert_eq!(reason, StatusReason::Starting);
        }
        Err(other) => panic!("expected capability unavailable, got {other:?}"),
        Ok(_) => panic!("no handle should be given while the backend is not ready"),
    }

    backend.engine.attach(Arc::new(MockIme::new()));
    backend.engine.set_health(Health::Ready);
    let status = wait_available(&gateway).await;
    assert_eq!(status.route.as_deref(), Some("wanxiang"));
    assert!(gateway.backend_for(Capability::Pinyin).is_ok());
}

#[tokio::test]
async fn missing_dependency_is_reported_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, false).await;
    backend
        .engine
        .set_health(Health::DependencyMissing("缺少 librime".to_string()));
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .unwrap();

    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::DependencyMissing);
    assert_eq!(status.detail, "缺少 librime", "the detail given by the backend is passed through unchanged");
}

#[tokio::test]
async fn backend_health_changes_are_followed() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, true).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .unwrap();
    assert_eq!(gateway.capability(Capability::Pinyin).state, ServiceState::Available);

    backend.engine.set_health(Health::Failed("引擎崩溃".to_string()));
    let status = wait_unavailable(&gateway, StatusReason::Failed).await;
    assert_eq!(status.detail, "引擎崩溃");

    backend.engine.set_health(Health::Ready);
    wait_available(&gateway).await;
}

// ---------------------------------------------------------------------------
// Connection failures and recovery
// ---------------------------------------------------------------------------

#[tokio::test]
async fn unreachable_backend_does_not_block_startup_and_recovers_when_it_appears() {
    let dir = tempfile::tempdir().unwrap();
    let path = sock(&dir, "wanxiang.sock");
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&path))]))
        .await
        .expect("Gateway can start before the backend is up");

    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::Unreachable);
    assert_eq!(status.route, None, "capabilities not yet confirmed, so no route");
    let backend_status = gateway.snapshot().backend("wanxiang").cloned().unwrap();
    assert!(!backend_status.connected);
    assert_eq!(backend_status.engine_id, None);

    let _backend = wanxiang_at(path, 0, true).await;
    let status = wait_available(&gateway).await;
    assert_eq!(status.route.as_deref(), Some("wanxiang"));
}

#[tokio::test]
async fn reconnects_after_the_backend_goes_away_and_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = sock(&dir, "wanxiang.sock");
    let backend = wanxiang_at(path.clone(), 0, true).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&path))]))
        .await
        .unwrap();
    assert_eq!(gateway.capability(Capability::Pinyin).state, ServiceState::Available);

    backend.server.shutdown().await.expect("shut down backend");
    let status = wait_capability(&gateway, "unavailable after backend disconnect", |s| {
        s.state == ServiceState::Unavailable
    })
    .await;
    assert!(
        matches!(status.reason, StatusReason::Unreachable | StatusReason::Timeout),
        "the disconnect reason should be unreachable or timeout, got {:?}",
        status.reason
    );
    assert!(gateway.backend_for(Capability::Pinyin).is_err());
    assert!(!gateway.snapshot().backend("wanxiang").unwrap().connected);

    let _again = wanxiang_at(path, 0, true).await;
    wait_available(&gateway).await;
    assert!(gateway.snapshot().backend("wanxiang").unwrap().connected);
    assert!(gateway.backend_for(Capability::Pinyin).is_ok());
}

#[tokio::test]
async fn subscribers_see_state_changes() {
    let mut backend = Scripted::start("fake", Script::default()).await;
    let gateway = Gateway::start(config(&[("fake", &backend.address())])).await.unwrap();
    let mut updates = gateway.subscribe();
    updates.borrow_and_update();

    backend.stop().await;
    tokio::time::timeout(WAIT, updates.changed())
        .await
        .expect("status changes notify subscribers")
        .expect("Gateway still running");
    let snapshot: Snapshot = updates.borrow().clone();
    assert_eq!(
        snapshot.capability(Capability::Pinyin).unwrap().state,
        ServiceState::Unavailable
    );
}

// ---------------------------------------------------------------------------
// Timeouts
// ---------------------------------------------------------------------------

#[tokio::test]
async fn slow_health_check_marks_the_capability_unavailable_then_recovers() {
    let backend = Scripted::start("fake", Script::default()).await;
    let gateway = Gateway::start(config(&[("fake", &backend.address())])).await.unwrap();
    assert_eq!(gateway.capability(Capability::Pinyin).state, ServiceState::Available);

    backend.set(|s| s.health_delay = Duration::from_millis(600));
    wait_unavailable(&gateway, StatusReason::Timeout).await;

    backend.set(|s| s.health_delay = Duration::ZERO);
    wait_available(&gateway).await;
}

#[tokio::test]
async fn a_call_that_times_out_marks_the_backend_unavailable_and_recovers() {
    let backend = Scripted::start("fake", Script::default()).await;
    // Lengthen the health-check interval, so this unavailability comes from the call timeout and not from a health check.
    let mut cfg = config(&[("fake", &backend.address())]);
    cfg.backend[0].health_interval_ms = 3_000;
    let gateway = Gateway::start(cfg).await.unwrap();
    assert_eq!(gateway.capability(Capability::Pinyin).state, ServiceState::Available);

    let handle = gateway.backend_for(Capability::Pinyin).unwrap();
    backend.set(|s| s.health_delay = Duration::from_millis(600));
    let mut client = handle.client();
    let started = std::time::Instant::now();
    let result = handle
        .call(async { client.get_health(GetHealthRequest {}).await })
        .await;
    match result {
        Err(CallError::Timeout { backend, after }) => {
            assert_eq!(backend, "fake");
            assert_eq!(after, Duration::from_millis(200));
        }
        other => panic!("expected a timeout, got {:?}", other.map(|_| ())),
    }
    assert!(
        started.elapsed() < Duration::from_millis(550),
        "the timeout returns after the configured 200 ms, not waiting for the backend's 600 ms"
    );

    // A failed call is reflected in the status immediately (without waiting for the next health check).
    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::Timeout);

    // After the backend recovers, the supervision task reconnects and the capability returns to available.
    backend.set(|s| s.health_delay = Duration::ZERO);
    wait_available(&gateway).await;
}

#[tokio::test]
async fn business_errors_do_not_change_the_status() {
    let backend = Scripted::start("fake", Script::default()).await;
    let gateway = Gateway::start(config(&[("fake", &backend.address())])).await.unwrap();
    let handle = gateway.backend_for(Capability::Pinyin).unwrap();
    let mut client = handle.client();
    let result = handle
        .call(async { client.pinyin_reset(PinyinResetRequest::default()).await })
        .await;
    match result {
        Err(CallError::Status { backend, code }) => {
            assert_eq!(backend, "fake");
            assert_eq!(code, tonic::Code::Unimplemented);
        }
        other => panic!("expected a gRPC error, got {:?}", other.map(|_| ())),
    }
    assert_eq!(
        gateway.capability(Capability::Pinyin).state,
        ServiceState::Available,
        "a non-transport gRPC error is only returned to the caller and does not make the capability unavailable"
    );
}

// ---------------------------------------------------------------------------
// Protocol version, declaration conflicts, no declaration
// ---------------------------------------------------------------------------

#[tokio::test]
async fn incompatible_protocol_major_is_not_routed_and_recovers_after_upgrade() {
    let backend = Scripted::start(
        "fake",
        Script {
            protocol_major: 2,
            ..Script::default()
        },
    )
    .await;
    let gateway = Gateway::start(config(&[("fake", &backend.address())])).await.unwrap();

    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::ProtocolMismatch);
    assert_eq!(status.route, None, "a backend with an incompatible protocol does not take part in routing");
    assert!(status.detail.contains('2'), "the detail includes the backend's major version: {}", status.detail);
    assert!(gateway.backend_for(Capability::Pinyin).is_err());
    let backend_status = gateway.snapshot().backend("fake").cloned().unwrap();
    assert!(!backend_status.connected);
    assert_eq!(backend_status.protocol_version, Some(2), "still shows the version it declares, for troubleshooting");

    // After the backend is upgraded back to a compatible major version, the Gateway accepts it on retry.
    backend.set(|s| s.protocol_major = 1);
    let status = wait_available(&gateway).await;
    assert_eq!(status.route.as_deref(), Some("fake"));
}

#[tokio::test]
async fn two_backends_declaring_pinyin_is_a_startup_conflict() {
    let a = Scripted::start("a", Script::default()).await;
    let b = Scripted::start("b", Script::default()).await;
    let result = Gateway::start(config(&[("a", &a.address()), ("b", &b.address())])).await;
    match result {
        Err(GatewayError::Conflict { capability, backends }) => {
            assert_eq!(capability, Capability::Pinyin);
            assert!(backends.contains('a') && backends.contains('b'), "the conflict detail names both backends: {backends}");
        }
        Err(other) => panic!("expected a declaration conflict, got {other:?}"),
        Ok(_) => panic!("both backends declare pinyin, so startup should fail"),
    }
}

#[tokio::test]
async fn a_second_declarer_appearing_later_makes_the_capability_conflict() {
    let a = Scripted::start("a", Script::default()).await;
    let mut b = Scripted::start("b", Script::default()).await;
    b.stop().await; // b is offline at first, so only a declares pinyin at startup
    let gateway = Gateway::start(config(&[("a", &a.address()), ("b", &b.address())]))
        .await
        .expect("only one declarer at startup");
    assert_eq!(gateway.capability(Capability::Pinyin).route.as_deref(), Some("a"));

    b.restart("b").await;
    let status = wait_unavailable(&gateway, StatusReason::Conflict).await;
    assert_eq!(status.route, None, "on conflict, one is never silently chosen");
    assert!(status.detail.contains('a') && status.detail.contains('b'));
    assert!(gateway.backend_for(Capability::Pinyin).is_err());

    // b is changed to not declare pinyin and comes back online, which resolves the conflict. First wait for the Gateway to see b disconnect:
    // When a restart is faster than one health-check interval, tonic reconnects transparently; the supervision task does not know, so it does not re-read the declaration.
    b.stop().await;
    wait_backend_down(&gateway, "b").await;
    b.set(|s| s.declare_pinyin = false);
    b.restart("b").await;
    let status = wait_available(&gateway).await;
    assert_eq!(status.route.as_deref(), Some("a"));
}

#[tokio::test]
async fn backend_without_pinyin_leaves_the_capability_not_configured() {
    let backend = Scripted::start(
        "fake",
        Script {
            declare_pinyin: false,
            ..Script::default()
        },
    )
    .await;
    let gateway = Gateway::start(config(&[("fake", &backend.address())])).await.unwrap();

    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::NotConfigured);
    assert_eq!(status.route, None);
    let backend_status = gateway.snapshot().backend("fake").cloned().unwrap();
    assert!(backend_status.connected, "the backend itself is reachable; it just does not declare pinyin");
    assert!(backend_status.capabilities.is_empty());
}

#[tokio::test]
async fn dropping_the_gateway_stops_its_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, true).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .unwrap();
    let mut updates = gateway.subscribe();
    drop(gateway);
    // The sender is released together with the Gateway: subscribers receive "closed" instead of waiting forever.
    let closed = tokio::time::timeout(WAIT, async {
        loop {
            if updates.changed().await.is_err() {
                return;
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "subscriptions should end after the Gateway is dropped");
}

#[tokio::test]
async fn snapshot_converts_to_the_client_protocol_overview() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, true).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .unwrap();
    let overview = gateway.snapshot().to_overview();
    assert_eq!(overview.protocol_version, pinshuo_proto::CLIENT_PROTOCOL_VERSION);
    assert_eq!(overview.capabilities.len(), 1);
    let pinyin = &overview.capabilities[0];
    assert_eq!(pinyin.state, pinshuo_proto::client::ServiceState::Available as i32);
    assert!(pinyin.usable);
    assert_eq!(overview.backends.len(), 1);
    assert_eq!(overview.backends[0].backend_id, "wanxiang");
    assert!(overview.backends[0].connected);
}
