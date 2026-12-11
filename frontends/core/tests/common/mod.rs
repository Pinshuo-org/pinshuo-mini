//! 测试共用的东西:进程内的假 Gateway(真的 tonic 服务端,实现 `ClientService`)、记录画面和上屏的假适配层。
//!
//! 假 Gateway 有一个极小的拼音表(`ni`、`hao`),够测按键流程:输入、候选、翻页、选词、上屏、取消、重置。
//! 另有故障注入:拼音不可用、下一个键被拒绝、组合丢失、响应变慢,以及停止后用同一地址重启(会话全部丢失)。
//! 测试通过 [`FakeGateway::state`] 直接检查它的内部状态(会话数、组合内容、调用次数),不靠猜。

#![allow(dead_code)] // 各测试文件用到的东西不同

use std::collections::HashMap;
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pinshuo_frontend_core::{
    CandidatePageView, Client, Connection, GatewayAddress, MainPoster, PinyinHost, PinyinView,
    TimerHandle, UiHost, DEFAULT_CALL_TIMEOUT,
};
use pinshuo_proto::client as pb;
use pinshuo_proto::client::client_service_server::{ClientService, ClientServiceServer};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_stream::wrappers::{TcpListenerStream, UnixListenerStream};
use tonic::transport::Server;
use tonic::{Request, Response, Status};

/// 每页候选数(与 Gateway 的默认一致)。
pub const PAGE_SIZE: usize = 5;

/// 假拼音表:输入的拼音 → 候选。
pub fn candidates_for(preedit: &str) -> Vec<&'static str> {
    match preedit {
        "ni" => vec!["你", "尼", "妮", "泥", "倪", "拟", "腻", "逆", "匿", "溺", "昵", "呢"],
        "hao" => vec!["好", "号", "浩", "豪", "毫"],
        _ => Vec::new(),
    }
}

/// 假 Gateway 的内部状态。
#[derive(Default)]
pub struct FakeState {
    pub sessions: HashMap<String, FakeSession>,
    next_session: u64,
    /// 拼音不可用:所有 `PinyinKey` 等拼音调用返回 `CAPABILITY_UNAVAILABLE`。
    pub pinyin_unavailable: bool,
    /// 下一次 `PinyinKey` 返回这个 `ClientErrorCode`(只一次)。
    pub refuse_next_key: Option<i32>,
    /// 每次 `PinyinKey` 都先等这么久(测超时用)。
    pub key_delay: Duration,
    /// 每个方法被调用的次数。
    pub calls: HashMap<&'static str, usize>,
    /// 每次 `PinyinKey` 收到的虚拟键,按顺序(测分流用)。
    pub keys_received: Vec<u32>,
    /// 协议版本(`OpenSession` 回报的值)。
    pub protocol_version: u32,
}

#[derive(Clone, Default)]
pub struct FakeSession {
    pub preedit: String,
    pub page_index: u32,
    pub snapshot: u64,
    /// 下一个调用时丢弃组合(模拟后端断开后 Gateway 丢了组合)。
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

/// 假服务端的实现。状态放在共享的 `Mutex` 里;锁不跨 await。
#[derive(Clone)]
pub struct FakeService {
    pub state: Arc<Mutex<FakeState>>,
}

impl FakeService {
    fn count(&self, method: &'static str) {
        *self.state.lock().unwrap().calls.entry(method).or_default() += 1;
    }

    /// 查找会话;不存在时返回 `UNKNOWN_SESSION` 的错误值。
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
        // 先决定故障,再查会话;锁不跨越查会话的调用。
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

/// 一个键在假会话上的结果。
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

/// 选词。`Err` 是业务错误码。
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

/// 在本进程的 tokio 运行时上启动的假 Gateway。
pub struct FakeGateway {
    pub state: Arc<Mutex<FakeState>>,
    pub address: GatewayAddress,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl FakeGateway {
    /// Unix socket。`path` 若已存在会先删掉(测试目录是临时的)。
    pub fn start_unix(path: &Path) -> Self {
        let address = GatewayAddress::Unix(path.to_path_buf());
        Self::spawn(address, Arc::new(Mutex::new(FakeState::default())))
    }

    /// 回环 TCP。`port` 为 0 时先挑一个空闲端口。
    pub fn start_tcp(port: u16) -> Self {
        let port = if port == 0 { free_port() } else { port };
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        Self::spawn(GatewayAddress::Tcp(addr), Arc::new(Mutex::new(FakeState::default())))
    }

    fn spawn(address: GatewayAddress, state: Arc<Mutex<FakeState>>) -> Self {
        let _runtime_context = pinshuo_frontend_core::connection::runtime().enter();
        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let service = ClientServiceServer::new(FakeService { state: state.clone() });
        let shutdown = async move {
            let _ = stop_rx.await;
        };
        let task = match &address {
            GatewayAddress::Unix(path) => {
                let _ = std::fs::remove_file(path);
                let listener = tokio::net::UnixListener::bind(path).expect("bind fake gateway socket");
                pinshuo_frontend_core::connection::runtime().spawn(async move {
                    Server::builder()
                        .add_service(service)
                        .serve_with_incoming_shutdown(UnixListenerStream::new(listener), shutdown)
                        .await
                        .expect("fake gateway (unix) failed");
                })
            }
            GatewayAddress::Tcp(addr) => {
                let std_listener: StdTcpListener = StdTcpListener::bind(addr).expect("bind fake gateway port");
                std_listener.set_nonblocking(true).unwrap();
                pinshuo_frontend_core::connection::runtime().spawn(async move {
                    let listener = tokio::net::TcpListener::from_std(std_listener).unwrap();
                    Server::builder()
                        .add_service(service)
                        .serve_with_incoming_shutdown(TcpListenerStream::new(listener), shutdown)
                        .await
                        .expect("fake gateway (tcp) failed");
                })
            }
        };
        Self { state, address, stop: Some(stop_tx), task: Some(task) }
    }

    /// 优雅停止:不再接受连接,已有连接收到 GOAWAY 后关闭。等它真正结束(有上限)。
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            let _ = pinshuo_frontend_core::connection::runtime()
                .block_on(async { tokio::time::timeout(Duration::from_secs(5), task).await });
        }
    }

