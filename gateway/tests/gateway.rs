//! Gateway 核心的集成测试:登记、能力发现、健康状态、超时、协议不兼容、冲突、断线重连。
//!
//! 两种后端:
//! - 万象后端 + `MockIme`(真实的 `EngineService` 实现,不需要 librime):验证与真后端的发现和调用。
//! - 脚本化后端 [`Scripted`]:测试里随时改它的声明、健康和延迟,用来触发万象后端不容易触发的情况
//!   (协议主版本不同、响应变慢、声明冲突)。
//!
//! 所有等待都有上限(`WAIT`),状态变化用订阅等,不靠固定 sleep。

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
// 脚本化后端
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Script {
    protocol_major: u32,
    declare_pinyin: bool,
    health: HealthState,
    health_reason: HealthReason,
    /// 回答 GetHealth 之前先等这么久。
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
        Err(Status::unimplemented("脚本化后端不处理按键"))
    }

    async fn pinyin_select(
        &self,
        _: Request<PinyinSelectRequest>,
    ) -> Result<Response<PinyinSelectResponse>, Status> {
        Err(Status::unimplemented("脚本化后端不处理选词"))
    }

    async fn pinyin_reset(
        &self,
        _: Request<PinyinResetRequest>,
    ) -> Result<Response<PinyinResetResponse>, Status> {
        Err(Status::unimplemented("脚本化后端不处理重置"))
    }

    async fn pinyin_candidates(
        &self,
        _: Request<PinyinCandidatesRequest>,
    ) -> Result<Response<PinyinCandidatesResponse>, Status> {
        Err(Status::unimplemented("脚本化后端不处理读深"))
    }
}

/// 一个在回环 TCP 上监听的脚本化后端。丢弃或 `stop` 后端口释放,可以在同一端口重新 `start_at`。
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
        let listener = TcpListener::bind(addr).await.expect("绑定回环端口");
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

    /// 停止服务并等端口释放。
    async fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }

    /// 在同一个端口上重新开始服务,脚本保持。
    async fn restart(&mut self, name: &str) {
        self.stop().await;
        let again = Self::start_at(name, self.addr, self.script.clone()).await;
        self.stop = again.stop;
        self.task = again.task;
    }
}

// ---------------------------------------------------------------------------
// 万象后端(MockIme)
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
        .expect("启动万象后端");
    Wanxiang { server, engine, path }
}

// ---------------------------------------------------------------------------
// 配置与等待
// ---------------------------------------------------------------------------

/// 测试用的短时间配置:请求 200 毫秒超时,健康检查 50 毫秒一次,重连 20 到 100 毫秒。
fn config(backends: &[(&str, &str)]) -> GatewayConfig {
    let mut text = String::from("[gateway]\nlisten = \"unix:/tmp/pinshuo-test-gateway.sock\"\n");
    for (id, address) in backends {
        text.push_str(&format!(
            "[[backend]]\nid = \"{id}\"\naddress = \"{address}\"\nrequest_timeout_ms = 200\n\
             connect_timeout_ms = 500\nhealth_interval_ms = 50\nretry_initial_ms = 20\nretry_max_ms = 100\n"
        ));
    }
    GatewayConfig::from_toml_str(&text).expect("测试配置有效")
}

/// 等到某能力的状态满足条件,返回那一刻的状态。超过 `WAIT` 就 panic 并带上最后的状态。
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
                .expect("快照包含拼音");
            if ok(&status) {
                return status;
            }
            updates.changed().await.expect("Gateway 仍在运行");
        }
    })
    .await;
    match result {
        Ok(status) => status,
        Err(_) => panic!("等待「{what}」超时,最后状态 {:?}", gateway.capability(Capability::Pinyin)),
    }
}

async fn wait_available(gateway: &Gateway) -> CapabilityStatus {
    wait_capability(gateway, "拼音可用", |s| s.state == ServiceState::Available).await
}

