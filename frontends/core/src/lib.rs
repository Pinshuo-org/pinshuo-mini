//! 拼说mini 前端核心(框架无关)。IBus、fcitx5 和 Windows TSF 的适配层都用它。
//!
//! 不引用任何输入法框架,也不依赖 glib 或 Linux 专有的东西:框架相关的事(画预编辑和候选、上屏、定时器、回主线程、日志)
//! 由适配层经 [`host`] 里的 trait 注入。Gateway 地址的写法在 Windows 上是 `tcp:127.0.0.1:端口`,Linux 上可以是 `unix:/绝对路径`。
//!
//! 主要入口:
//! - [`address::GatewayAddress::parse`]:解析地址(与 Gateway 的 `gateway.listen` 同一套写法)。
//! - [`client::Client`]:带截止时间的同步调用(会话、拼音按键、翻页、选词、重置、能力快照)。
//! - [`pinyin::PinyinController`]:拼音状态机。适配层把按键交给它,把 [`types::PinyinView`] 画出来。
//! - [`host::PinyinHost`]:适配层实现它。
//!
//! 模块对应完整版的 `frontends/core` 中的同名或相近文件(见 `repos/pinshuo/frontends/core`,只读参考)。
//! 去掉了语音、界面辅助进程(ui helper)、多引擎、流式分段、词表、符号设置和状态托盘。
//!
//! 日志只含方法名、状态码、错误码和状态变化,不含拼音、预编辑、候选和上屏文字。

pub mod address;
pub mod client;
pub mod connection;
pub mod host;
pub mod keymap;
pub mod pinyin;
pub mod session;
pub mod types;

pub use address::{GatewayAddress, GATEWAY_ADDR_ENV};
pub use client::{Client, DEFAULT_CALL_TIMEOUT, DEFAULT_SELECT_TIMEOUT};
pub use connection::Connection;
pub use host::{MainPoster, PinyinHost, TimerHandle, UiHost};
pub use pinyin::PinyinController;
pub use types::{
    Capabilities, CallFailure, CandidatePageView, ErrorCode, FailureKind, Outcome, PageDirection,
    PinyinReply, PinyinView,
};
