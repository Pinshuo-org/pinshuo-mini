//! Fake Gateway: a real tonic server implementing `ClientService`, listening only on loopback TCP (the Windows frontend only uses this transport).
//!
//! The pinyin table only has `ni` and `hao`, enough to test the key flow: input, candidates, paging, selection, commit, cancel, reset.
//! Also supports fault injection: pinyin unavailable, slow responses, lost composition, and restarting on the same address after a stop (all sessions lost).
//! Derived from the shared test helper of the frontend core (`frontends/core/tests/common/mod.rs`), trimmed down (Unix socket and adapter-layer recorder removed);
//! it is plain library code, so both the proxy's integration tests and the Windows desktop tests can use it without depending on Unix.

#![allow(dead_code)]

use std::collections::HashMap;
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pinshuo_frontend_core::GatewayAddress;
use pinshuo_proto::client as pb;
use pinshuo_proto::client::client_service_server::{ClientService, ClientServiceServer};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::transport::Server;
use tonic::{Request, Response, Status};

/// Candidates per page (same as the Gateway default).
pub const PAGE_SIZE: usize = 5;

/// Fake pinyin table: input pinyin → candidates.
pub fn candidates_for(preedit: &str) -> Vec<&'static str> {
    match preedit {
        "ni" => vec!["你", "尼", "妮", "泥", "倪", "拟", "腻", "逆", "匿", "溺", "昵", "呢"],
        "hao" => vec!["好", "号", "浩", "豪", "毫"],
        _ => Vec::new(),
    }
}

/// Internal state of the fake Gateway.
#[derive(Default)]
pub struct FakeState {
    pub sessions: HashMap<String, FakeSession>,
    next_session: u64,
    /// Pinyin unavailable: all pinyin calls, such as `PinyinKey`, return `CAPABILITY_UNAVAILABLE`.
    pub pinyin_unavailable: bool,
    /// The next `PinyinKey` returns this `ClientErrorCode` (once only).
    pub refuse_next_key: Option<i32>,
    /// Every `PinyinKey` first waits this long (for timeout tests).
    pub key_delay: Duration,
    /// Number of times each method was called.
    pub calls: HashMap<&'static str, usize>,
    /// Virtual keys received by each `PinyinKey`, in order (for routing tests).
    pub keys_received: Vec<u32>,
    /// Protocol version (the value reported by `OpenSession`).
    pub protocol_version: u32,
}

#[derive(Clone, Default)]
pub struct FakeSession {
    pub preedit: String,
    pub page_index: u32,
    pub snapshot: u64,
    /// Drop the composition on the next call (simulates the Gateway losing the composition after the backend disconnects).
    pub lose_next: bool,
}

impl FakeSession {
    fn composing(&self) -> bool {
        !self.preedit.is_empty()
    }

    fn page(&self) -> pb::CandidatePage {
        let all = candidates_for(&self.preedit);
        let start = self.page_index as usize * PAGE_SIZE;
        let texts: Vec<String> = all
            .iter()
            .skip(start)
            .take(PAGE_SIZE)
            .map(|s| s.to_string())
            .collect();
        pb::CandidatePage {
            snapshot: self.snapshot,
            page_index: self.page_index,
            page_count: all.len().div_ceil(PAGE_SIZE) as u32,
            page_size: PAGE_SIZE as u32,
            total: all.len() as u32,
            texts,
            highlight_in_page: 0,
        }
    }

    fn bump(&mut self) {
        self.snapshot += 1;
    }

    fn clear(&mut self) {
        self.preedit.clear();
        self.page_index = 0;
        self.bump();
    }
}

fn result(code: pb::PinyinOutcome, commit: &str, preedit: &str, page: Option<pb::CandidatePage>, lost: bool) -> pb::PinyinResult {
    pb::PinyinResult {
        code: code as i32,
        commit_text: commit.to_string(),
        preedit: preedit.to_string(),
        cursor: preedit.len() as u32,
        page,
        composition_lost: lost,
    }
}

fn client_error(code: pb::ClientErrorCode) -> pb::ClientError {
    pb::ClientError { code: code as i32, message: String::new() }
}

const VK_BACKSPACE: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: u32 = 0x20;

