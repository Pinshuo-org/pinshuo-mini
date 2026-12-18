//! Pinshuo mini frontend core (framework-independent). The IBus, fcitx5 and Windows TSF adapters all use it.
//!
//! It references no input-framework and depends on neither glib nor anything Linux-specific: framework-related work (drawing the preedit and candidates, committing, timers, returning to the main thread, logging)
//! is injected by the adapter through the traits in [`host`]. On Windows the Gateway address is written `tcp:127.0.0.1:port`; on Linux it can be `unix:/absolute/path`.
//!
//! Main entry points:
//! - [`address::GatewayAddress::parse`]: parses an address (the same syntax as the Gateway's `gateway.listen`).
//! - [`client::Client`]: synchronous calls with deadlines (session, pinyin keys, paging, picking, reset, capability snapshot).
//! - [`pinyin::PinyinController`]: the pinyin state machine. The adapter passes keys to it and draws the [`types::PinyinView`].
//! - [`host::PinyinHost`]: implemented by the adapter.
//!
//! The modules correspond to the same or similar files in the full version's `frontends/core` (see `repos/pinshuo/frontends/core`, read-only reference).
//! Removed: speech, the UI helper process, multiple engines, streaming segmentation, word lists, symbol settings and the status tray.
//!
//! Logs contain only method names, status codes, error codes and state changes; they contain no pinyin, preedit, candidates or committed text.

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
