//! 前端服务(`pinshuo.client.v1.ClientService`)的集成测试:`cargo test -p pinshuo-gateway --test frontend`。
//!
//! 全部经真的 gRPC 客户端(回环 TCP 和 Unix socket 各有测试)对"真 Gateway + 万象后端 + MockIme"调用。
//! 后端用万象后端自带的 MockIme,不依赖 librime 和万象数据,在没有 librime 的机器上也能跑。
//! 断言都写了具体取值。所有等待都有上限(`WAIT`),状态变化用订阅等,不靠固定 sleep。

use std::net::SocketAddr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hyper_util::rt::TokioIo;
use pinshuo_backend_wanxiang::engine::{Engine, EngineConfig, Health};
use pinshuo_backend_wanxiang::ime::Ime;
use pinshuo_backend_wanxiang::mock::MockIme;
use pinshuo_backend_wanxiang::{start, ListenAddr, WanxiangServer};
use pinshuo_gateway::{
    Capability, CapabilityStatus, FrontendError, FrontendListener, FrontendServer, Gateway,
    GatewayConfig, ListenAddress,
};
use pinshuo_proto::client as pb;
use pinshuo_proto::client::client_service_client::ClientServiceClient;
use pinshuo_proto::client::{
    ClientError, ClientErrorCode, PageDirection, PinyinOutcome, PinyinResult,
};
use tokio::net::UnixStream;
use tonic::transport::{Channel, Endpoint, Uri};
use tower::service_fn;

const WAIT: Duration = Duration::from_secs(8);
const BACKEND_ID: &str = "wanxiang";

type Client = ClientServiceClient<Channel>;

// 虚拟键码(Windows 虚拟键码)。
const VK_SPACE: u32 = 0x20;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_DIGIT_2: u32 = 0x32;
const VK_DIGIT_5: u32 = 0x35;
const VK_DIGIT_6: u32 = 0x36;

// ---------------------------------------------------------------------------
// 后端、Gateway、前端的搭建
// ---------------------------------------------------------------------------

/// 一个万象后端(MockIme)。可以停止,再在同一地址启动。
struct Backend {
    engine: Arc<Engine>,
    ime: Arc<MockIme>,
    server: Option<WanxiangServer>,
    addr: SocketAddr,
}

impl Backend {
    /// 在指定回环地址启动一个已就绪的后端。地址为 `127.0.0.1:0` 时由系统分配。
    async fn ready(addr: &str) -> Self {
        let backend = Self::starting(addr).await;
        backend.engine.attach(backend.ime.clone());
        backend
    }

    /// 启动后端,但输入法还没挂上:健康状态为启动中。
    async fn starting(addr: &str) -> Self {
        let engine = Arc::new(Engine::new(EngineConfig::default()));
        let ime = Arc::new(MockIme::new());
        let server = start(
            ListenAddr::Tcp(addr.parse().expect("回环地址")),
            engine.clone(),
        )
        .await
        .expect("启动万象后端");
        let ListenAddr::Tcp(addr) = server.addr().clone() else {
            panic!("回环 TCP 监听应返回 tcp 地址");
        };
        Self {
            engine,
            ime,
            server: Some(server),
            addr,
        }
    }

    fn address(&self) -> String {
        self.addr.to_string()
    }

    /// 停止后端(关闭监听和连接),端口随之释放。
    async fn stop(&mut self) {
        if let Some(server) = self.server.take() {
            server.shutdown().await.expect("关闭后端");
        }
    }

    /// 后端里仍在组合中的输入法会话数。MockIme 的会话编号从 1 开始,这里扫描一段足够大的编号范围。
    fn composing_sessions(&self) -> usize {
        (1..=256u64)
            .filter(|id| self.ime.context(*id).is_some_and(|ctx| ctx.composing))
            .count()
    }
}

/// 一个指向 `backend` 的 Gateway。配置里的超时较短,健康检查间隔由参数给出。
async fn start_gateway(backend: &str, health_interval_ms: u64) -> Arc<Gateway> {
    let text = format!(
        "[gateway]\nlisten = \"tcp:127.0.0.1:1\"\n\n[[backend]]\nid = \"{BACKEND_ID}\"\n\
         address = \"tcp:{backend}\"\nrequest_timeout_ms = 300\nconnect_timeout_ms = 500\n\
         health_interval_ms = {health_interval_ms}\nretry_initial_ms = 20\nretry_max_ms = 100\n"
    );
    let config = GatewayConfig::from_toml_str(&text).expect("测试配置有效");
    Arc::new(Gateway::start(config).await.expect("启动 Gateway"))
}

/// 在回环 TCP 上提供前端服务(地址由系统分配)。
async fn serve_tcp(gateway: Arc<Gateway>) -> (FrontendServer, SocketAddr) {
    let listener = FrontendListener::bind(&ListenAddress::Tcp("127.0.0.1:0".parse().unwrap()))
        .await
        .expect("绑定回环 TCP");
    let addr = listener.local_addr().expect("实际地址");
    (listener.serve(gateway), addr)
}