/// Implementation of the fake server. State lives in a shared `Mutex`; the lock is not held across await.
#[derive(Clone)]
pub struct FakeService {
    pub state: Arc<Mutex<FakeState>>,
}

impl FakeService {
    fn count(&self, method: &'static str) {
        *self.state.lock().unwrap().calls.entry(method).or_default() += 1;
    }

    /// Look up a session; returns the `UNKNOWN_SESSION` error value if it does not exist.
    fn with_session<T>(
        &self,
        session_id: &str,
        f: impl FnOnce(&mut FakeSession) -> T,
    ) -> Result<T, pb::ClientError> {
        let mut state = self.state.lock().unwrap();
        match state.sessions.get_mut(session_id) {
            Some(session) => Ok(f(session)),
            None => Err(client_error(pb::ClientErrorCode::UnknownSession)),
        }
    }
}

#[tonic::async_trait]
impl ClientService for FakeService {
    async fn open_session(&self, _request: Request<pb::OpenSessionRequest>) -> Result<Response<pb::OpenSessionResponse>, Status> {
        self.count("OpenSession");
        let mut state = self.state.lock().unwrap();
        state.next_session += 1;
        let id = format!("session-{}", state.next_session);
        state.sessions.insert(id.clone(), FakeSession::default());
        let version = if state.protocol_version == 0 { 1 } else { state.protocol_version };
        Ok(Response::new(pb::OpenSessionResponse {
            outcome: Some(pb::open_session_response::Outcome::Result(pb::OpenSessionResult {
                session_id: id,
                protocol_version: version,
            })),
        }))
    }

    async fn close_session(&self, request: Request<pb::CloseSessionRequest>) -> Result<Response<pb::CloseSessionResponse>, Status> {
        self.count("CloseSession");
        let id = request.into_inner().session_id;
        let removed = self.state.lock().unwrap().sessions.remove(&id).is_some();
        let outcome = if removed {
            pb::close_session_response::Outcome::Result(())
        } else {
            pb::close_session_response::Outcome::Error(client_error(pb::ClientErrorCode::UnknownSession))
        };
        Ok(Response::new(pb::CloseSessionResponse { outcome: Some(outcome) }))
    }

    async fn get_capabilities(&self, _request: Request<pb::GetCapabilitiesRequest>) -> Result<Response<pb::GetCapabilitiesResponse>, Status> {
        self.count("GetCapabilities");
        let state = self.state.lock().unwrap();
        let usable = !state.pinyin_unavailable;
        Ok(Response::new(pb::GetCapabilitiesResponse {
            protocol_version: 1,
            capabilities: vec![pb::CapabilityStatus {
                capability: pb::Capability::Pinyin as i32,
                state: if usable { pb::ServiceState::Available } else { pb::ServiceState::Unavailable } as i32,
                reason: pb::StatusReason::None as i32,
                detail: String::new(),
                usable,
            }],
            backends: Vec::new(),
        }))
    }

    async fn pinyin_key(&self, request: Request<pb::PinyinKeyRequest>) -> Result<Response<pb::PinyinKeyResponse>, Status> {
        self.count("PinyinKey");
        let req = request.into_inner();
        let vk = req.key.map(|k| k.virtual_key).unwrap_or(0);
        let delay = {
            let mut state = self.state.lock().unwrap();
            state.keys_received.push(vk);
            state.key_delay
        };
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        // Decide the fault first, then look up the session; the lock is not held across the session lookup.
        let fault = {
            let mut state = self.state.lock().unwrap();
            if state.pinyin_unavailable {
                Some(pb::ClientErrorCode::CapabilityUnavailable as i32)
            } else {
                state.refuse_next_key.take()
            }
        };
        let outcome = match fault {
            Some(code) => pb::pinyin_key_response::Outcome::Error(pb::ClientError { code, message: String::new() }),
            None => match self.with_session(&req.session_id, |session| key_on_session(session, vk)) {
                Ok(r) => pb::pinyin_key_response::Outcome::Result(r),
                Err(e) => pb::pinyin_key_response::Outcome::Error(e),
            },
        };
        Ok(Response::new(pb::PinyinKeyResponse { outcome: Some(outcome) }))
    }

