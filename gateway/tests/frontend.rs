//! Integration tests for the frontend service (`pinshuo.client.v1.ClientService`): `cargo test -p pinshuo-gateway --test frontend`.
//!
//! Everything calls "real Gateway + wanxiang backend + MockIme" through a real gRPC client (both loopback TCP and Unix socket have tests).
//! The backend uses the MockIme that ships with the wanxiang backend; it needs neither librime nor wanxiang data, so it runs on machines without librime.
//! Assertions state concrete values. All waits are bounded (`WAIT`); status changes are awaited through subscriptions, not fixed sleeps.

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

// Virtual key codes (Windows virtual key codes).
const VK_SPACE: u32 = 0x20;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_DIGIT_2: u32 = 0x32;
const VK_DIGIT_5: u32 = 0x35;
const VK_DIGIT_6: u32 = 0x36;

// ---------------------------------------------------------------------------
// Setting up the backend, Gateway and frontend
// ---------------------------------------------------------------------------

/// A wanxiang backend (MockIme). It can be stopped and then started again on the same address.
struct Backend {
    engine: Arc<Engine>,
    ime: Arc<MockIme>,
    server: Option<WanxiangServer>,
    addr: SocketAddr,
}

impl Backend {
    /// Starts a ready backend on the given loopback address. When the address is `127.0.0.1:0`, the system assigns it.
    async fn ready(addr: &str) -> Self {
        let backend = Self::starting(addr).await;
        backend.engine.attach(backend.ime.clone());
        backend
    }

    /// Starts the backend, but the input method is not attached yet: its health state is starting.
    async fn starting(addr: &str) -> Self {
        let engine = Arc::new(Engine::new(EngineConfig::default()));
        let ime = Arc::new(MockIme::new());
        let server = start(
            ListenAddr::Tcp(addr.parse().expect("loopback address")),
            engine.clone(),
        )
        .await
        .expect("start wanxiang backend");
        let ListenAddr::Tcp(addr) = server.addr().clone() else {
            panic!("loopback TCP listener should return a tcp address");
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

    /// Stops the backend (closes the listener and connections); the port is released.
    async fn stop(&mut self) {
        if let Some(server) = self.server.take() {
            server.shutdown().await.expect("shut down backend");
        }
    }

    /// Number of input method sessions still composing in the backend. MockIme session numbers start at 1; this scans a range large enough to cover them.
    fn composing_sessions(&self) -> usize {
        (1..=256u64)
            .filter(|id| self.ime.context(*id).is_some_and(|ctx| ctx.composing))
            .count()
    }
}

/// A Gateway pointing at `backend`. The timeouts in the configuration are short; the health-check interval is given by a parameter.
async fn start_gateway(backend: &str, health_interval_ms: u64) -> Arc<Gateway> {
    let text = format!(
        "[gateway]\nlisten = \"tcp:127.0.0.1:1\"\n\n[[backend]]\nid = \"{BACKEND_ID}\"\n\
         address = \"tcp:{backend}\"\nrequest_timeout_ms = 300\nconnect_timeout_ms = 500\n\
         health_interval_ms = {health_interval_ms}\nretry_initial_ms = 20\nretry_max_ms = 100\n"
    );
    let config = GatewayConfig::from_toml_str(&text).expect("test configuration is valid");
    Arc::new(Gateway::start(config).await.expect("start Gateway"))
}

/// Serves the frontend on loopback TCP (address assigned by the system).
async fn serve_tcp(gateway: Arc<Gateway>) -> (FrontendServer, SocketAddr) {
    let listener = FrontendListener::bind(&ListenAddress::Tcp("127.0.0.1:0".parse().unwrap()))
        .await
        .expect("bind loopback TCP");
    let addr = listener.local_addr().expect("actual address");
    (listener.serve(gateway), addr)
}

/// Serves the frontend on a Unix socket.
async fn serve_unix(gateway: Arc<Gateway>, path: &Path) -> FrontendServer {
    let listener = FrontendListener::bind(&ListenAddress::Unix(path.to_path_buf()))
        .await
        .expect("bind unix socket");
    listener.serve(gateway)
}

async fn tcp_client(addr: SocketAddr) -> Client {
    ClientServiceClient::connect(format!("http://{addr}"))
        .await
        .expect("connect to frontend")
}

async fn unix_client(path: &Path) -> Client {
    let path: PathBuf = path.to_path_buf();
    let channel = Endpoint::from_static("http://pinshuo.frontend")
        .connect_with_connector(service_fn(move |_: Uri| {
            let path = path.clone();
            async move { Ok::<_, std::io::Error>(TokioIo::new(UnixStream::connect(path).await?)) }
        }))
        .await
        .expect("connect to unix socket");
    ClientServiceClient::new(channel)
}

/// A loopback address with no listener: connections are refused.
fn dead_address() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind temporary port");
    let addr = listener.local_addr().expect("temporary port address");
    drop(listener);
    addr.to_string()
}

// ---------------------------------------------------------------------------
// Waiting (all bounded)
// ---------------------------------------------------------------------------

/// Waits until the pinyin capability status satisfies the condition.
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
            updates.changed().await.expect("Gateway still running");
        }
    })
    .await;
    if result.is_err() {
        panic!(
            "timed out waiting for '{what}', last status {:?}",
            gateway.capability(Capability::Pinyin)
        );
    }
}