/// 在 Unix socket 上提供前端服务。
async fn serve_unix(gateway: Arc<Gateway>, path: &Path) -> FrontendServer {
    let listener = FrontendListener::bind(&ListenAddress::Unix(path.to_path_buf()))
        .await
        .expect("绑定 unix socket");
    listener.serve(gateway)
}

async fn tcp_client(addr: SocketAddr) -> Client {
    ClientServiceClient::connect(format!("http://{addr}"))
        .await
        .expect("连接前端")
}

async fn unix_client(path: &Path) -> Client {
    let path: PathBuf = path.to_path_buf();
    let channel = Endpoint::from_static("http://pinshuo.frontend")
        .connect_with_connector(service_fn(move |_: Uri| {
            let path = path.clone();
            async move { Ok::<_, std::io::Error>(TokioIo::new(UnixStream::connect(path).await?)) }
        }))
        .await
        .expect("连接 unix socket");
    ClientServiceClient::new(channel)
}

/// 一个没有人在听的回环地址:连接会被拒绝。
fn dead_address() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("绑定临时端口");
    let addr = listener.local_addr().expect("临时端口地址");
    drop(listener);
    addr.to_string()
}

// ---------------------------------------------------------------------------
// 等待(都有上限)
// ---------------------------------------------------------------------------

/// 等到拼音能力的状态满足条件。
async fn wait_capability(gateway: &Gateway, what: &str, ok: impl Fn(&CapabilityStatus) -> bool) {
    let mut updates = gateway.subscribe();
    let result = tokio::time::timeout(WAIT, async {
        loop {
            let done = updates
                .borrow_and_update()
                .capability(Capability::Pinyin)
                .is_some_and(&ok);
            if done {
                return;
            }
            updates.changed().await.expect("Gateway 仍在运行");
        }
    })
    .await;
    if result.is_err() {
        panic!(
            "等待「{what}」超时,最后状态 {:?}",
            gateway.capability(Capability::Pinyin)
        );
    }
}

async fn wait_available(gateway: &Gateway) {
    wait_capability(gateway, "拼音可用", |s| s.usable()).await;
}

async fn wait_unavailable(gateway: &Gateway) {
    wait_capability(gateway, "拼音不可用", |s| !s.usable()).await;
}

/// 等到 Gateway 看到后端断开。
async fn wait_backend_down(gateway: &Gateway) {
    let mut updates = gateway.subscribe();
    let result = tokio::time::timeout(WAIT, async {
        loop {
            let down = updates
                .borrow_and_update()
                .backend(BACKEND_ID)
                .is_some_and(|backend| !backend.connected);
            if down {
                return;
            }
            updates.changed().await.expect("Gateway 仍在运行");
        }
    })
    .await;
    assert!(result.is_ok(), "等待后端断开超时");
}

// ---------------------------------------------------------------------------
// 协议调用
// ---------------------------------------------------------------------------

fn code_of(error: &ClientError) -> ClientErrorCode {
    ClientErrorCode::try_from(error.code).expect("错误码应有效")
}

fn key(virtual_key: u32) -> Option<pb::KeyEvent> {
    Some(pb::KeyEvent {
        virtual_key,
        modifiers: None,
    })
}

fn letter(c: char) -> u32 {
    c.to_ascii_uppercase() as u32
}

/// 打开会话。成功返回会话 id。
async fn open(client: &mut Client) -> Result<String, ClientError> {
    let response = client
        .open_session(pb::OpenSessionRequest {
            frontend_id: "test".to_string(),
        })
        .await
        .expect("OpenSession 的 gRPC 调用")
        .into_inner();
    match response.outcome.expect("应有 outcome") {
        pb::open_session_response::Outcome::Result(result) => {
            assert_eq!(result.protocol_version, 1, "客户端协议版本");
            Ok(result.session_id)
        }
        pb::open_session_response::Outcome::Error(error) => Err(error),
    }
}

async fn close(client: &mut Client, session: &str) -> Result<(), ClientError> {
    let response = client
        .close_session(pb::CloseSessionRequest {
            session_id: session.to_string(),
        })
        .await
        .expect("CloseSession 的 gRPC 调用")
        .into_inner();
    match response.outcome.expect("应有 outcome") {
        pb::close_session_response::Outcome::Result(()) => Ok(()),
        pb::close_session_response::Outcome::Error(error) => Err(error),
    }
}

async fn press(
    client: &mut Client,
    session: &str,
    virtual_key: u32,
) -> Result<PinyinResult, ClientError> {
    press_event(client, session, key(virtual_key)).await
}

async fn press_event(
    client: &mut Client,
    session: &str,
    key: Option<pb::KeyEvent>,
) -> Result<PinyinResult, ClientError> {
    let response = client
        .pinyin_key(pb::PinyinKeyRequest {
            session_id: session.to_string(),
            key,
        })
        .await
        .expect("PinyinKey 的 gRPC 调用")
        .into_inner();
    match response.outcome.expect("应有 outcome") {
        pb::pinyin_key_response::Outcome::Result(result) => Ok(result),
        pb::pinyin_key_response::Outcome::Error(error) => Err(error),
    }
}

