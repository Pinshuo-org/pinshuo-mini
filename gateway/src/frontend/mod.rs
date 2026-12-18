//! Frontend gRPC service (`pinshuo.client.v1.ClientService`): the entry point between the IBus, fcitx5 and Windows TSF frontends and the Gateway.
//!
//! Implements: opening, closing and isolating sessions; pinyin keys, paging, selection and reset; and capability queries (GetCapabilities).
//!
//! Entry points:
//! - [`FrontendListener::bind`]: binds according to the configuration (loopback TCP or Unix socket). Address in use, an existing path, or a missing parent directory all return immediately with
//!   [`FrontendError`]; the address is not changed and existing files are not deleted.
//! - [`FrontendListener::serve`]: hands the listener to [`crate::Gateway`] and returns a [`FrontendServer`].
//! - [`FrontendServer::shutdown`]: releases all sessions (pinyin compositions are reset on the backend), stops the service, and deletes the socket file.
//!
//! For design notes and the mapping to `protocol/client/client.proto`, see the file headers of each submodule.
//! Logs and error messages contain only status, error codes and session identifiers, never pinyin content.

mod error;
mod pinyin;
mod service;
mod session;
mod transport;

pub use error::FrontendError;
pub use transport::{FrontendListener, FrontendServer};