async fn wait_available(gateway: &Gateway) {
    wait_capability(gateway, "pinyin available", |s| s.usable()).await;
}

async fn wait_unavailable(gateway: &Gateway) {
    wait_capability(gateway, "pinyin unavailable", |s| !s.usable()).await;
}

/// Waits until the Gateway sees the backend disconnect.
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
            updates.changed().await.expect("Gateway still running");
        }
    })
    .await;
    assert!(result.is_ok(), "timed out waiting for the backend to disconnect");
}

// ---------------------------------------------------------------------------
// Protocol calls
// ---------------------------------------------------------------------------

fn code_of(error: &ClientError) -> ClientErrorCode {
    ClientErrorCode::try_from(error.code).expect("error code should be valid")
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

/// Opens a session. Returns the session id on success.
async fn open(client: &mut Client) -> Result<String, ClientError> {
    let response = client
        .open_session(pb::OpenSessionRequest {
            frontend_id: "test".to_string(),
        })
        .await
        .expect("OpenSession gRPC call")
        .into_inner();
    match response.outcome.expect("outcome expected") {
        pb::open_session_response::Outcome::Result(result) => {
            assert_eq!(result.protocol_version, 1, "client protocol version");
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
        .expect("CloseSession gRPC call")
        .into_inner();
    match response.outcome.expect("outcome expected") {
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
        .expect("PinyinKey gRPC call")
        .into_inner();
    match response.outcome.expect("outcome expected") {
        pb::pinyin_key_response::Outcome::Result(result) => Ok(result),
        pb::pinyin_key_response::Outcome::Error(error) => Err(error),
    }
}

/// Types the letters one by one and returns the last result. Any failure fails the test.
async fn type_text(client: &mut Client, session: &str, text: &str) -> PinyinResult {
    let mut last = None;
    for c in text.chars() {
        last = Some(
            press(client, session, letter(c))
                .await
                .unwrap_or_else(|e| panic!("letter should be handled, actual error code {:?}", code_of(&e))),
        );
    }
    last.expect("at least one letter")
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
        .expect("PinyinPage gRPC call")
        .into_inner();
    match response.outcome.expect("outcome expected") {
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
        .expect("PinyinSelect gRPC call")
        .into_inner();
    match response.outcome.expect("outcome expected") {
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
        .expect("PinyinReset gRPC call")
        .into_inner();
    match response.outcome.expect("outcome expected") {
        pb::pinyin_reset_response::Outcome::Result(()) => Ok(()),
        pb::pinyin_reset_response::Outcome::Error(error) => Err(error),
    }
}

/// Candidate texts on a page, for easier assertions.
fn texts(page: &pb::CandidatePage) -> Vec<&str> {
    page.texts.iter().map(String::as_str).collect()
}

/// The candidate page in a result. Results during a composition must carry a candidate page.
fn page_of(result: &PinyinResult) -> &pb::CandidatePage {
    result.page.as_ref().expect("a result during composition should carry a candidate page")
}

/// Opens a session, types "ni" into it, and returns the session id. `ni` has 7 candidates in the wanxiang small vocabulary.
async fn session_with_ni(client: &mut Client) -> String {
    let session = open(client).await.expect("open session");
    let result = type_text(client, &session, "ni").await;
    assert_eq!(result.code, PinyinOutcome::Composing as i32);
    session
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

#[tokio::test]
async fn opens_and_closes_a_session_over_tcp() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;

    let session = open(&mut client).await.expect("open session");
    assert_eq!(session.len(), 32, "session id is 16 bytes in hex");
    assert!(session.chars().all(|c| c.is_ascii_hexdigit()));

    close(&mut client, &session).await.expect("close session");
    let again = close(&mut client, &session)
        .await
        .expect_err("a closed session cannot be closed again");
    assert_eq!(code_of(&again), ClientErrorCode::UnknownSession);
    assert_eq!(again.message, "session does not exist or has been closed");
}

#[tokio::test]
async fn unix_socket_serves_pinyin_and_is_private_to_the_user() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("front.sock");
    let front = serve_unix(gateway.clone(), &path).await;
    assert_eq!(front.socket_path(), Some(path.as_path()));
    let mode = std::fs::metadata(&path)
        .expect("socket file")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "socket allows only this user to connect");

    let mut client = unix_client(&path).await;
    let session = session_with_ni(&mut client).await;
    let result = press(&mut client, &session, letter('h'))
        .await
        .expect("letter");
    assert_eq!(result.preedit, "nih");
    assert_eq!(result.code, PinyinOutcome::Composing as i32);
}

// ---------------------------------------------------------------------------
// Pinyin: keys, paging, selection, reset
// ---------------------------------------------------------------------------

#[tokio::test]
async fn typing_pinyin_returns_the_first_page_of_candidates() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;
    let session = open(&mut client).await.expect("open session");

    let first = press(&mut client, &session, letter('n')).await.expect("n");
    assert_eq!(first.code, PinyinOutcome::Composing as i32);
    assert_eq!(first.preedit, "n");
    assert!(!first.composition_lost);

    let result = press(&mut client, &session, letter('i')).await.expect("i");
    assert_eq!(result.code, PinyinOutcome::Composing as i32);
    assert_eq!(result.preedit, "ni");
    assert_eq!(result.cursor, 2, "cursor at the end of the preedit");
    let candidates = page_of(&result);
    assert_eq!(texts(candidates), vec!["你", "尼", "泥", "呢", "拟"]);
    assert_eq!(candidates.page_index, 0);
    assert_eq!(candidates.page_count, 2);
    assert_eq!(candidates.page_size, 5);
    assert_eq!(candidates.total, 7);
    assert_eq!(candidates.highlight_in_page, 0);
    assert!(candidates.snapshot > 0, "the snapshot number is echoed back by the Gateway");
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
        .expect("next page");
    assert_eq!(next.page_index, 1);
    assert_eq!(next.page_count, 2);
    assert_eq!(texts(&next), vec!["逆", "倪"]);
    assert_eq!(next.highlight_in_page, 0, "after paging, the highlight is on the first item of the new page");

    let prev = page(&mut client, &session, PageDirection::Previous)
        .await
        .expect("previous page");
    assert_eq!(prev.page_index, 0);
    assert_eq!(texts(&prev), vec!["你", "尼", "泥", "呢", "拟"]);

    // PgDn also pages; the result carries the candidate page.
    let by_key = press(&mut client, &session, VK_NEXT).await.expect("PgDn");
    assert_eq!(by_key.code, PinyinOutcome::Composing as i32);
    assert_eq!(page_of(&by_key).page_index, 1);
    assert_eq!(page_of(&by_key).highlight_in_page, 0);

    // PgUp returns to the previous page.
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
    let session = open(&mut client).await.expect("open session");
    let typed = type_text(&mut client, &session, "nihao").await;
    // Whole-syllable matches come first, followed by prefix-matched candidates (see the MockIme vocabulary).
    assert_eq!(
        texts(page_of(&typed)),
        vec!["你好", "拟好", "你", "尼", "泥"]
    );
    let snapshot = page_of(&typed).snapshot;

    let committed = select(&mut client, &session, 0, snapshot)
        .await
        .expect("select");
    assert_eq!(committed.code, PinyinOutcome::Committed as i32);
    assert_eq!(committed.commit_text, "你好");
    assert_eq!(committed.preedit, "");
    assert!(committed.page.is_none(), "no candidate page after commit");

    // Composition cleared: space has no candidate to commit, so it is handed back to the application.
    let after = press(&mut client, &session, VK_SPACE).await.expect("space");
    assert_eq!(after.code, PinyinOutcome::Unhandled as i32);
}

#[tokio::test]
async fn space_and_digit_keys_commit_the_highlighted_or_numbered_candidate() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;

    // Space commits the highlighted item: the first candidate.
    let session = session_with_ni(&mut client).await;
    let space = press(&mut client, &session, VK_SPACE).await.expect("space");
    assert_eq!(space.code, PinyinOutcome::Committed as i32);
    assert_eq!(space.commit_text, "你");

    // Digit 2 commits the second candidate on the current page.
    let session = session_with_ni(&mut client).await;
    let digit = press(&mut client, &session, VK_DIGIT_2)
        .await
        .expect("digit 2");
    assert_eq!(digit.code, PinyinOutcome::Committed as i32);
    assert_eq!(digit.commit_text, "尼");

    // Digit 5 commits the fifth candidate on the current page.
    let session = session_with_ni(&mut client).await;
    let digit = press(&mut client, &session, VK_DIGIT_5)
        .await
        .expect("digit 5");
    assert_eq!(digit.commit_text, "拟");

    // Digit 6 is handed back to the application during a composition; the composition is unchanged.
    let session = session_with_ni(&mut client).await;
    let six = press(&mut client, &session, VK_DIGIT_6)
        .await
        .expect("digit 6");
    assert_eq!(six.code, PinyinOutcome::Unhandled as i32);
    assert_eq!(six.preedit, "ni", "the composition is unchanged when handed back");
    assert_eq!(page_of(&six).total, 7);

    // A key with Ctrl is handed back to the application; the composition is unchanged.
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

    reset(&mut client, &session).await.expect("reset");
    // Composition cleared: no candidate page to turn, so space is handed back to the application.
    let paged = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("no candidates");
    assert_eq!(code_of(&paged), ClientErrorCode::StaleCandidates);
    let space = press(&mut client, &session, VK_SPACE).await.expect("space");
    assert_eq!(space.code, PinyinOutcome::Unhandled as i32);
    // A new composition can still be started after reset.
    let fresh = type_text(&mut client, &session, "ma").await;
    assert_eq!(fresh.preedit, "ma");
}

#[tokio::test]
async fn bad_requests_and_stale_candidates_are_clear_errors() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway).await;
    let mut client = tcp_client(addr).await;

    // Nonexistent session and empty session identifier.
    let unknown = press(&mut client, "deadbeef", letter('n'))
        .await
        .expect_err("nonexistent session");
    assert_eq!(code_of(&unknown), ClientErrorCode::UnknownSession);
    let empty = press(&mut client, "", letter('n'))
        .await
        .expect_err("empty session identifier");
    assert_eq!(code_of(&empty), ClientErrorCode::InvalidRequest);
    assert_eq!(empty.message, "session identifier is empty");

    let session = open(&mut client).await.expect("open session");
    // Missing key, virtual key code out of range.
    let missing = press_event(&mut client, &session, None)
        .await
        .expect_err("missing key");
    assert_eq!(code_of(&missing), ClientErrorCode::InvalidRequest);
    assert_eq!(missing.message, "missing key");
    let out_of_range = press(&mut client, &session, 0)
        .await
        .expect_err("virtual key code 0");
    assert_eq!(code_of(&out_of_range), ClientErrorCode::InvalidRequest);

    // Selection and paging without a composition: the candidates have expired.
    let select_none = select(&mut client, &session, 0, 0)
        .await
        .expect_err("no composition");
    assert_eq!(code_of(&select_none), ClientErrorCode::StaleCandidates);
    let page_none = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("no composition");
    assert_eq!(code_of(&page_none), ClientErrorCode::StaleCandidates);

    // With a composition: a wrong snapshot is expired; an index outside the current page is an invalid candidate; an unspecified paging direction is a request error.
    let typed = session_with_ni(&mut client).await;
    let typed_page = page(&mut client, &typed, PageDirection::Next)
        .await
        .expect("paging");
    let stale = select(&mut client, &typed, 0, typed_page.snapshot + 1000)
        .await
        .expect_err("wrong snapshot");
    assert_eq!(code_of(&stale), ClientErrorCode::StaleCandidates);
    let out_of_page = select(&mut client, &typed, 5, 0)
        .await
        .expect_err("index 5 is outside the page");
    assert_eq!(code_of(&out_of_page), ClientErrorCode::InvalidCandidate);
    let unspecified = page(&mut client, &typed, PageDirection::Unspecified)
        .await
        .expect_err("direction not specified");
    assert_eq!(code_of(&unspecified), ClientErrorCode::InvalidRequest);
    // After the error the composition remains and the candidates are unchanged: still on page two, first item highlighted.
    let after = page(&mut client, &typed, PageDirection::Previous)
        .await
        .expect("previous page");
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

    close(&mut client, &session).await.expect("close session");
    let key_err = press(&mut client, &session, letter('h'))
        .await
        .expect_err("key");
    let page_err = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("paging");
    let select_err = select(&mut client, &session, 0, 0).await.expect_err("select");
    let reset_err = reset(&mut client, &session).await.expect_err("reset");
    for error in [key_err, page_err, select_err, reset_err] {
        assert_eq!(code_of(&error), ClientErrorCode::UnknownSession);
    }
    // The composition in the backend is also cleared on close.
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

    // Three sessions type different pinyin at the same time.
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

    // B's commit does not affect A and C; C's reset does not affect A.
    let committed = press(&mut b, &sb, VK_SPACE).await.expect("B space");
    assert_eq!(committed.commit_text, "好");
    reset(&mut c, &sc).await.expect("C reset");
    let a_now = page(&mut a, &sa, PageDirection::Next)
        .await
        .expect("A paging");
    assert_eq!(texts(&a_now), vec!["逆", "倪"], "A's composition is still there");
    let c_now = press(&mut c, &sc, VK_SPACE).await.expect("C space");
    assert_eq!(c_now.code, PinyinOutcome::Unhandled as i32, "C is already cleared");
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
        assert_eq!(backend.composing_sessions(), 1, "the backend holds one composition");
        session
        // The owner is dropped here, and its connection closes with it.
    };

    tokio::time::timeout(WAIT, async {
        while backend.composing_sessions() != 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("composition should be released after the connection closes");
    let error = press(&mut keeper, &session, letter('h'))
        .await
        .expect_err("session should have been released");
    assert_eq!(code_of(&error), ClientErrorCode::UnknownSession);
}

// ---------------------------------------------------------------------------
// Capability and backend unavailable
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
    // The backend never started: the Gateway still starts successfully, and pinyin is marked unavailable.
    let gateway = start_gateway(&dead_address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;

    let error = tokio::time::timeout(WAIT, open(&mut client))
        .await
        .expect("OpenSession should not hang")
        .expect_err("a session cannot be opened while the backend is unavailable");
    assert_eq!(code_of(&error), ClientErrorCode::CapabilityUnavailable);
    assert!(
        error.message.starts_with("pinyin capability unavailable"),
        "actual message {}",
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
    let session = open(&mut client).await.expect("open session");

    // The backend is still connected but reports failure: new sessions and keys both return capability unavailable instead of hanging.
    backend
        .engine
        .set_health(Health::Failed("测试:引擎失败".to_string()));
    wait_unavailable(&gateway).await;
    let error = open(&mut client).await.expect_err("a session cannot be opened while unavailable");
    assert_eq!(code_of(&error), ClientErrorCode::CapabilityUnavailable);
    let key_error = press(&mut client, &session, letter('n'))
        .await
        .expect_err("key");
    assert_eq!(code_of(&key_error), ClientErrorCode::CapabilityUnavailable);

    // After the backend recovers, new sessions are available.
    backend.engine.set_health(Health::Ready);
    wait_available(&gateway).await;
    let fresh = open(&mut client).await.expect("open session after recovery");
    let typed = type_text(&mut client, &fresh, "ni").await;
    assert_eq!(page_of(&typed).total, 7);
}

#[tokio::test]
async fn opening_waits_for_a_starting_backend_to_become_ready() {
    let mut backend = Backend::starting("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;

    let error = open(&mut client).await.expect_err("a session cannot be opened while starting");
    assert_eq!(code_of(&error), ClientErrorCode::CapabilityUnavailable);

    backend.engine.attach(backend.ime.clone());
    wait_available(&gateway).await;
    open(&mut client).await.expect("open session once ready");
    backend.stop().await;
}

/// When the backend disconnects, the composition being typed is ended with an error; keys are not processed on the old composition.
#[tokio::test]
async fn backend_disconnect_ends_the_composition_and_reports_it() {
    let mut backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;
    let session = session_with_ni(&mut client).await;

    backend.stop().await;
    wait_backend_down(&gateway).await;

    // The composition is ended: the key returns capability unavailable, meaning the composition was discarded and this key was not handled.
    let error = press(&mut client, &session, letter('h'))
        .await
        .expect_err("composition discarded");
    assert_eq!(code_of(&error), ClientErrorCode::CapabilityUnavailable);
    assert!(
        error.message.contains("pinyin composition was discarded"),
        "actual message {}",
        error.message
    );

    // The old composition has ended: paging finds no candidates, rather than continuing on the old ones.
    let paged = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("no composition");
    assert_eq!(code_of(&paged), ClientErrorCode::StaleCandidates);

    // While disconnected, new sessions cannot be opened; a clear error is returned.
    let opened = open(&mut client).await.expect_err("a session cannot be opened while disconnected");
    assert_eq!(code_of(&opened), ClientErrorCode::CapabilityUnavailable);
}

/// After the backend reconnects: the old session's next key starts a new composition, and the composition-lost notice is delivered only once.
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
        .expect_err("composition discarded");
    assert_eq!(code_of(&lost), ClientErrorCode::CapabilityUnavailable);

    // The backend comes back online at the same address.
    let _restarted = Backend::ready(&address).await;
    wait_available(&gateway).await;

    // The old session's next key: the composition is new, only "h", not "nih"; the notice is delivered with this result.
    let first = press(&mut client, &session, letter('h'))
        .await
        .expect("key after reconnect");
    assert_eq!(first.code, PinyinOutcome::Composing as i32);
    assert_eq!(first.preedit, "h", "the old composition 'ni' was not continued");
    assert!(first.composition_lost, "the first successful result carries the composition-lost notice");

    // The notice is delivered only once.
    let second = type_text(&mut client, &session, "ao").await;
    assert_eq!(second.preedit, "hao");
    assert!(!second.composition_lost);
    assert_eq!(texts(page_of(&second)), vec!["好", "号", "豪", "毫"]);

    // After reconnecting, new sessions work and can type normally.
    let fresh = session_with_ni(&mut client).await;
    let typed = press(&mut client, &fresh, letter('h'))
        .await
        .expect("key in new session");
    assert_eq!(typed.preedit, "nih");
    assert!(!typed.composition_lost, "the new session has never lost a composition");
}

/// The backend restarts between two calls, and the health check does not have time to notice (the interval is long): the composition still cannot be continued.
/// Whether the probe succeeds through transparent reconnection (generation change) or fails (marked unavailable), the result is composition loss.
#[tokio::test]
async fn a_restart_between_calls_ends_the_old_composition() {
    let mut backend = Backend::ready("127.0.0.1:0").await;
    let address = backend.address();
    // Health-check interval of one minute: in this test only the calls themselves can detect connection problems.
    let gateway = start_gateway(&address, 60_000).await;
    let (_front, addr) = serve_tcp(gateway.clone()).await;
    let mut client = tcp_client(addr).await;
    let session = session_with_ni(&mut client).await;

    backend.stop().await;
    let _restarted = Backend::ready(&address).await;

    // The first call is paging, which does not call the backend; old candidates must not be paged out, and composition loss must be reported.
    let paged = page(&mut client, &session, PageDirection::Next)
        .await
        .expect_err("the old composition cannot be paged");
    assert_eq!(code_of(&paged), ClientErrorCode::CapabilityUnavailable);
    assert!(
        paged.message.contains("pinyin composition was discarded"),
        "actual message {}",
        paged.message
    );

    wait_available(&gateway).await;
    let first = press(&mut client, &session, letter('h'))
        .await
        .expect("new composition");
    assert_eq!(first.preedit, "h");
    assert!(first.composition_lost);
}

// ---------------------------------------------------------------------------
// Shutdown and listening
// ---------------------------------------------------------------------------

#[tokio::test]
async fn shutting_down_releases_sessions_and_removes_the_socket() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let gateway = start_gateway(&backend.address(), 50).await;
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("front.sock");
    let front = serve_unix(gateway.clone(), &path).await;
    let mut client = unix_client(&path).await;
    let _session = session_with_ni(&mut client).await;
    assert_eq!(backend.composing_sessions(), 1, "before shutdown the backend holds one composition");
    assert!(path.exists());

    front.shutdown().await.expect("shut down frontend");

    assert_eq!(backend.composing_sessions(), 0, "the composition was released on the backend at shutdown");
    assert!(!path.exists(), "socket file deleted");
    // The Gateway itself is still running; the frontend service has stopped.
    assert!(gateway.capability(Capability::Pinyin).usable());
}

#[tokio::test]
async fn bind_reports_a_taken_address_an_existing_socket_and_a_missing_parent() {
    let blocker = std::net::TcpListener::bind("127.0.0.1:0").expect("occupy port");
    let taken = blocker.local_addr().expect("occupied address");
    let err = FrontendListener::bind(&ListenAddress::Tcp(taken))
        .await
        .err()
        .expect("an address in use should be reported as an error");
    assert!(
        matches!(&err, FrontendError::AddressInUse { address } if *address == taken.to_string()),
        "actual {err:?}"
    );

    let dir = tempfile::tempdir().expect("temporary directory");
    let existing = dir.path().join("front.sock");
    std::fs::write(&existing, b"keep").expect("write existing file");
    let err = FrontendListener::bind(&ListenAddress::Unix(existing.clone()))
        .await
        .err()
        .expect("an existing path should be reported as an error");
    assert!(
        matches!(err, FrontendError::SocketPathExists { .. }),
        "actual {err:?}"
    );
    assert_eq!(
        std::fs::read(&existing).expect("existing file"),
        b"keep",
        "the existing file must not be overwritten"
    );

    let missing = dir.path().join("no-such-dir").join("front.sock");
    let err = FrontendListener::bind(&ListenAddress::Unix(missing.clone()))
        .await
        .err()
        .expect("a missing parent directory should be reported as an error");
    assert!(
        matches!(err, FrontendError::SocketParentMissing { .. }),
        "actual {err:?}"
    );
    assert!(!missing.exists());
}

/// Startup order: when the frontend address is in use, the binary exits before connecting to the backend, with exit code 1.
#[tokio::test(flavor = "multi_thread")]
async fn binary_exits_1_on_a_taken_address_before_touching_the_backend() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let blocker = std::net::TcpListener::bind("127.0.0.1:0").expect("occupy port");
    let taken = blocker.local_addr().expect("occupied address");

    let dir = tempfile::tempdir().expect("temporary directory");
    let config_path = dir.path().join("gateway.toml");
    std::fs::write(
        &config_path,
        format!(
            "[gateway]\nlisten = \"tcp:{taken}\"\n\n[[backend]]\nid = \"{BACKEND_ID}\"\naddress = \"tcp:{}\"\n",
            backend.address()
        ),
    )
    .expect("write configuration");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_pinshuo-gateway"))
        .arg("--config")
        .arg(&config_path)
        .output()
        .expect("run pinshuo-gateway");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "exit code 1; stderr:\n{stderr}");
    assert!(stderr.contains("is already in use"), "stderr:\n{stderr}");
    assert!(!stderr.contains("backend"), "must not touch the backend; stderr:\n{stderr}");
    assert_eq!(backend.composing_sessions(), 0);
}

