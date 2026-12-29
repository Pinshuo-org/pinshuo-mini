//! The platform-independent part of the macOS frontend: everything except the InputMethodKit and AppKit calls, so it is tested on Linux too.
//!
//! - [`keys`]: macOS virtual key codes and modifier flags to keysyms, and which keys reach the pinyin controller at all.
//! - [`marked`]: what a [`PinyinView`](pinshuo_frontend_core::PinyinView) looks like in the system UI (marked text with a UTF-16 caret, candidate list).
//! - [`engine`]: one [`engine::Engine`] per IMK input controller, a [`PinyinController`](pinshuo_frontend_core::PinyinController) plus a
//!   [`engine::Surface`] the glue draws on.
//! - [`main_thread`]: the core's timers and main-thread posts on top of a [`main_thread::Dispatcher`] (the main dispatch queue on macOS).
//! - [`address`]: where the Gateway is.
//!
//! Logs carry method names and status codes only, never input.

pub mod address;
pub mod engine;
pub mod keys;
pub mod main_thread;
pub mod marked;
