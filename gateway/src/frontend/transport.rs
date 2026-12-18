//! Frontend transport layer: binds the listen address (loopback TCP or Unix socket), accepts connections, and tags each connection with a connection ID.
//!
//! - The connection ID (`ConnId`) is placed into each request's extensions through tonic's `Connected` mechanism; OpenSession uses it to record which connection a session belongs to.
//! - When a connection closes (`TrackedIo` is dropped), all sessions opened on it are released (`session::connection_closed`).
//! - The Unix socket file's permissions are set to 0600, so only this user can connect; an existing path is not overwritten.
//! - Shutting down the service: first release all sessions (pinyin compositions are reset on the backend), then stop accepting connections; in-flight requests get a grace period, after which the service is aborted.
//!   The socket file is deleted on shutdown.

use std::io;
use std::net::SocketAddr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use crate::{Gateway, ListenAddress};
use pinshuo_proto::client::client_service_server::ClientServiceServer;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, UnixListener};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_stream::wrappers::{TcpListenerStream, UnixListenerStream};
use tokio_stream::{Stream, StreamExt};
use tonic::transport::server::Connected;

use super::error::FrontendError;
use super::service::ClientServiceImpl;
use super::session::{self, ConnId, Core};

/// How long to wait for in-flight requests and connections to finish on shutdown. After that, the service task is aborted.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

/// A bound frontend listener. Binding is separate from serving, so a startup failure can be reported before the Gateway starts.
pub struct FrontendListener {
    listener: Listener,
}

enum Listener {
    Unix {
        listener: UnixListener,
        path: PathBuf,
    },
    Tcp {
        listener: TcpListener,
        address: SocketAddr,
    },
}

impl FrontendListener {
    /// Binds according to the configuration. If the address is in use, the path exists, or the parent directory is missing, an error is returned directly; the address is not changed and existing files are not deleted.
    pub async fn bind(address: &ListenAddress) -> Result<Self, FrontendError> {
        match address {
            ListenAddress::Unix(path) => bind_unix(path).await,
            ListenAddress::Tcp(addr) => bind_tcp(*addr).await,
        }
    }

    /// For TCP, returns the actually bound address (when the port is 0, the system-assigned port is obtained). Returns None for a Unix socket.
    pub fn local_addr(&self) -> Option<SocketAddr> {
        match &self.listener {
            Listener::Tcp { address, .. } => Some(*address),
            Listener::Unix { .. } => None,
        }
    }

    /// The Unix socket path. Returns None for TCP.
    pub fn socket_path(&self) -> Option<&Path> {
        match &self.listener {
            Listener::Unix { path, .. } => Some(path),
            Listener::Tcp { .. } => None,
        }
    }

    /// Starts serving. Ownership of the Gateway passes to the service; sessions are released by [`FrontendServer::shutdown`] when the service is closed.
    pub fn serve(self, gateway: Arc<Gateway>) -> FrontendServer {
        let core = Core::new(gateway);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let service = ClientServiceServer::new(ClientServiceImpl::new(core.clone()));
        let socket_path = self.socket_path().map(Path::to_path_buf);
        let local_addr = self.local_addr();

        let task = match self.listener {
            Listener::Unix { listener, .. } => {
                let incoming = tracked(UnixListenerStream::new(listener), core.clone());
                spawn_server(service, incoming, shutdown_rx)
            }
            Listener::Tcp { listener, .. } => {
                // Disable Nagle (TCP_NODELAY): tonic's serve_with_incoming does not set it for us. Without it, one reply's header, data and trailer
                // go out as several small segments; the later segments wait for the ACK of the earlier ones, and with the peer's delayed ACK this adds about 40 ms, on every key press.
                let incoming = tracked(
                    TcpListenerStream::new(listener).map(|accepted| {
                        accepted.and_then(|stream| {
                            stream.set_nodelay(true)?;
                            Ok(stream)
                        })
                    }),
                    core.clone(),
                );
                spawn_server(service, incoming, shutdown_rx)
            }
        };

        FrontendServer {
            core,
            shutdown: Some(shutdown_tx),
            task: Some(task),
            socket_path,
            local_addr,
        }
    }
}