    async fn pinyin_page(&self, request: Request<pb::PinyinPageRequest>) -> Result<Response<pb::PinyinPageResponse>, Status> {
        self.count("PinyinPage");
        let req = request.into_inner();
        let outcome = if self.state.lock().unwrap().pinyin_unavailable {
            pb::pinyin_page_response::Outcome::Error(client_error(pb::ClientErrorCode::CapabilityUnavailable))
        } else {
            let direction = pb::PageDirection::try_from(req.direction).unwrap_or(pb::PageDirection::Unspecified);
            match self.with_session(&req.session_id, |session| {
                let pages = candidates_for(&session.preedit).len().div_ceil(PAGE_SIZE) as u32;
                match direction {
                    pb::PageDirection::Next if session.page_index + 1 < pages => session.page_index += 1,
                    pb::PageDirection::Previous if session.page_index > 0 => session.page_index -= 1,
                    _ => {}
                }
                session.page()
            }) {
                Ok(page) => pb::pinyin_page_response::Outcome::Page(page),
                Err(e) => pb::pinyin_page_response::Outcome::Error(e),
            }
        };
        Ok(Response::new(pb::PinyinPageResponse { outcome: Some(outcome) }))
    }

    async fn pinyin_select(&self, request: Request<pb::PinyinSelectRequest>) -> Result<Response<pb::PinyinSelectResponse>, Status> {
        self.count("PinyinSelect");
        let req = request.into_inner();
        let outcome = match self.with_session(&req.session_id, |session| select_on_session(session, req.index_in_page, req.snapshot)) {
            Ok(Ok(r)) => pb::pinyin_select_response::Outcome::Result(r),
            Ok(Err(code)) => pb::pinyin_select_response::Outcome::Error(client_error(code)),
            Err(e) => pb::pinyin_select_response::Outcome::Error(e),
        };
        Ok(Response::new(pb::PinyinSelectResponse { outcome: Some(outcome) }))
    }

    async fn pinyin_reset(&self, request: Request<pb::PinyinResetRequest>) -> Result<Response<pb::PinyinResetResponse>, Status> {
        self.count("PinyinReset");
        let req = request.into_inner();
        let outcome = match self.with_session(&req.session_id, |session| session.clear()) {
            Ok(()) => pb::pinyin_reset_response::Outcome::Result(()),
            Err(e) => pb::pinyin_reset_response::Outcome::Error(e),
        };
        Ok(Response::new(pb::PinyinResetResponse { outcome: Some(outcome) }))
    }
}

/// The result of one key on a fake session.
fn key_on_session(session: &mut FakeSession, vk: u32) -> pb::PinyinResult {
    let lost = std::mem::take(&mut session.lose_next);
    if lost {
        session.preedit.clear();
        session.page_index = 0;
        session.bump();
    }
    let unhandled = |s: &FakeSession| result(pb::PinyinOutcome::Unhandled, "", &s.preedit, None, lost);
    match vk {
        0x41..=0x5A => {
            session.preedit.push((vk as u8 + 32) as char);
            session.bump();
            let page = session.page();
            result(pb::PinyinOutcome::Composing, "", &session.preedit, Some(page), lost)
        }
        VK_BACKSPACE => {
            if !session.composing() {
                return unhandled(&*session);
            }
            session.preedit.pop();
            session.bump();
            if session.composing() {
                let page = session.page();
                result(pb::PinyinOutcome::Composing, "", &session.preedit, Some(page), lost)
            } else {
                result(pb::PinyinOutcome::Cancelled, "", "", None, lost)
            }
        }
        VK_ESCAPE => {
            if !session.composing() {
                return unhandled(&*session);
            }
            session.clear();
            result(pb::PinyinOutcome::Cancelled, "", "", None, lost)
        }
        VK_RETURN => {
            if !session.composing() {
                return unhandled(&*session);
            }
            let text = session.preedit.clone();
            session.clear();
            result(pb::PinyinOutcome::Committed, &text, "", None, lost)
        }
        VK_SPACE => {
            if !session.composing() {
                return unhandled(&*session);
            }
            let candidates = candidates_for(&session.preedit);
            let text = candidates.first().map(|s| s.to_string()).unwrap_or_else(|| session.preedit.clone());
            session.clear();
            result(pb::PinyinOutcome::Committed, &text, "", None, lost)
        }
        _ => unhandled(&*session),
    }
}

