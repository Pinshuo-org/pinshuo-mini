//! Fake ClientService server for tests. It only simulates the few behaviors the command line needs; it is not the Gateway:
//! - Fixed candidate table: pinyin `ni` has 7 candidates (two pages of 5), `hao` has 3 candidates, the rest have none.
//! - The capability switch `usable` is toggled by tests to simulate the backend disconnecting.
//! - The snapshot number increments on key, pick and reset; paging does not change it.

use std::collections::HashMap;
use std::net::TcpListener as StdTcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

use pinshuo_proto::client::{
    client_service_server::ClientService, client_service_server::ClientServiceServer,
    close_session_response, open_session_response, pinyin_key_response, pinyin_page_response,
    pinyin_reset_response, pinyin_select_response, BackendStatus, CandidatePage, Capability,
    CapabilityStatus, ClientError, ClientErrorCode, CloseSessionRequest, CloseSessionResponse,
    GetCapabilitiesRequest, GetCapabilitiesResponse, OpenSessionRequest, OpenSessionResponse,
    OpenSessionResult, PageDirection, PinyinKeyRequest, PinyinKeyResponse, PinyinOutcome,
    PinyinPageRequest, PinyinPageResponse, PinyinResetRequest, PinyinResetResponse, PinyinResult,
    PinyinSelectRequest, PinyinSelectResponse, ServiceState, StatusReason,
};
use tokio_stream::wrappers::{TcpListenerStream, UnixListenerStream};
use tonic::transport::Server;
use tonic::{Request, Response, Status};

const PAGE_SIZE: usize = 5;

/// Mutable state of the fake server.
pub struct State {
    pub usable: bool,
    next_session: u64,
    sessions: HashMap<String, Session>,
    snapshot: u64,
}

#[derive(Default)]
struct Session {
    buffer: String,
    page: usize,
}

impl State {
    fn new() -> Self {
        Self {
            usable: true,
            next_session: 0,
            sessions: HashMap::new(),
            snapshot: 1,
        }
    }
}

/// Fixed candidate table.
fn candidates_for(buffer: &str) -> Vec<&'static str> {
    match buffer {
        "ni" => vec!["你", "尼", "泥", "拟", "呢", "腻", "逆"],
        "hao" => vec!["好", "号", "毫"],
        _ => vec![],
    }
}

fn page_of(buffer: &str, page: usize, snapshot: u64) -> CandidatePage {
    let all = candidates_for(buffer);
    let total = all.len();
    let page_count = total.div_ceil(PAGE_SIZE);
    let texts: Vec<String> = all
        .iter()
        .skip(page * PAGE_SIZE)
        .take(PAGE_SIZE)
        .map(|t| t.to_string())
        .collect();
    CandidatePage {
        snapshot,
        page_index: page as u32,
        page_count: page_count as u32,
        page_size: PAGE_SIZE as u32,
        total: total as u32,
        texts,
        highlight_in_page: 0,
    }
}

fn business(code: ClientErrorCode, message: &str) -> ClientError {
    ClientError {
        code: code as i32,
        message: message.to_string(),
    }
}

/// Fake server implementation.
pub struct FakeGateway {
    state: Arc<Mutex<State>>,
}

#[tonic::async_trait]
impl ClientService for FakeGateway {
    async fn open_session(
        &self,
        _request: Request<OpenSessionRequest>,
    ) -> Result<Response<OpenSessionResponse>, Status> {
        let mut state = self.state.lock().unwrap();
        state.next_session += 1;
        let id = format!("s{}", state.next_session);
        state.sessions.insert(id.clone(), Session::default());
        Ok(Response::new(OpenSessionResponse {
            outcome: Some(open_session_response::Outcome::Result(OpenSessionResult {
                session_id: id,
                protocol_version: 1,
            })),
        }))
    }

    async fn close_session(
        &self,
        request: Request<CloseSessionRequest>,
    ) -> Result<Response<CloseSessionResponse>, Status> {
        let mut state = self.state.lock().unwrap();
        let id = request.into_inner().session_id;
        let outcome = if state.sessions.remove(&id).is_some() {
            close_session_response::Outcome::Result(())
        } else {
            close_session_response::Outcome::Error(business(
                ClientErrorCode::UnknownSession,
                "session does not exist",
            ))
        };
        Ok(Response::new(CloseSessionResponse {
            outcome: Some(outcome),
        }))
    }

