//! Pinshuo mini Gateway core (library).
//!
//! M3 covers backend registration, capability discovery, health checks, timeouts and degradation; M4 adds the frontend gRPC service on top (ClientService, pinyin sessions).
//! Mini only has pinyin and connects only one backend, with no multi-backend merging.
//!
//! Main entry points:
//! - [`GatewayConfig`]: reads and validates the TOML configuration.
//! - [`Gateway::start`]: registers backends, starts background tasks, and returns a handle.
//! - [`Gateway::snapshot`] and [`Gateway::subscribe`]: query capability status and routing, and subscribe to changes.
//! - [`Gateway::backend_for`]: obtains the client handle of the backend for a capability; [`BackendHandle::call`] makes calls with a timeout.
//! - [`FrontendListener`] and [`FrontendServer`]: serve the frontend gRPC service on the configured listen address.
//!
//! Logs and error messages contain only status, addresses, capability names and error codes, never pinyin content.

mod backend;
mod config;
mod error;
mod frontend;
mod gateway;
mod route;
mod status;

pub use config::{
    BackendAddress, BackendConfig, ConfigError, GatewayConfig, GatewaySection, ListenAddress,
    DEFAULT_CONNECT_TIMEOUT_MS, DEFAULT_HEALTH_INTERVAL_MS, DEFAULT_REQUEST_TIMEOUT_MS,
    DEFAULT_RETRY_INITIAL_MS, DEFAULT_RETRY_MAX_MS,
};
pub use error::{CallError, GatewayError};
pub use frontend::{FrontendError, FrontendListener, FrontendServer};
pub use gateway::{BackendHandle, Gateway};
pub use status::{
    BackendStatus, Capability, CapabilityStatus, ServiceState, Snapshot, StatusReason,
};