/// 逐个字母输入,返回最后一次的结果。任何一次失败都让测试失败。
async fn type_text(client: &mut Client, session: &str, text: &str) -> PinyinResult {
    let mut last = None;
    for c in text.chars() {
        last = Some(
            press(client, session, letter(c))
                .await
                .unwrap_or_else(|e| panic!("字母应被处理,实际错误码 {:?}", code_of(&e))),
        );
    }
    last.expect("至少一个字母")
}

async fn page(
    client: &mut Client,
    session: &str,
    direction: PageDirection,
) -> Result<pb::CandidatePage, ClientError> {
    let response = client
        .pinyin_page(pb::PinyinPageRequest {
            session_id: session.to_string(),
            direction: direction as i32,
        })
        .await
        .expect("PinyinPage 的 gRPC 调用")
        .into_inner();
    match response.outcome.expect("应有 outcome") {
        pb::pinyin_page_response::Outcome::Page(page) => Ok(page),
        pb::pinyin_page_response::Outcome::Error(error) => Err(error),
    }
}

async fn select(
    client: &mut Client,
    session: &str,
    index_in_page: u32,
    snapshot: u64,
) -> Result<PinyinResult, ClientError> {
    let response = client
        .pinyin_select(pb::PinyinSelectRequest {
            session_id: session.to_string(),
            index_in_page,
            snapshot,
        })
        .await
        .expect("PinyinSelect 的 gRPC 调用")
        .into_inner();
    match response.outcome.expect("应有 outcome") {
        pb::pinyin_select_response::Outcome::Result(result) => Ok(result),
        pb::pinyin_select_response::Outcome::Error(error) => Err(error),
    }
}

async fn reset(client: &mut Client, session: &str) -> Result<(), ClientError> {
    let response = client
        .pinyin_reset(pb::PinyinResetRequest {
            session_id: session.to_string(),
        })
        .await
        .expect("PinyinReset 的 gRPC 调用")
        .into_inner();
    match response.outcome.expect("应有 outcome") {
        pb::pinyin_reset_response::Outcome::Result(()) => Ok(()),
        pb::pinyin_reset_response::Outcome::Error(error) => Err(error),
    }
}

/// 页里的候选文字,便于断言。
fn texts(page: &pb::CandidatePage) -> Vec<&str> {
    page.texts.iter().map(String::as_str).collect()
}

/// 结果里的候选页。组合中的结果必须带候选页。
fn page_of(result: &PinyinResult) -> &pb::CandidatePage {
    result.page.as_ref().expect("组合中的结果应带候选页")
}

/// 打开一个会话,并把 "ni" 打进去,返回会话 id。`ni` 在万象的小词表里有 7 个候选。
async fn session_with_ni(client: &mut Client) -> String {
    let session = open(client).await.expect("打开会话");
    let result = type_text(client, &session, "ni").await;
    assert_eq!(result.code, PinyinOutcome::Composing as i32);
    session
}

// ---------------------------------------------------------------------------
// 会话
// ---------------------------------------------------------------------------

#[tokio::test]
async fn opens_and_closes_a_session_over_tcp() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;

    let session = open(&mut client).await.expect("打开会话");
    assert_eq!(session.len(), 32, "会话 id 是 16 字节的十六进制");
    assert!(session.chars().all(|c| c.is_ascii_hexdigit()));

    close(&mut client, &session).await.expect("关闭会话");
    let again = close(&mut client, &session)
        .await
        .expect_err("已关闭的会话不能再关");
    assert_eq!(code_of(&again), ClientErrorCode::UnknownSession);
    assert_eq!(again.message, "会话不存在或已关闭");
}

#[tokio::test]
async fn unix_socket_serves_pinyin_and_is_private_to_the_user() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("front.sock");
    let front = serve_unix(gateway.clone(), &path).await;
    assert_eq!(front.socket_path(), Some(path.as_path()));
    let mode = std::fs::metadata(&path)
        .expect("socket 文件")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "socket 只允许本用户连接");

    let mut client = unix_client(&path).await;
    let session = session_with_ni(&mut client).await;
    let result = press(&mut client, &session, letter('h'))
        .await
        .expect("字母");
    assert_eq!(result.preedit, "nih");
    assert_eq!(result.code, PinyinOutcome::Composing as i32);
}

// ---------------------------------------------------------------------------
// 拼音:按键、翻页、选词、重置
// ---------------------------------------------------------------------------

