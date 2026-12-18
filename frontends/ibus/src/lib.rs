//! IBus frontend for Pinshuo mini: the library part of the engine process `ibus-engine-pinshuo-mini`.
//!
//! Framework-independent logic (Gateway connection, session, pinyin controller) lives in `pinshuo-frontend-core`; this crate only does the IBus side:
//! the hand-written libibus FFI ([`ffi`]), the thin layer that hands `IBusEngine` to glib-rs subclassing ([`engine_base`]),
//! how the preedit and candidate table are drawn, commit, GLib timers and returning to the main thread ([`host`]), which keys go to pinyin ([`keys`]),
//! the source of the Gateway address ([`config`]), and the engine itself ([`engine`]).

pub mod config;
pub mod engine;
pub mod engine_base;
pub mod ffi;
pub mod host;
pub mod keys;
