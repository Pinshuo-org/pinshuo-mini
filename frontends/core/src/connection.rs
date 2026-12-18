//! The single connection from the frontend to the Gateway: a lazy tonic `Channel`, plus "synchronous calls with a deadline". Corresponds to `gateway-connection.*` in the full version.
//!
//! Threading model: the process has one shared tokio multi-thread runtime ([`runtime`]); the main thread waits synchronously with `block_on(timeout(..))`,
//! so the main thread waits at most one timeout. Synchronous methods must not be called on this runtime's threads (`block_on` would panic): the adapter calls them only on the framework's main thread.
//!
//! The connection is lazy: it does not fail at creation even if the Gateway is not up yet; it connects on the first key. After a Gateway restart, the next call reconnects automatically.

use std::future::Future;
use std::sync::OnceLock;
use std::time::Duration;

use tokio::runtime::{Builder, Runtime};
use tonic::transport::{Channel, Endpoint};
use tonic::{Response, Status};

use crate::address::GatewayAddress;

/// Runtime shared within the process. Created on first use.
pub fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("pinshuo-grpc")
            .enable_all()
            .build()
            .expect("cannot start the pinshuo async runtime")
    })
}

/// Waits synchronously on one gRPC call on the main thread, for at most `timeout`. Returns `DeadlineExceeded` on timeout.
pub(crate) fn call_with_deadline<T>(
    timeout: Duration,
    fut: impl Future<Output = Result<Response<T>, Status>>,
) -> Result<T, Status> {
    // timeout() must be created inside the runtime context (it creates a timer), so it is wrapped in an async block before block_on.
    match runtime().block_on(async move { tokio::time::timeout(timeout, fut).await }) {
        Ok(Ok(response)) => Ok(response.into_inner()),
        Ok(Err(status)) => Err(status),
        Err(_) => Err(Status::deadline_exceeded("deadline exceeded")),
    }
}

/// Connection to the Gateway. Cloning is cheap (they share the same channel).
#[derive(Clone)]
pub struct Connection {
    channel: Channel,
}

impl Connection {
    /// Creates a lazy channel. Reports an error when the address format is wrong; the connection itself is not established here.
    pub fn new(address: &GatewayAddress) -> Result<Self, String> {
        let _guard = runtime().enter();
        let channel = match address {
            GatewayAddress::Unix(path) => unix_channel(path)?,
            GatewayAddress::Tcp(addr) => Endpoint::from_shared(format!("http://{addr}"))
                .map_err(|e| format!("invalid Gateway address: {e}"))?
                .connect_timeout(Duration::from_secs(2))
                .connect_lazy(),
        };
        Ok(Self { channel })
    }

    pub(crate) fn channel(&self) -> Channel {
        self.channel.clone()
    }
}

#[cfg(unix)]
fn unix_channel(path: &std::path::Path) -> Result<Channel, String> {
    use hyper_util::rt::TokioIo;
    use tonic::codegen::http::Uri;

    let path = path.to_path_buf();
    // The Endpoint is only a placeholder; the real connection is made by the connector.
    Ok(
        Endpoint::from_static("http://pinshuo.local").connect_with_connector_lazy(
            tower::service_fn(move |_: Uri| {
                let path = path.clone();
                async move { tokio::net::UnixStream::connect(path).await.map(TokioIo::new) }
            }),
        ),
    )
}

#[cfg(not(unix))]
fn unix_channel(_path: &std::path::Path) -> Result<Channel, String> {
    Err("unix: addresses are only available on Unix systems; use tcp:127.0.0.1:port here".to_string())
}