#[tokio::test]
async fn typing_pinyin_returns_the_first_page_of_candidates() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;
    let session = open(&mut client).await.expect("打开会话");

    let first = press(&mut client, &session, letter('n')).await.expect("n");
    assert_eq!(first.code, PinyinOutcome::Composing as i32);
    assert_eq!(first.preedit, "n");
    assert!(!first.composition_lost);

    let result = press(&mut client, &session, letter('i')).await.expect("i");
    assert_eq!(result.code, PinyinOutcome::Composing as i32);
    assert_eq!(result.preedit, "ni");
    assert_eq!(result.cursor, 2, "光标在预编辑末尾");
    let candidates = page_of(&result);
    assert_eq!(texts(candidates), vec!["你", "尼", "泥", "呢", "拟"]);
    assert_eq!(candidates.page_index, 0);
    assert_eq!(candidates.page_count, 2);
    assert_eq!(candidates.page_size, 5);
    assert_eq!(candidates.total, 7);
    assert_eq!(candidates.highlight_in_page, 0);
    assert!(candidates.snapshot > 0, "快照号由 Gateway 回传");
}

#[tokio::test]
async fn paging_moves_the_page_and_the_highlight() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;
    let session = session_with_ni(&mut client).await;

    let next = page(&mut client, &session, PageDirection::Next)
        .await
        .expect("下一页");
    assert_eq!(next.page_index, 1);
    assert_eq!(next.page_count, 2);
    assert_eq!(texts(&next), vec!["逆", "倪"]);
    assert_eq!(next.highlight_in_page, 0, "翻页后高亮在新页的第一项");

    let prev = page(&mut client, &session, PageDirection::Previous)
        .await
        .expect("上一页");
    assert_eq!(prev.page_index, 0);
    assert_eq!(texts(&prev), vec!["你", "尼", "泥", "呢", "拟"]);

    // 按 PgDn 键也翻页,结果里带候选页。
    let by_key = press(&mut client, &session, VK_NEXT).await.expect("PgDn");
    assert_eq!(by_key.code, PinyinOutcome::Composing as i32);
    assert_eq!(page_of(&by_key).page_index, 1);
    assert_eq!(page_of(&by_key).highlight_in_page, 0);

    // 按 PgUp 键回到上一页。
    let up_by_key = press(&mut client, &session, VK_PRIOR).await.expect("PgUp");
    assert_eq!(page_of(&up_by_key).page_index, 0);
    assert_eq!(
        texts(page_of(&up_by_key)),
        vec!["你", "尼", "泥", "呢", "拟"]
    );
}

#[tokio::test]
async fn selecting_a_candidate_commits_it_and_clears_the_composition() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;
    let session = open(&mut client).await.expect("打开会话");
    let typed = type_text(&mut client, &session, "nihao").await;
    // 整段匹配的排前面,之后是前缀匹配的候选(见 MockIme 的词表)。
    assert_eq!(
        texts(page_of(&typed)),
        vec!["你好", "拟好", "你", "尼", "泥"]
    );
    let snapshot = page_of(&typed).snapshot;

    let committed = select(&mut client, &session, 0, snapshot)
        .await
        .expect("选词");
    assert_eq!(committed.code, PinyinOutcome::Committed as i32);
    assert_eq!(committed.commit_text, "你好");
    assert_eq!(committed.preedit, "");
    assert!(committed.page.is_none(), "上屏后没有候选页");

    // 组合已清空:空格没有可上屏的候选,交还应用。
    let after = press(&mut client, &session, VK_SPACE).await.expect("空格");
    assert_eq!(after.code, PinyinOutcome::Unhandled as i32);
}

#[tokio::test]
async fn space_and_digit_keys_commit_the_highlighted_or_numbered_candidate() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;

    // 空格上屏高亮项:第一个候选。
    let session = session_with_ni(&mut client).await;
    let space = press(&mut client, &session, VK_SPACE).await.expect("空格");
    assert_eq!(space.code, PinyinOutcome::Committed as i32);
    assert_eq!(space.commit_text, "你");

    // 数字 2 上屏当前页的第二个候选。
    let session = session_with_ni(&mut client).await;
    let digit = press(&mut client, &session, VK_DIGIT_2)
        .await
        .expect("数字 2");
    assert_eq!(digit.code, PinyinOutcome::Committed as i32);
    assert_eq!(digit.commit_text, "尼");

    // 数字 5 上屏当前页的第五个候选。
    let session = session_with_ni(&mut client).await;
    let digit = press(&mut client, &session, VK_DIGIT_5)
        .await
        .expect("数字 5");
    assert_eq!(digit.commit_text, "拟");

    // 数字 6  在组合中交还应用,组合不变。
    let session = session_with_ni(&mut client).await;
    let six = press(&mut client, &session, VK_DIGIT_6)
        .await
        .expect("数字 6");
    assert_eq!(six.code, PinyinOutcome::Unhandled as i32);
    assert_eq!(six.preedit, "ni", "交还应用时组合不变");
    assert_eq!(page_of(&six).total, 7);

    // 带 Ctrl 的按键交还应用,组合不变。
    let ctrl = press_event(
        &mut client,
        &session,
        Some(pb::KeyEvent {
            virtual_key: letter('a'),
            modifiers: Some(pb::Modifiers {
                control: true,
                ..Default::default()
            }),
        }),
    )
    .await
    .expect("Ctrl+A");
    assert_eq!(ctrl.code, PinyinOutcome::Unhandled as i32);
    assert_eq!(ctrl.preedit, "ni");
}