    /// 用同一个地址重新启动一个全新的 Gateway(会话、组合全部丢失)。
    pub fn restart(&mut self) {
        self.stop();
        let fresh = Arc::new(Mutex::new(FakeState::default()));
        *self = Self::spawn(self.address.clone(), fresh);
    }

    /// 模拟后端断开后 Gateway 丢了组合:每个会话的下一个键结果带 `composition_lost`。
    pub fn lose_compositions(&self) {
        for session in self.state.lock().unwrap().sessions.values_mut() {
            session.lose_next = true;
        }
    }

    /// 模拟拼音能力不可用(后端断开)。同时丢弃组合,与 Gateway 的行为一致。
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

/// 找一个空闲的回环端口。
pub fn free_port() -> u16 {
    StdTcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// 给一个地址做客户端(惰性连接,不会在这里失败)。
pub fn client_for(address: &GatewayAddress, frontend: &str) -> Rc<Client> {
    client_with_timeout(address, DEFAULT_CALL_TIMEOUT, frontend)
}

pub fn client_with_timeout(address: &GatewayAddress, timeout: Duration, frontend: &str) -> Rc<Client> {
    let connection = Connection::new(address).expect("valid address");
    Rc::new(Client::new(connection, timeout, frontend))
}

pub fn socket_path(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("gateway.sock")
}

/// 记录画面、上屏和日志的假适配层。日志和上屏的内容由测试检查。
#[derive(Default)]
pub struct RecordingHost {
    pub renders: std::cell::RefCell<Vec<PinyinView>>,
    pub commits: std::cell::RefCell<Vec<String>>,
    pub logs: std::cell::RefCell<Vec<String>>,
}

impl RecordingHost {
    pub fn last_render(&self) -> PinyinView {
        self.renders.borrow().last().cloned().expect("at least one render")
    }

    pub fn all_logs(&self) -> String {
        self.logs.borrow().join("\n")
    }
}

impl UiHost for RecordingHost {
    fn start_timer(&self, _delay: Duration, _f: Box<dyn FnOnce()>) -> TimerHandle {
        TimerHandle::inert()
    }
    fn main_thread_poster(&self) -> MainPoster {
        Arc::new(|f: Box<dyn FnOnce() + Send>| f())
    }
    fn log_info(&self, message: &str) {
        self.logs.borrow_mut().push(message.to_string());
    }
    fn log_warn(&self, message: &str) {
        self.logs.borrow_mut().push(message.to_string());
    }
}

impl PinyinHost for RecordingHost {
    fn render(&self, view: &PinyinView) {
        self.renders.borrow_mut().push(view.clone());
    }
    fn commit(&self, text: &str) {
        self.commits.borrow_mut().push(text.to_string());
    }
}

/// 候选页的期望值(测试里写具体取值用)。
pub fn page(snapshot: u64, index: u32, count: u32, total: u32, texts: &[&str]) -> CandidatePageView {
    CandidatePageView {
        snapshot,
        page_index: index,
        page_count: count,
        page_size: PAGE_SIZE as u32,
        total,
        texts: texts.iter().map(|s| s.to_string()).collect(),
        highlight_in_page: 0,
    }
}

/// 键符号。
pub const K_N: u32 = 0x6E;
pub const K_I: u32 = 0x69;
pub const K_H: u32 = 0x68;
pub const K_A: u32 = 0x61;
pub const K_O: u32 = 0x6F;
pub const K_X: u32 = 0x78;
pub const K_SPACE: u32 = 0x20;
pub const K_RETURN: u32 = 0xff0d;
pub const K_ESCAPE: u32 = 0xff1b;
pub const K_BACKSPACE: u32 = 0xff08;
pub const K_PAGE_UP: u32 = 0xff55;
pub const K_PAGE_DOWN: u32 = 0xff56;
pub fn digit(n: u32) -> u32 {
    0x30 + n
}
