//! pinshuo-mini-proxy 的库部分:除传输以外全部平台无关,Linux 上就能跑测试。
//!
//! 分层:
//! - `addr`:Gateway 地址的来源(环境变量、配置文件)。
//! - `host`:前端核心的 `PinyinHost` 在这里的实现:把核心的"画"和"上屏"收集成要发给 DLL 的帧。
//! - `conn`:一条管道连接的协议处理(`Connection::handle`),每条连接一个拼音控制器。
//! - `server`:主循环:所有连接的所有处理都在一个线程上顺序执行(核心的控制器不是 `Send`)。
//! - `transport`:读写帧的抽象;测试用 TCP 回环,Windows 用命名管道(`winpipe`)。
pub mod addr;
pub mod conn;
pub mod host;
pub mod log;
pub mod server;
pub mod transport;
#[cfg(windows)]
pub mod winpipe;
