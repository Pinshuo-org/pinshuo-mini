//! 前端 gRPC 服务(`pinshuo.client.v1.ClientService`):IBus、fcitx5、Windows TSF 前端与 Gateway 之间的入口。
//!
//! 实现:会话的打开、关闭与隔离,拼音按键、翻页、选词、重置,以及能力查询(GetCapabilities)。
//!
//! 入口:
//! - [`FrontendListener::bind`]:按配置绑定(回环 TCP 或 Unix socket)。占用、路径已存在、父目录缺失都直接返回
//!   [`FrontendError`],不换地址,也不删除已有文件。
//! - [`FrontendListener::serve`]:把监听交给 [`crate::Gateway`],返回 [`FrontendServer`]。
//! - [`FrontendServer::shutdown`]:释放全部会话(拼音组合在后端 reset),停止服务,删除 socket 文件。
//!
//! 设计要点和与 `protocol/client/client.proto` 的对应,见各子模块的文件头注释。
//! 日志与错误信息只含状态、错误码和会话标识,不含拼音内容。

mod error;
mod pinyin;
mod service;
mod session;
mod transport;

pub use error::FrontendError;
pub use transport::{FrontendListener, FrontendServer};
