//! Frontend service errors: two kinds.
//!
//! - [`FrontendError`]: transport-level errors at startup and at runtime (bind failure, service ended abnormally). They correspond to exit code 1 of the Gateway process.
//! - [`Failure`]: business errors, i.e. `ClientError` in `client.proto`. They go into the error branch of the response and never become gRPC status.
//!   `invalidates` means that after this failure the session's pinyin composition can no longer be trusted and must be discarded.

use std::io;
use std::path::PathBuf;

use pinshuo_proto::client as pb;
use pinshuo_proto::client::ClientErrorCode;

/// Errors from the frontend listener and service. Messages only state the address and the cause.
#[derive(Debug, thiserror::Error)]
pub enum FrontendError {
    /// The listen address is already in use (the port is used by another process).
    #[error("listen address {address} is already in use")]
    AddressInUse { address: String },

    /// The Unix socket path already exists. The Gateway does not overwrite or delete existing files; the user must handle it.
    #[error("unix socket path already exists and will not be overwritten: {}", path.display())]
    SocketPathExists { path: PathBuf },

    /// The parent directory of the Unix socket path does not exist.
    #[error("parent directory of the unix socket path does not exist: {}", path.display())]
    SocketParentMissing { path: PathBuf },

    /// Other bind failure.
    #[error("failed to listen on {address}: {source}")]
    Bind {
        address: String,
        #[source]
        source: io::Error,
    },

    /// Transport error while the service runs.
    #[error("frontend service failed: {0}")]
    Serve(#[from] tonic::transport::Error),

    /// The service task ended abnormally (for example, a panic).
    #[error("frontend service task ended abnormally: {0}")]
    Join(#[from] tokio::task::JoinError),
}

/// Business failure: corresponds to `ClientError`. `message` is a short explanation for humans and contains no recognized text or pinyin content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    pub code: ClientErrorCode,
    pub message: String,
    /// True: the session's pinyin composition cannot be trusted (the backend may still hold it); it must be discarded and the backend reset before the next use.
    pub invalidates: bool,
}

impl Failure {
    pub fn new(code: ClientErrorCode, message: impl Into<String>, invalidates: bool) -> Self {
        Self {
            code,
            message: message.into(),
            invalidates,
        }
    }

    /// Capability unavailable: the backend is unavailable, the call timed out, or it disconnected. The frontend should hand the key back to the application.
    /// `detail` is the explanation given by the Gateway (containing no input content), appended after the message.
    pub fn unavailable(detail: &str) -> Self {
        Self::new(
            ClientErrorCode::CapabilityUnavailable,
            format!("pinyin capability unavailable; the key was handed back to the application: {detail}"),
            true,
        )
    }

    /// Composition discarded: when the backend disconnects, reconnects or becomes unavailable, the session's unfinished pinyin composition is ended.
    /// The frontend should clear the preedit and hand the key back to the application; the first successful key or selection result afterwards carries `composition_lost`.
    pub fn composition_lost() -> Self {
        Self::new(
            ClientErrorCode::CapabilityUnavailable,
            "backend connection changed; the pinyin composition was discarded and the key was handed back to the application",
            false,
        )
    }

    pub fn unknown_session() -> Self {
        Self::new(ClientErrorCode::UnknownSession, "session does not exist or has been closed", false)
    }

    pub fn invalid_request(message: &str) -> Self {
        Self::new(ClientErrorCode::InvalidRequest, message, false)
    }

    pub fn stale_candidates() -> Self {
        Self::new(
            ClientErrorCode::StaleCandidates,
            "candidates have expired or there are no candidates",
            false,
        )
    }

    pub fn invalid_candidate() -> Self {
        Self::new(
            ClientErrorCode::InvalidCandidate,
            "candidate index is outside the current page",
            false,
        )
    }

    pub fn internal(message: &str) -> Self {
        Self::new(ClientErrorCode::Internal, message, true)
    }

    /// Converts to a protocol message.
    pub fn to_proto(&self) -> pb::ClientError {
        pb::ClientError {
            code: self.code as i32,
            message: self.message.clone(),
        }
    }
}
