//! 前端到 Gateway 的唯一连接:一个惰性的 tonic `Channel`,加上"带截止时间的同步调用"。对应完整版的 `gateway-connection.*`。
//!
//! 线程模型:进程里有一个共享的 tokio 多线程运行时([`runtime`]),主线程用 `block_on(timeout(..))` 同步等待,
//! 所以主线程最多等一个超时长度。不能在这个运行时的线程上调用同步方法(`block_on` 会 panic):适配层只在框架的主线程上调用。
//!
//! 连接是惰性的:Gateway 还没起来也不会在创建时失败,按键时才连;Gateway 重启后下一次调用自动重连。

use std::future::Future;
use std::sync::OnceLock;
use std::time::Duration;

use tokio::runtime::{Builder, Runtime};
use tonic::transport::{Channel, Endpoint};
use tonic::{Response, Status};

use crate::address::GatewayAddress;

/// 进程内共享的运行时。第一次用到时才创建。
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

/// 在主线程上同步等一次 gRPC 调用,最多 `timeout`。超时返回 `DeadlineExceeded`。
pub(crate) fn call_with_deadline<T>(
    timeout: Duration,
    fut: impl Future<Output = Result<Response<T>, Status>>,
) -> Result<T, Status> {
    // timeout() 要在运行时上下文里创建(它建一个定时器),所以包进 async 块再 block_on。
    match runtime().block_on(async move { tokio::time::timeout(timeout, fut).await }) {
        Ok(Ok(response)) => Ok(response.into_inner()),
        Ok(Err(status)) => Err(status),
        Err(_) => Err(Status::deadline_exceeded("deadline exceeded")),
    }
}

/// 到 Gateway 的连接。克隆很便宜(共享同一个 channel)。
#[derive(Clone)]
pub struct Connection {
    channel: Channel,
}

impl Connection {
    /// 创建惰性 channel。地址格式不对时报错;连接本身不在这里建立。
    pub fn new(address: &GatewayAddress) -> Result<Self, String> {
        let _guard = runtime().enter();
        let channel = match address {
            GatewayAddress::Unix(path) => unix_channel(path)?,
            GatewayAddress::Tcp(addr) => Endpoint::from_shared(format!("http://{addr}"))
                .map_err(|e| format!("Gateway 地址无效: {e}"))?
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
    // Endpoint 只是占位,真正的连接由 connector 完成。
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
    Err("unix: 地址只在 Unix 系统上可用,这里请用 tcp:127.0.0.1:端口".to_string())
}