#[tokio::test]
async fn reset_clears_the_composition() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;
    let session = session_with_ni(&mut client).await;

    reset(&mut client, &session).await.expect("重置");
    // 组合已清空:没有候选页可翻,空格交还应用。
    let paged = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("没有候选");
    assert_eq!(code_of(&paged), ClientErrorCode::StaleCandidates);
    let space = press(&mut client, &session, VK_SPACE).await.expect("空格");
    assert_eq!(space.code, PinyinOutcome::Unhandled as i32);
    // 重置后仍可以开始新的组合。
    let fresh = type_text(&mut client, &session, "ma").await;
    assert_eq!(fresh.preedit, "ma");
}

#[tokio::test]
async fn bad_requests_and_stale_candidates_are_clear_errors() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;

    // 不存在的会话与空会话标识。
    let unknown = press(&mut client, "deadbeef", letter('n'))
        .await
        .expect_err("不存在的会话");
    assert_eq!(code_of(&unknown), ClientErrorCode::UnknownSession);
    let empty = press(&mut client, "", letter('n'))
        .await
        .expect_err("空会话标识");
    assert_eq!(code_of(&empty), ClientErrorCode::InvalidRequest);
    assert_eq!(empty.message, "会话标识为空");

    let session = open(&mut client).await.expect("打开会话");
    // 缺失按键、虚拟键码越界。
    let missing = press_event(&mut client, &session, None)
        .await
        .expect_err("缺少按键");
    assert_eq!(code_of(&missing), ClientErrorCode::InvalidRequest);
    assert_eq!(missing.message, "缺少按键");
    let out_of_range = press(&mut client, &session, 0)
        .await
        .expect_err("虚拟键码 0");
    assert_eq!(code_of(&out_of_range), ClientErrorCode::InvalidRequest);

    // 没有组合时选词与翻页:候选已过期。
    let select_none = select(&mut client, &session, 0, 0)
        .await
        .expect_err("没有组合");
    assert_eq!(code_of(&select_none), ClientErrorCode::StaleCandidates);
    let page_none = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("没有组合");
    assert_eq!(code_of(&page_none), ClientErrorCode::StaleCandidates);

    // 有组合时:快照不对是过期;下标超出当前页是无效候选;翻页方向未指定是请求错误。
    let typed = session_with_ni(&mut client).await;
    let typed_page = page(&mut client, &typed, PageDirection::Next)
        .await
        .expect("翻页");
    let stale = select(&mut client, &typed, 0, typed_page.snapshot + 1000)
        .await
        .expect_err("快照不对");
    assert_eq!(code_of(&stale), ClientErrorCode::StaleCandidates);
    let out_of_page = select(&mut client, &typed, 5, 0)
        .await
        .expect_err("下标 5 超出一页");
    assert_eq!(code_of(&out_of_page), ClientErrorCode::InvalidCandidate);
    let unspecified = page(&mut client, &typed, PageDirection::Unspecified)
        .await
        .expect_err("方向未指定");
    assert_eq!(code_of(&unspecified), ClientErrorCode::InvalidRequest);
    // 出错之后组合仍在,候选不变:仍在第二页,高亮第一项。
    let after = page(&mut client, &typed, PageDirection::Previous)
        .await
        .expect("上一页");
    assert_eq!(after.page_index, 0);
    assert_eq!(texts(&after), vec!["你", "尼", "泥", "呢", "拟"]);
}

#[tokio::test]
async fn a_closed_session_rejects_every_call() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;
    let session = session_with_ni(&mut client).await;

    close(&mut client, &session).await.expect("关闭会话");
    let key_err = press(&mut client, &session, letter('h'))
        .await
        .expect_err("按键");
    let page_err = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("翻页");
    let select_err = select(&mut client, &session, 0, 0).await.expect_err("选词");
    let reset_err = reset(&mut client, &session).await.expect_err("重置");
    for error in [key_err, page_err, select_err, reset_err] {
        assert_eq!(code_of(&error), ClientErrorCode::UnknownSession);
    }
    // 关闭时后端里的组合也被清掉了。
    assert_eq!(backend.composing_sessions(), 0);
}

#[tokio::test]
async fn concurrent_sessions_do_not_affect_each_other() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;

    let mut a = tcp_client(addr).await;
    let mut b = tcp_client(addr).await;
    let mut c = tcp_client(addr).await;
    let (sa, sb, sc) = (
        open(&mut a).await.expect("A"),
        open(&mut b).await.expect("B"),
        open(&mut c).await.expect("C"),
    );
    assert_ne!(sa, sb);
    assert_ne!(sb, sc);

    // 三个会话同时输入不同的拼音。
    let (ra, rb, rc) = tokio::join!(
        type_text(&mut a, &sa, "ni"),
        type_text(&mut b, &sb, "hao"),
        type_text(&mut c, &sc, "ma"),
    );
    assert_eq!(ra.preedit, "ni");
    assert_eq!(page_of(&ra).total, 7);
    assert_eq!(rb.preedit, "hao");
    assert_eq!(texts(page_of(&rb)), vec!["好", "号", "豪", "毫"]);
    assert_eq!(rc.preedit, "ma");
    assert_eq!(texts(page_of(&rc)), vec!["吗", "马", "码", "妈"]);

    // B 上屏不影响 A 和 C;C 重置不影响 A。
    let committed = press(&mut b, &sb, VK_SPACE).await.expect("B 空格");
    assert_eq!(committed.commit_text, "好");
    reset(&mut c, &sc).await.expect("C 重置");
    let a_now = page(&mut a, &sa, PageDirection::Next)
        .await
        .expect("A 翻页");
    assert_eq!(texts(&a_now), vec!["逆", "倪"], "A 的组合仍在");
    let c_now = press(&mut c, &sc, VK_SPACE).await.expect("C 空格");
    assert_eq!(c_now.code, PinyinOutcome::Unhandled as i32, "C 已经清空");
}