    async fn get_capabilities(
        &self,
        _request: Request<GetCapabilitiesRequest>,
    ) -> Result<Response<GetCapabilitiesResponse>, Status> {
        let state = self.state.lock().unwrap();
        let (cap_state, reason, connected) = if state.usable {
            (ServiceState::Available, StatusReason::None, true)
        } else {
            (ServiceState::Unavailable, StatusReason::Unreachable, false)
        };
        Ok(Response::new(GetCapabilitiesResponse {
            protocol_version: 1,
            capabilities: vec![CapabilityStatus {
                capability: Capability::Pinyin as i32,
                state: cap_state as i32,
                reason: reason as i32,
                detail: String::new(),
                usable: state.usable,
            }],
            backends: vec![BackendStatus {
                backend_id: "wanxiang".to_string(),
                engine_id: "wanxiang".to_string(),
                capabilities: vec![Capability::Pinyin as i32],
                connected,
                state: cap_state as i32,
                reason: reason as i32,
                detail: String::new(),
            }],
        }))
    }

    async fn pinyin_key(
        &self,
        request: Request<PinyinKeyRequest>,
    ) -> Result<Response<PinyinKeyResponse>, Status> {
        let mut state = self.state.lock().unwrap();
        let request = request.into_inner();
        if !state.usable {
            return Ok(Response::new(PinyinKeyResponse {
                outcome: Some(pinyin_key_response::Outcome::Error(business(
                    ClientErrorCode::CapabilityUnavailable,
                    "pinyin backend unavailable",
                ))),
            }));
        }
        let virtual_key = request.key.map(|k| k.virtual_key).unwrap_or(0);
        let Some(session) = state.sessions.get_mut(&request.session_id) else {
            return Ok(Response::new(PinyinKeyResponse {
                outcome: Some(pinyin_key_response::Outcome::Error(business(
                    ClientErrorCode::UnknownSession,
                    "session does not exist",
                ))),
            }));
        };
        if !(0x41..=0x5A).contains(&virtual_key) {
            return Ok(Response::new(PinyinKeyResponse {
                outcome: Some(pinyin_key_response::Outcome::Error(business(
                    ClientErrorCode::InvalidRequest,
                    "key is not a letter",
                ))),
            }));
        }
        session
            .buffer
            .push((virtual_key as u8 as char).to_ascii_lowercase());
        session.page = 0;
        let buffer = session.buffer.clone();
        state.snapshot += 1;
        let snapshot = state.snapshot;
        let page = page_of(&buffer, 0, snapshot);
        Ok(Response::new(PinyinKeyResponse {
            outcome: Some(pinyin_key_response::Outcome::Result(PinyinResult {
                code: PinyinOutcome::Composing as i32,
                commit_text: String::new(),
                preedit: buffer.clone(),
                cursor: buffer.chars().count() as u32,
                page: if page.total > 0 { Some(page) } else { None },
                composition_lost: false,
            })),
        }))
    }

    async fn pinyin_page(
        &self,
        request: Request<PinyinPageRequest>,
    ) -> Result<Response<PinyinPageResponse>, Status> {
        let mut state = self.state.lock().unwrap();
        let request = request.into_inner();
        let snapshot = state.snapshot;
        let Some(session) = state.sessions.get_mut(&request.session_id) else {
            return Ok(Response::new(PinyinPageResponse {
                outcome: Some(pinyin_page_response::Outcome::Error(business(
                    ClientErrorCode::UnknownSession,
                    "session does not exist",
                ))),
            }));
        };
        let count = candidates_for(&session.buffer).len().div_ceil(PAGE_SIZE);
        let last = count.saturating_sub(1);
        session.page = match PageDirection::try_from(request.direction) {
            Ok(PageDirection::Next) => (session.page + 1).min(last),
            _ => session.page.saturating_sub(1),
        };
        let page = page_of(&session.buffer, session.page, snapshot);
        Ok(Response::new(PinyinPageResponse {
            outcome: Some(pinyin_page_response::Outcome::Page(page)),
        }))
    }

    async fn pinyin_select(
        &self,
        request: Request<PinyinSelectRequest>,
    ) -> Result<Response<PinyinSelectResponse>, Status> {
        let mut state = self.state.lock().unwrap();
        let request = request.into_inner();
        let current = state.snapshot;
        let Some(session) = state.sessions.get_mut(&request.session_id) else {
            return Ok(Response::new(PinyinSelectResponse {
                outcome: Some(pinyin_select_response::Outcome::Error(business(
                    ClientErrorCode::UnknownSession,
                    "session does not exist",
                ))),
            }));
        };
        if request.snapshot != 0 && request.snapshot != current {
            return Ok(Response::new(PinyinSelectResponse {
                outcome: Some(pinyin_select_response::Outcome::Error(business(
                    ClientErrorCode::StaleCandidates,
                    "candidates have expired",
                ))),
            }));
        }
        let all = candidates_for(&session.buffer);
        let position = session.page * PAGE_SIZE + request.index_in_page as usize;
        let on_page = (request.index_in_page as usize) < PAGE_SIZE && position < all.len();
        if !on_page {
            return Ok(Response::new(PinyinSelectResponse {
                outcome: Some(pinyin_select_response::Outcome::Error(business(
                    ClientErrorCode::InvalidCandidate,
                    "no such candidate on this page",
                ))),
            }));
        }
        let commit = all[position].to_string();
        session.buffer.clear();
        session.page = 0;
        state.snapshot += 1;
        Ok(Response::new(PinyinSelectResponse {
            outcome: Some(pinyin_select_response::Outcome::Result(PinyinResult {
                code: PinyinOutcome::Committed as i32,
                commit_text: commit,
                preedit: String::new(),
                cursor: 0,
                page: None,
                composition_lost: false,
            })),
        }))
    }