async fn wait_unavailable(gateway: &Gateway, reason: StatusReason) -> CapabilityStatus {
    wait_capability(gateway, &format!("拼音不可用({reason:?})"), |s| {
        s.state == ServiceState::Unavailable && s.reason == reason
    })
    .await
}

/// 等到 Gateway 看到某后端断开(未连接)。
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
            updates.changed().await.expect("Gateway 仍在运行");
        }
    })
    .await
    .unwrap_or_else(|_| panic!("等待后端 {id} 断开超时"));
}

fn sock(dir: &tempfile::TempDir, name: &str) -> PathBuf {
    dir.path().join(name)
}

fn unix_address(path: &std::path::Path) -> String {
    format!("unix:{}", path.display())
}

// ---------------------------------------------------------------------------
// 登记与能力发现(万象后端)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn discovers_pinyin_from_a_ready_wanxiang_backend() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, true).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .expect("启动 Gateway");

    // 启动返回时已完成第一次连接和发现。
    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Available);
    assert_eq!(status.reason, StatusReason::None);
    assert_eq!(status.route.as_deref(), Some("wanxiang"));
    assert!(status.usable());

    let snapshot = gateway.snapshot();
    assert_eq!(snapshot.capabilities.len(), 1, "mini 只有拼音一种能力");
    let backend_status = snapshot.backend("wanxiang").expect("登记了 wanxiang");
    assert!(backend_status.connected);
    assert_eq!(backend_status.state, ServiceState::Available);
    assert_eq!(backend_status.capabilities, vec![Capability::Pinyin]);
    assert_eq!(backend_status.protocol_version, Some(1));
    assert!(backend_status.engine_id.as_deref().is_some_and(|id| !id.is_empty()));
    assert_eq!(
        backend_status.labels.get("pinshuo.dev/kind").map(String::as_str),
        Some("ime"),
        "声明里的标签原样保留"
    );
    assert!(
        backend_status.annotations.contains_key("feature.pinshuo.dev/pinyin"),
        "声明里的特性注解原样保留"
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

    let handle = gateway.backend_for(Capability::Pinyin).expect("拼音可用时有句柄");
    assert_eq!(handle.id(), "wanxiang");
    assert_eq!(handle.request_timeout(), Duration::from_millis(200));

    let mut client = handle.client();
    let health = handle
        .call(async { client.get_health(GetHealthRequest {}).await.map(|r| r.into_inner()) })
        .await
        .expect("调用成功");
    assert_eq!(health.state, HealthState::Ready as i32);
}