/// On Ctrl-C (SIGINT) the binary exits normally (exit code 0), releases sessions and deletes the socket file.
#[tokio::test(flavor = "multi_thread")]
async fn binary_removes_its_socket_and_exits_0_on_ctrl_c() {
    let backend = Backend::ready("127.0.0.1:0").await;
    let dir = tempfile::tempdir().expect("temporary directory");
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
    .expect("write configuration");

    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_pinshuo-gateway"))
        .arg("--config")
        .arg(&config_path)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("start pinshuo-gateway");

    // Wait for the socket to appear (bounded).
    let deadline = std::time::Instant::now() + WAIT;
    while !socket.exists() {
        assert!(std::time::Instant::now() < deadline, "socket did not appear");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let status = std::process::Command::new("kill")
        .arg("-INT")
        .arg(child.id().to_string())
        .status()
        .expect("send SIGINT");
    assert!(status.success(), "kill should succeed");

    let exit = loop {
        if let Some(exit) = child.try_wait().expect("query exit status") {
            break exit;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            panic!("did not exit after Ctrl-C");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let mut stderr = String::new();
    use std::io::Read;
    child
        .stderr
        .take()
        .expect("stderr is piped")
        .read_to_string(&mut stderr)
        .expect("read stderr");
    assert_eq!(exit.code(), Some(0), "exit code 0; stderr:\n{stderr}");
    assert!(stderr.contains("exit signal received"), "stderr:\n{stderr}");
    assert!(!socket.exists(), "socket file deleted on exit");
}