async fn bind_unix(path: &Path) -> Result<FrontendListener, FrontendError> {
    // symlink_metadata also detects dangling symbolic links; they likewise count as "already exists".
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(FrontendError::SocketPathExists {
            path: path.to_path_buf(),
        });
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.is_dir() {
            return Err(FrontendError::SocketParentMissing {
                path: path.to_path_buf(),
            });
        }
    }
    let listener = UnixListener::bind(path).map_err(|source| FrontendError::Bind {
        address: path.display().to_string(),
        source,
    })?;
    // Only this user can connect. On failure, the just-created socket is removed, so no file with unknown permissions is left behind.
    if let Err(source) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)) {
        let _ = std::fs::remove_file(path);
        return Err(FrontendError::Bind {
            address: path.display().to_string(),
            source,
        });
    }
    Ok(FrontendListener {
        listener: Listener::Unix {
            listener,
            path: path.to_path_buf(),
        },
    })
}

async fn bind_tcp(addr: SocketAddr) -> Result<FrontendListener, FrontendError> {
    let listener = TcpListener::bind(addr).await.map_err(|source| {
        if source.kind() == io::ErrorKind::AddrInUse {
            FrontendError::AddressInUse {
                address: addr.to_string(),
            }
        } else {
            FrontendError::Bind {
                address: addr.to_string(),
                source,
            }
        }
    })?;
    let address = listener
        .local_addr()
        .map_err(|source| FrontendError::Bind {
            address: addr.to_string(),
            source,
        })?;
    Ok(FrontendListener {
        listener: Listener::Tcp { listener, address },
    })
}

/// A running frontend service.
pub struct FrontendServer {
    core: Arc<Core>,
    shutdown: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<Result<(), tonic::transport::Error>>>,
    socket_path: Option<PathBuf>,
    local_addr: Option<SocketAddr>,
}

impl FrontendServer {
    /// For TCP, returns the actual address. Returns None for a Unix socket.
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.local_addr
    }

    /// The Unix socket path. Returns None for TCP.
    pub fn socket_path(&self) -> Option<&Path> {
        self.socket_path.as_deref()
    }

    /// Shuts down the service: releases all sessions, stops accepting connections, waits for in-flight requests (with a grace period), and deletes the socket file.
    pub async fn shutdown(mut self) -> Result<(), FrontendError> {
        // First mark the session table as closing and take out all sessions: no new sessions are accepted afterwards, so none is missed during release.
        for session in self.core.close_all() {
            session::release(&self.core, &session).await;
        }
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        let mut result = Ok(());
        if let Some(mut task) = self.task.take() {
            match tokio::time::timeout(SHUTDOWN_GRACE, &mut task).await {
                Ok(joined) => {
                    result = match joined? {
                        Ok(()) => Ok(()),
                        Err(err) => Err(FrontendError::Serve(err)),
                    };
                }
                // In-flight connections did not finish within the grace period; abort the service task.
                Err(_) => task.abort(),
            }
        }
        self.remove_socket();
        result
    }

    fn remove_socket(&self) {
        if let Some(path) = &self.socket_path {
            // Ignore it if the file no longer exists (for example, deleted externally); the socket is only a temporary file created by this process.
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Drop for FrontendServer {
    /// Dropped without calling shutdown: stops the service and deletes the socket file. Sessions are released through the connection-closed path.
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.remove_socket();
    }
}

/// Runs the tonic service in the background until `shutdown` is triggered.
fn spawn_server<T, I>(
    service: ClientServiceServer<ClientServiceImpl>,
    incoming: I,
    shutdown: oneshot::Receiver<()>,
) -> JoinHandle<Result<(), tonic::transport::Error>>
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    I: Stream<Item = io::Result<TrackedIo<T>>> + Send + 'static,
{
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming_shutdown(incoming, async {
                let _ = shutdown.await;
            })
            .await
    })
}

/// Wraps each accepted connection in `TrackedIo`, assigning each connection a new connection ID.
fn tracked<S, T>(incoming: S, core: Arc<Core>) -> impl Stream<Item = io::Result<TrackedIo<T>>>
where
    S: Stream<Item = io::Result<T>>,
    T: AsyncRead + AsyncWrite + Unpin,
{
    incoming.map(move |accepted| {
        accepted.map(|stream| TrackedIo {
            inner: stream,
            conn: core.next_connection(),
            core: core.clone(),
        })
    })
}

/// Wraps one connection: records its connection ID, and releases the sessions it opened when the connection is dropped.
pub(crate) struct TrackedIo<T> {
    inner: T,
    conn: ConnId,
    core: Arc<Core>,
}

impl<T> Drop for TrackedIo<T> {
    fn drop(&mut self) {
        session::connection_closed(&self.core, self.conn);
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for TrackedIo<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for TrackedIo<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

impl<T> Connected for TrackedIo<T> {
    type ConnectInfo = ConnId;

    fn connect_info(&self) -> ConnId {
        self.conn
    }
}