#[tokio::test]
async fn dropping_the_connection_releases_its_sessions() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut keeper = tcp_client(addr).await;

    let session = {
        let mut owner = tcp_client(addr).await;
        let session = session_with_ni(&mut owner).await;
        assert_eq!(backend.composing_sessions(), 1, "后端里有一个组合");
        session
        // owner 在这里被丢弃,它的连接随之关闭。
    };

    tokio::time::timeout(WAIT, async {
        while backend.composing_sessions() != 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("连接关闭后组合应被释放");
    let error = press(&mut keeper, &session, letter('h'))
        .await
        .expect_err("会话应已释放");
    assert_eq!(code_of(&error), ClientErrorCode::UnknownSession);
}

// ---------------------------------------------------------------------------
// 能力与后端不可用
// ---------------------------------------------------------------------------

#[tokio::test]
async fn get_capabilities_reports_the_pinyin_capability_and_backend() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;

    let overview = client
        .get_capabilities(pb::GetCapabilitiesRequest {})
        .await
        .expect("GetCapabilities")
        .into_inner();
    assert_eq!(overview.protocol_version, 1);
    assert_eq!(overview.capabilities.len(), 1);
    let pinyin = &overview.capabilities[0];
    assert_eq!(pinyin.capability, pb::Capability::Pinyin as i32);
    assert_eq!(pinyin.state, pb::ServiceState::Available as i32);
    assert_eq!(pinyin.reason, pb::StatusReason::None as i32);
    assert!(pinyin.usable);

    assert_eq!(overview.backends.len(), 1);
    let backend_status = &overview.backends[0];
    assert_eq!(backend_status.backend_id, BACKEND_ID);
    assert_eq!(backend_status.engine_id, "wanxiang");
    assert!(backend_status.connected);
    assert_eq!(backend_status.state, pb::ServiceState::Available as i32);
    assert_eq!(
        backend_status.capabilities,
        vec![pb::Capability::Pinyin as i32]
    );
}

#[tokio::test]
async fn opening_fails_clearly_when_the_backend_is_unreachable() {
    // 后端从未启动:Gateway 仍然启动成功,拼音标为不可用。
    let gateway = start_gateway(&dead_address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;

    let error = tokio::time::timeout(WAIT, open(&mut client))
        .await
        .expect("OpenSession 不应挂住")
        .expect_err("后端不可用时不能打开会话");
    assert_eq!(code_of(&error), ClientErrorCode::CapabilityUnavailable);
    assert!(
        error.message.starts_with("拼音能力不可用"),
        "实际说明 {}",
        error.message
    );

    let overview = client
        .get_capabilities(pb::GetCapabilitiesRequest {})
        .await
        .expect("GetCapabilities")
        .into_inner();
    let pinyin = &overview.capabilities[0];
    assert!(!pinyin.usable);
    assert_eq!(pinyin.state, pb::ServiceState::Unavailable as i32);
    assert_eq!(pinyin.reason, pb::StatusReason::Unreachable as i32);
}

#[tokio::test]
async fn a_backend_that_reports_unavailable_blocks_then_recovers() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;
    let session = open(&mut client).await.expect("打开会话");

    // 后端仍连着,但报告失败:新会话和按键都返回能力不可用,而不是挂住。
    backend
        .engine
        .set_health(Health::Failed("测试:引擎失败".to_string()));
    wait_unavailable(&gateway).await;
    let error = open(&mut client).await.expect_err("不可用时不能打开会话");
    assert_eq!(code_of(&error), ClientErrorCode::CapabilityUnavailable);
    let key_error = press(&mut client, &session, letter('n'))
        .await
        .expect_err("按键");
    assert_eq!(code_of(&key_error), ClientErrorCode::CapabilityUnavailable);

    // 后端恢复后,新会话可用。
    backend.engine.set_health(Health::Ready);
    wait_available(&gateway).await;
    let fresh = open(&mut client).await.expect("恢复后打开会话");
    let typed = type_text(&mut client, &fresh, "ni").await;
    assert_eq!(page_of(&typed).total, 7);
}