    async fn pinyin_reset(
        &self,
        request: Request<PinyinResetRequest>,
    ) -> Result<Response<PinyinResetResponse>, Status> {
        let mut state = self.state.lock().unwrap();
        let id = request.into_inner().session_id;
        let outcome = match state.sessions.get_mut(&id) {
            Some(session) => {
                session.buffer.clear();
                session.page = 0;
                state.snapshot += 1;
                pinyin_reset_response::Outcome::Result(())
            }
            None => pinyin_reset_response::Outcome::Error(business(
                ClientErrorCode::UnknownSession,
                "session does not exist",
            )),
        };
        Ok(Response::new(PinyinResetResponse {
            outcome: Some(outcome),
        }))
    }
}

/// Fake server running on a background thread. Tests switch the capability switch through `state`.
pub struct FakeServer {
    pub state: Arc<Mutex<State>>,
    /// Address text for `--address`.
    pub address: String,
}

impl FakeServer {
    pub fn set_usable(&self, usable: bool) {
        self.state.lock().unwrap().usable = usable;
    }
}

/// Starts a Unix socket server on `dir/gateway.sock`.
pub fn spawn_unix(dir: &Path) -> FakeServer {
    let path: PathBuf = dir.join("gateway.sock");
    let state = Arc::new(Mutex::new(State::new()));
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let server_state = state.clone();
    let bind_path = path.clone();
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("test runtime");
        runtime.block_on(async move {
            let listener = tokio::net::UnixListener::bind(&bind_path).expect("bind unix socket");
            ready_tx.send(()).expect("notify ready");
            let service = ClientServiceServer::new(FakeGateway {
                state: server_state,
            });
            let _ = Server::builder()
                .add_service(service)
                .serve_with_incoming(UnixListenerStream::new(listener))
                .await;
        });
    });
    ready_rx.recv().expect("fake server ready");
    FakeServer {
        state,
        address: format!("unix:{}", path.display()),
    }
}

/// Starts a TCP server on a random port of the loopback address.
pub fn spawn_tcp() -> FakeServer {
    let state = Arc::new(Mutex::new(State::new()));
    let std_listener = StdTcpListener::bind("127.0.0.1:0").expect("bind loopback port");
    let addr = std_listener.local_addr().expect("port");
    std_listener.set_nonblocking(true).expect("non-blocking");
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let server_state = state.clone();
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("test runtime");
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(std_listener).expect("convert to async listener");
            ready_tx.send(()).expect("notify ready");
            let service = ClientServiceServer::new(FakeGateway {
                state: server_state,
            });
            let _ = Server::builder()
                .add_service(service)
                .serve_with_incoming(TcpListenerStream::new(listener))
                .await;
        });
    });
    ready_rx.recv().expect("fake server ready");
    FakeServer {
        state,
        address: format!("tcp:{addr}"),
    }
}

/// Runs the `pinshuo-cli` under test. When `address` is `Some`, `--address` is written; when `None`, the environment variable is cleared.
pub fn run_cli(address: Option<&str>, args: &[&str]) -> Output {
    run_cli_with_stdin(address, args, "")
}

/// Same as above, with standard input set to `stdin_text` (used for `session --interactive`).
pub fn run_cli_with_stdin(address: Option<&str>, args: &[&str], stdin_text: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pinshuo-cli"));
    command.env_remove("PINSHUO_GATEWAY_ADDR");
    if let Some(address) = address {
        command.arg("--address").arg(address);
    }
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("start pinshuo-cli");
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().expect("standard input");
        stdin.write_all(stdin_text.as_bytes()).expect("write standard input");
    }
    child.wait_with_output().expect("wait for pinshuo-cli")
}

pub fn stdout_text(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("standard output is UTF-8")
}

pub fn stderr_text(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("standard error is UTF-8")
}
