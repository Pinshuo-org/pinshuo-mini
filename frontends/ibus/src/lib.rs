//! 拼说mini 的 IBus 前端:引擎进程 `ibus-engine-pinshuo-mini` 的库部分。
//!
//! 框架无关的逻辑(Gateway 连接、会话、拼音控制器)在 `pinshuo-frontend-core`;这里只做 IBus 一侧:
//! 手写的 libibus FFI([`ffi`])、把 `IBusEngine` 交给 glib-rs 子类化的薄层([`engine_base`])、
//! 预编辑和候选表怎么画、上屏、GLib 定时器和回主线程([`host`])、哪些按键交给拼音([`keys`])、
//! Gateway 地址的来源([`config`])、引擎本身([`engine`])。

pub mod config;
pub mod engine;
pub mod engine_base;
pub mod ffi;
pub mod host;
pub mod keys;