/// Select a candidate. `Err` is a business error code.
fn select_on_session(session: &mut FakeSession, index: u32, snapshot: u64) -> Result<pb::PinyinResult, pb::ClientErrorCode> {
    if snapshot != 0 && snapshot != session.snapshot {
        return Err(pb::ClientErrorCode::StaleCandidates);
    }
    let all = candidates_for(&session.preedit);
    let pick = session.page_index as usize * PAGE_SIZE + index as usize;
    if !session.composing() || index as usize >= PAGE_SIZE || pick >= all.len() {
        return Err(pb::ClientErrorCode::InvalidCandidate);
    }
    let text = all[pick].to_string();
    session.clear();
    Ok(result(pb::PinyinOutcome::Committed, &text, "", None, false))
}

/// Fake Gateway started on the core's shared tokio runtime (loopback TCP).
pub struct FakeGateway {
    pub state: Arc<Mutex<FakeState>>,
    pub address: GatewayAddress,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl FakeGateway {
    /// When `port` is 0, a free port is picked first.
    pub fn start(port: u16) -> Self {
        let port = if port == 0 { free_port() } else { port };
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        Self::spawn(GatewayAddress::Tcp(addr), Arc::new(Mutex::new(FakeState::default())))
    }

    fn spawn(address: GatewayAddress, state: Arc<Mutex<FakeState>>) -> Self {
        let runtime = pinshuo_frontend_core::connection::runtime();
        let _context = runtime.enter();
        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let service = ClientServiceServer::new(FakeService { state: state.clone() });
        let shutdown = async move {
            let _ = stop_rx.await;
        };
        let GatewayAddress::Tcp(addr) = &address else {
            panic!("the fake gateway only listens on loopback TCP");
        };
        let std_listener: StdTcpListener = StdTcpListener::bind(addr).expect("bind fake gateway port");
        std_listener.set_nonblocking(true).unwrap();
        let task = runtime.spawn(async move {
            let listener = tokio::net::TcpListener::from_std(std_listener).unwrap();
            Server::builder()
                .add_service(service)
                .serve_with_incoming_shutdown(TcpListenerStream::new(listener), shutdown)
                .await
                .expect("fake gateway failed");
        });
        Self { state, address, stop: Some(stop_tx), task: Some(task) }
    }

    /// Text form of the address (`tcp:127.0.0.1:port`), which can be put directly into `PINSHUO_MINI_GATEWAY`.
    pub fn address_text(&self) -> String {
        self.address.to_string()
    }

    /// Graceful stop: stop accepting connections; existing connections close after receiving GOAWAY. Waits for it to actually finish (with a limit).
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            let _ = pinshuo_frontend_core::connection::runtime()
                .block_on(async { tokio::time::timeout(Duration::from_secs(5), task).await });
        }
    }

    /// Restart a brand-new Gateway on the same address (sessions and composition all lost).
    pub fn restart(&mut self) {
        self.stop();
        let fresh = Arc::new(Mutex::new(FakeState::default()));
        *self = Self::spawn(self.address.clone(), fresh);
    }

    /// Simulates the Gateway losing the composition after the backend disconnects: each session's next key result carries `composition_lost`.
    pub fn lose_compositions(&self) {
        for session in self.state.lock().unwrap().sessions.values_mut() {
            session.lose_next = true;
        }
    }

    /// Simulates the pinyin capability being unavailable (backend disconnected). Also drops the composition, matching the Gateway's behavior.
    pub fn set_pinyin_unavailable(&self, unavailable: bool) {
        let mut state = self.state.lock().unwrap();
        state.pinyin_unavailable = unavailable;
        if unavailable {
            for session in state.sessions.values_mut() {
                session.lose_next = true;
            }
        }
    }

    pub fn calls(&self, method: &str) -> usize {
        self.state.lock().unwrap().calls.get(method).copied().unwrap_or(0)
    }

    pub fn session_count(&self) -> usize {
        self.state.lock().unwrap().sessions.len()
    }
}

impl Drop for FakeGateway {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Find a free loopback port.
pub fn free_port() -> u16 {
    StdTcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}