#[tokio::test]
async fn opening_waits_for_a_starting_backend_to_become_ready() {
    let mut backend = Backend::starting("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;

    let error = open(&mut client).await.expect_err("启动中不能打开会话");
    assert_eq!(code_of(&error), ClientErrorCode::CapabilityUnavailable);

    backend.engine.attach(backend.ime.clone());
    wait_available(&gateway).await;
    open(&mut client).await.expect("就绪后打开会话");
    backend.stop().await;
}

/// 后端断开时,正在输入的组合被结束并报错;不继续在旧组合上处理按键。
#[tokio::test]
async fn backend_disconnect_ends_the_composition_and_reports_it() {
    let mut backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;
    let session = session_with_ni(&mut client).await;

    backend.stop().await;
    wait_backend_down(&gateway).await;

    // 组合被结束:按键返回能力不可用,说明组合已丢弃,这个按键没有被处理。
    let error = press(&mut client, &session, letter('h'))
        .await
        .expect_err("组合已丢弃");
    assert_eq!(code_of(&error), ClientErrorCode::CapabilityUnavailable);
    assert!(
        error.message.contains("拼音组合已丢弃"),
        "实际说明 {}",
        error.message
    );

    // 旧组合已结束:翻页没有候选,而不是在旧候选上继续。
    let paged = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("没有组合");
    assert_eq!(code_of(&paged), ClientErrorCode::StaleCandidates);

    // 断开期间新会话打不开,返回清楚的错误。
    let opened = open(&mut client).await.expect_err("断开时不能打开会话");
    assert_eq!(code_of(&opened), ClientErrorCode::CapabilityUnavailable);
}

/// 后端重连后:旧会话的下一次按键从新组合开始,并且组合丢失的告知只送达一次。
#[tokio::test]
async fn reconnected_backend_starts_a_fresh_composition_and_notices_once() {
    let mut backend = Backend::ready("127.0.0.1:0").await;
    let address = backend.address();
    let gateway = start_gateway(&address, 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;
    let session = session_with_ni(&mut client).await;

    backend.stop().await;
    wait_backend_down(&gateway).await;
    let lost = press(&mut client, &session, letter('h'))
        .await
        .expect_err("组合已丢弃");
    assert_eq!(code_of(&lost), ClientErrorCode::CapabilityUnavailable);

    // 后端在同一地址重新上线。
    let _restarted = Backend::ready(&address).await;
    wait_available(&gateway).await;

    // 旧会话的下一次按键:组合是新的,只有 h,不是 nih;告知随这次结果送达。
    let first = press(&mut client, &session, letter('h'))
        .await
        .expect("重连后按键");
    assert_eq!(first.code, PinyinOutcome::Composing as i32);
    assert_eq!(first.preedit, "h", "旧组合 ni 没有被继续");
    assert!(first.composition_lost, "第一次成功的结果带组合丢失的告知");

    // 告知只送达一次。
    let second = type_text(&mut client, &session, "ao").await;
    assert_eq!(second.preedit, "hao");
    assert!(!second.composition_lost);
    assert_eq!(texts(page_of(&second)), vec!["好", "号", "豪", "毫"]);

    // 重连后新会话可用,并且能正常输入。
    let fresh = session_with_ni(&mut client).await;
    let typed = press(&mut client, &fresh, letter('h'))
        .await
        .expect("新会话按键");
    assert_eq!(typed.preedit, "nih");
    assert!(!typed.composition_lost, "新会话没有丢失过组合");
}

/// 后端在两次调用之间重启,而健康检查没有来得及发现(间隔很长):组合仍然不能被继续。
/// 不论探测是靠透明重连成功(代数变化)还是失败(标为不可用),结果都是组合丢失。
#[tokio::test]
async fn a_restart_between_calls_ends_the_old_composition() {
    let mut backend = Backend::ready("127.0.0.1:0").await;
    let address = backend.address();
    // 健康检查间隔一分钟:这段测试里只有调用本身会发现连接问题。
    let gateway = start_gateway(&address, 60_000).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;
    let session = session_with_ni(&mut client).await;

    backend.stop().await;
    let _restarted = Backend::ready(&address).await;

    // 第一次调用是翻页,它不调用后端;旧候选不能被翻出来,必须报组合丢失。
    let paged = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("旧组合不能翻页");
    assert_eq!(code_of(&paged), ClientErrorCode::CapabilityUnavailable);
    assert!(
        paged.message.contains("拼音组合已丢弃"),
        "实际说明 {}",
        paged.message
    );

    wait_available(&gateway).await;
    let first = press(&mut client, &session, letter('h'))
        .await
        .expect("新组合");
    assert_eq!(first.preedit, "h");
    assert!(first.composition_lost);
}

// ---------------------------------------------------------------------------
// 关闭与监听
// ---------------------------------------------------------------------------

#[tokio::test]
async fn shutting_down_releases_sessions_and_removes_the_socket() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("front.sock");
    let front = serve_unix(gateway.clone(), &path).await;
    let mut client = unix_client(&path).await;
    let _session = session_with_ni(&mut client).await;
    assert_eq!(backend.composing_sessions(), 1, "关闭前后端里有一个组合");
    assert!(path.exists());

    front.shutdown().await.expect("关闭前端");

    assert_eq!(backend.composing_sessions(), 0, "关闭时组合已在后端释放");
    assert!(!path.exists(), "socket 文件已删除");
    // Gateway 本身仍然在运行,前端服务已经停止。
    assert!(gateway.capability(Capability::Pinyin).usable());
}

#[tokio::test]
async fn bind_reports_a_taken_address_an_existing_socket_and_a_missing_parent() {
    let blocker = std::net::TcpListener::bind("127.0.0.1:0").expect("占用端口");
    let taken = blocker.local_addr().expect("占用的地址");
    let err = FrontendListener::bind(&ListenAddress::Tcp(taken))
        .await
        .err()
        .expect("地址被占用时应报错");
    assert!(
        matches!(&err, FrontendError::AddressInUse { address } if *address == taken.to_string()),
        "实际 {err:?}"
    );

    let dir = tempfile::tempdir().expect("临时目录");
    let existing = dir.path().join("front.sock");
    std::fs::write(&existing, b"keep").expect("写入已有文件");
    let err = FrontendListener::bind(&ListenAddress::Unix(existing.clone()))
        .await
        .err()
        .expect("路径已存在时应报错");
    assert!(
        matches!(err, FrontendError::SocketPathExists { .. }),
        "实际 {err:?}"
    );
    assert_eq!(
        std::fs::read(&existing).expect("已有文件"),
        b"keep",
        "已有文件不应被覆盖"
    );

    let missing = dir.path().join("no-such-dir").join("front.sock");
    let err = FrontendListener::bind(&ListenAddress::Unix(missing.clone()))
        .await
        .err()
        .expect("父目录缺失时应报错");
    assert!(
        matches!(err, FrontendError::SocketParentMissing { .. }),
        "实际 {err:?}"
    );
    assert!(!missing.exists());
}

/// 启动顺序:前端地址被占用时,二进制在连接后端之前退出,退出码为 1。
#[tokio::test(flavor = "multi_thread")]
async fn binary_exits_1_on_a_taken_address_before_touching_the_backend() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let blocker = std::net::TcpListener::bind("127.0.0.1:0").expect("占用端口");
    let taken = blocker.local_addr().expect("占用的地址");

    let dir = tempfile::tempdir().expect("临时目录");
    let config_path = dir.path().join("gateway.toml");
    std::fs::write(
        &config_path,
        format!(
            "[gateway]\nlisten = \"tcp:{taken}\"\n\n[[backend]]\nid = \"{BACKEND_ID}\"\naddress = \"tcp:{}\"\n",
            backend.address()
        ),
    )
    .expect("写入配置");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_pinshuo-gateway"))
        .arg("--config")
        .arg(&config_path)
        .output()
        .expect("运行 pinshuo-gateway");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "退出码 1;stderr:\n{stderr}");
    assert!(stderr.contains("已被占用"), "stderr:\n{stderr}");
    assert!(!stderr.contains("后端"), "不应接触后端;stderr:\n{stderr}");
    assert_eq!(backend.composing_sessions(), 0);
}