#[tokio::test]
async fn starting_backend_is_unavailable_until_the_engine_attaches() {
    let dir = tempfile::tempdir().unwrap();
    let backend = wanxiang_at(sock(&dir, "wanxiang.sock"), 0, false).await;
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&backend.path))]))
        .await
        .expect("后端启动中时 Gateway 仍然启动");

    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::Starting);
    assert_eq!(status.route.as_deref(), Some("wanxiang"), "声明了拼音,所以有路由,只是暂不可用");
    match gateway.backend_for(Capability::Pinyin) {
        Err(GatewayError::Unavailable { capability, reason, .. }) => {
            assert_eq!(capability, Capability::Pinyin);
            assert_eq!(reason, StatusReason::Starting);
        }
        Err(other) => panic!("应报能力不可用,实际 {other:?}"),
        Ok(_) => panic!("后端没就绪时不应给出句柄"),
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
    assert_eq!(status.detail, "缺少 librime", "后端给的说明原样带出");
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
// 连接失败与恢复
// ---------------------------------------------------------------------------

#[tokio::test]
async fn unreachable_backend_does_not_block_startup_and_recovers_when_it_appears() {
    let dir = tempfile::tempdir().unwrap();
    let path = sock(&dir, "wanxiang.sock");
    let gateway = Gateway::start(config(&[("wanxiang", &unix_address(&path))]))
        .await
        .expect("后端还没起来时 Gateway 也能启动");

    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::Unreachable);
    assert_eq!(status.route, None, "没有确认过能力,没有路由");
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

    backend.server.shutdown().await.expect("关闭后端");
    let status = wait_capability(&gateway, "后端断开后不可用", |s| {
        s.state == ServiceState::Unavailable
    })
    .await;
    assert!(
        matches!(status.reason, StatusReason::Unreachable | StatusReason::Timeout),
        "断开原因应是连不上或超时,实际 {:?}",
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
        .expect("状态变化会通知订阅者")
        .expect("Gateway 仍在运行");
    let snapshot: Snapshot = updates.borrow().clone();
    assert_eq!(
        snapshot.capability(Capability::Pinyin).unwrap().state,
        ServiceState::Unavailable
    );
}

// ---------------------------------------------------------------------------
// 超时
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
    // 健康检查间隔拉长,确保这次不可用来自调用超时,不是健康检查。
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
        other => panic!("应报超时,实际 {:?}", other.map(|_| ())),
    }
    assert!(
        started.elapsed() < Duration::from_millis(550),
        "超时按配置的 200 毫秒返回,不等后端的 600 毫秒"
    );

    // 调用失败立即反映到状态里(不等下一次健康检查)。
    let status = gateway.capability(Capability::Pinyin);
    assert_eq!(status.state, ServiceState::Unavailable);
    assert_eq!(status.reason, StatusReason::Timeout);

    // 后端恢复后监督任务重连,能力回到可用。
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
        other => panic!("应返回 gRPC 错误,实际 {:?}", other.map(|_| ())),
    }
    assert_eq!(
        gateway.capability(Capability::Pinyin).state,
        ServiceState::Available,
        "非传输层的 gRPC 错误只返回给调用方,不让能力变成不可用"
    );
}

// ---------------------------------------------------------------------------
// 协议版本、声明冲突、没有声明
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
    assert_eq!(status.route, None, "协议不兼容的后端不参与路由");
    assert!(status.detail.contains('2'), "说明里带后端的主版本:{}", status.detail);
    assert!(gateway.backend_for(Capability::Pinyin).is_err());
    let backend_status = gateway.snapshot().backend("fake").cloned().unwrap();
    assert!(!backend_status.connected);
    assert_eq!(backend_status.protocol_version, Some(2), "仍然显示它声明的版本,方便排查");

    // 后端升级回兼容的主版本后,Gateway 重试时接受它。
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
            assert!(backends.contains('a') && backends.contains('b'), "冲突说明点名两个后端:{backends}");
        }
        Err(other) => panic!("应报声明冲突,实际 {other:?}"),
        Ok(_) => panic!("两个后端都声明拼音,启动应失败"),
    }
}

#[tokio::test]
async fn a_second_declarer_appearing_later_makes_the_capability_conflict() {
    let a = Scripted::start("a", Script::default()).await;
    let mut b = Scripted::start("b", Script::default()).await;
    b.stop().await; // b 先不在线,启动时只有 a 声明拼音
    let gateway = Gateway::start(config(&[("a", &a.address()), ("b", &b.address())]))
        .await
        .expect("启动时只有一个声明者");
    assert_eq!(gateway.capability(Capability::Pinyin).route.as_deref(), Some("a"));

    b.restart("b").await;
    let status = wait_unavailable(&gateway, StatusReason::Conflict).await;
    assert_eq!(status.route, None, "冲突时不静默选一个");
    assert!(status.detail.contains('a') && status.detail.contains('b'));
    assert!(gateway.backend_for(Capability::Pinyin).is_err());

    // b 改成不声明拼音再上线,冲突解除。先等 Gateway 看到 b 断开:
    // 重启快于一次健康检查间隔时,tonic 会透明重连,监督任务不知情,也就不会重新读声明。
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
    assert!(backend_status.connected, "后端本身是通的,只是没有声明拼音");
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
    // 发送端随 Gateway 一起释放:订阅者收到"已关闭",而不是永远等下去。
    let closed = tokio::time::timeout(WAIT, async {
        loop {
            if updates.changed().await.is_err() {
                return;
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "Gateway 丢弃后订阅应当结束");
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
