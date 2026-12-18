//! Pinshuo Wanxiang backend (`pinshuo-backend-wanxiang`).
//!
//! Drives the Wanxiang pinyin scheme with librime and provides `EngineService` per `protocol/engine/engine.proto`, declaring pinyin capability only.
//! mini's protocol has no speech-related RPC.
//!
//! Layers:
//! - [`ime`]: the input-method engine abstraction [`Ime`]. The real implementation [`rime::RimeIme`] calls librime through a C shim;
//!   [`mock::MockIme`] is a deterministic stand-in for tests.
//! - [`engine`]: protocol-layer session state: the mapping from `session_id` to librime sessions, candidate snapshots, and translation of result codes.
//! - [`service`], [`server`]: the gRPC service and the listen address.
//!
//! Privacy: pinyin, pre-edit text, candidates and committed text are never written to logs. Logs record only counts, status and fixed messages.

pub mod engine;
pub mod error;
pub mod ime;
pub mod keymap;
pub mod mock;
pub mod rime;
pub mod server;
pub mod service;

pub use engine::{Engine, EngineConfig, Health};
pub use error::WanxiangError;
pub use ime::{Ime, ImeContext};
pub use server::{start, ListenAddr, WanxiangServer};