/// Ctrl-C(SIGINT)时二进制正常退出(退出码 0),释放会话并删除 socket 文件。
#[tokio::test(flavor = "multi_thread")]
async fn binary_removes_its_socket_and_exits_0_on_ctrl_c() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let dir = tempfile::tempdir().expect("临时目录");
    let socket = dir.path().join("gateway.sock");
    let config_path = dir.path().join("gateway.toml");
    std::fs::write(
        &config_path,
        format!(
            "[gateway]\nlisten = \"unix:{}\"\n\n[[backend]]\nid = \"{BACKEND_ID}\"\naddress = \"tcp:{}\"\n",
            socket.display(),
            backend.address()
        ),
    )
    .expect("写入配置");

    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_pinshuo-gateway"))
        .arg("--config")
        .arg(&config_path)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("启动 pinshuo-gateway");

    // 等 socket 出现(有上限)。
    let deadline = std::time::Instant::now() + WAIT;
    while !socket.exists() {
        assert!(std::time::Instant::now() < deadline, "socket 没有出现");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let status = std::process::Command::new("kill")
        .arg("-INT")
        .arg(child.id().to_string())
        .status()
        .expect("发送 SIGINT");
    assert!(status.success(), "kill 应成功");

    let exit = loop {
        if let Some(exit) = child.try_wait().expect("查询退出状态") {
            break exit;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            panic!("收到 Ctrl-C 后没有退出");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let mut stderr = String::new();
    use std::io::Read;
    child
        .stderr
        .take()
        .expect("stderr 已管道化")
        .read_to_string(&mut stderr)
        .expect("读取 stderr");
    assert_eq!(exit.code(), Some(0), "退出码 0;stderr:\n{stderr}");
    assert!(stderr.contains("收到退出信号"), "stderr:\n{stderr}");
    assert!(!socket.exists(), "退出时删除 socket 文件");
}
