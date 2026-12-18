//! Listen address, in-process startup and shutdown. (The listen address format and validation match the mock backend's.)
//!
//! The listen address accepts only two forms: `unix:/absolute path` and `tcp:127.0.0.1:port` (loopback addresses only).
//! Other forms are rejected with an error, and do not fall back to another transport.

use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use pinshuo_proto::engine::engine_service_server::EngineServiceServer;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, UnixListener};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_stream::wrappers::{TcpListenerStream, UnixListenerStream};
use tokio_stream::StreamExt;
use tokio_stream::Stream;
use tonic::transport::server::{Connected, Router};
use tonic::transport::Server;

use crate::engine::Engine;
use crate::error::WanxiangError;
use crate::service::Service;

/// Listen address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenAddr {
    /// Unix socket path: must be absolute, its parent directory must exist, and the path itself must not exist.
    Unix(PathBuf),
    /// Loopback TCP address. When the port is 0 the system assigns one; the actual address is in [`WanxiangServer::addr`].
    Tcp(SocketAddr),
}

impl ListenAddr {
    /// Semantic checks: absolute path and parent directory, loopback address. Called before startup.
    pub fn validate(&self) -> Result<(), WanxiangError> {
        match self {
            ListenAddr::Unix(path) => validate_unix_path(path),
            ListenAddr::Tcp(addr) => {
                if addr.ip().is_loopback() {
                    Ok(())
                } else {
                    Err(WanxiangError::Config(format!(
                        "tcp listening only allows loopback addresses, got {}",
                        addr.ip()
                    )))
                }
            }
        }
    }
}

fn validate_unix_path(path: &Path) -> Result<(), WanxiangError> {
    if !path.is_absolute() {
        return Err(WanxiangError::Config(
            "the unix listen path must be an absolute path (unix:/path)".to_string(),
        ));
    }
    let parent = path.parent().ok_or_else(|| {
        WanxiangError::Config("the unix listen path has no parent directory".to_string())
    })?;
    if !parent.is_dir() {
        return Err(WanxiangError::Config(format!(
            "the parent directory of the unix listen path does not exist: {}",
            parent.display()
        )));
    }
    if path.exists() {
        return Err(WanxiangError::Config(format!(
            "the unix listen path already exists and will not be overwritten: {}",
            path.display()
        )));
    }
    Ok(())
}

impl FromStr for ListenAddr {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let addr = if let Some(path) = s.strip_prefix("unix:") {
            ListenAddr::Unix(PathBuf::from(path))
        } else if let Some(sock) = s.strip_prefix("tcp:") {
            let addr: SocketAddr = sock
                .parse()
                .map_err(|_| format!("invalid tcp address (requires tcp:127.0.0.1:port): {s}"))?;
            ListenAddr::Tcp(addr)
        } else {
            return Err(format!(
                "invalid listen address: only unix:/path or tcp:127.0.0.1:port is accepted, got: {s}"
            ));
        };
        addr.validate().map_err(|e| e.to_string())?;
        Ok(addr)
    }
}

impl fmt::Display for ListenAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ListenAddr::Unix(path) => write!(f, "unix:{}", path.display()),
            ListenAddr::Tcp(addr) => write!(f, "tcp:{addr}"),
        }
    }
}

/// A running Wanxiang backend. Dropping it shuts down the service; call [`WanxiangServer::shutdown`] when you need to confirm that shutdown has completed.
pub struct WanxiangServer {
    addr: ListenAddr,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<Result<(), tonic::transport::Error>>>,
}

impl WanxiangServer {
    /// The address actually listened on (when the port is 0, the real assigned port).
    pub fn addr(&self) -> &ListenAddr {
        &self.addr
    }

    /// Waits for the service to end (when the transport is interrupted). While the service runs normally, it waits indefinitely.
    pub async fn wait_closed(&mut self) -> Result<(), WanxiangError> {
        match self.task.take() {
            Some(task) => join(task).await,
            None => Ok(()),
        }
    }

    /// Requests shutdown and waits for it to finish. The Unix socket file is deleted before this returns.
    pub async fn shutdown(mut self) -> Result<(), WanxiangError> {
        if let Some(stop) = self.stop.take() {
            // A failed send is normal when the receiver has already ended; ignore it.
            let _ = stop.send(());
        }
        match self.task.take() {
            Some(task) => join(task).await,
            None => Ok(()),
        }
    }
}

async fn join(task: JoinHandle<Result<(), tonic::transport::Error>>) -> Result<(), WanxiangError> {
    task.await
        .map_err(WanxiangError::Join)?
        .map_err(WanxiangError::Transport)
}

/// Starts the service in the current tokio runtime. Returns an error directly if the address is invalid.
/// The engine may not be ready yet: the health status reports starting, and it becomes ready once the input method is attached.
pub async fn start(listen: ListenAddr, engine: Arc<Engine>) -> Result<WanxiangServer, WanxiangError> {
    listen.validate()?;

    let router = Server::builder().add_service(EngineServiceServer::new(Service::new(engine)));
    let (stop_tx, stop_rx) = oneshot::channel();

    let (addr, task) = match listen {
        ListenAddr::Unix(path) => {
            let listener = UnixListener::bind(&path)?;
            let task = tokio::spawn(serve(
                router,
                UnixListenerStream::new(listener),
                stop_rx,
                Some(path.clone()),
            ));
            (ListenAddr::Unix(path), task)
        }
        ListenAddr::Tcp(addr) => {
            let listener = TcpListener::bind(addr).await?;
            let bound = listener.local_addr()?;
            let task = tokio::spawn(serve(
                router,
                // Disable Nagle (TCP_NODELAY): tonic's serve_with_incoming does not set it for us. Without it, one reply's header, body and trailer go out as several
                // small segments, and the later segment waits for the ACK of the earlier one; with the peer's delayed ACK, every key press in a long composition (hundreds of letters) gains tens of milliseconds.
                // The Gateway's own listener and its connections to the backend have done this from the start (`gateway/src/frontend/transport.rs`, `gateway/src/backend.rs`).
                TcpListenerStream::new(listener).map(|accepted| {
                    accepted.and_then(|stream| {
                        stream.set_nodelay(true)?;
                        Ok(stream)
                    })
                }),
                stop_rx,
                None,
            ));
            (ListenAddr::Tcp(bound), task)
        }
    };
    Ok(WanxiangServer {
        addr,
        stop: Some(stop_tx),
        task: Some(task),
    })
}

/// Runs the service until a shutdown signal or transport error. Deletes the socket file on exit.
async fn serve<I, IO, IE>(
    router: Router,
    incoming: I,
    stop: oneshot::Receiver<()>,
    socket: Option<PathBuf>,
) -> Result<(), tonic::transport::Error>
where
    I: Stream<Item = Result<IO, IE>> + Send + 'static,
    IO: AsyncRead + AsyncWrite + Connected + Unpin + Send + 'static,
    IE: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let result = router
        .serve_with_incoming_shutdown(incoming, async {
            // A dropped sender also counts as shutdown.
            let _ = stop.await;
        })
        .await;
    if let Some(path) = socket {
        let _ = std::fs::remove_file(path);
    }
    result
}
