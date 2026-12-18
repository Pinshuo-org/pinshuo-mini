//! The externally visible status model: capabilities, backends and snapshots.
//!
//! Capability status is reported per capability (mini has only one, pinyin). The values match the `ServiceState` in `protocol/client/client.proto`:
//! available, degraded and unavailable; both degraded and unavailable carry a reason.
//! [`CapabilityStatus::to_client_proto`] converts it to the frontend protocol message; the frontend service uses it to answer GetCapabilities.

use std::collections::BTreeMap;
use std::fmt;

use pinshuo_proto::client as pb;

/// Capability. Corresponds one-to-one with the capabilities of the engine and client protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    /// Pinyin input.
    Pinyin,
}

impl Capability {
    /// All capabilities, in a fixed order.
    pub const ALL: [Capability; 1] = [Capability::Pinyin];

    /// Converts a core capability from an engine declaration into a Gateway capability.
    pub(crate) fn from_declared(value: pinshuo_proto::Capability) -> Self {
        match value {
            pinshuo_proto::Capability::Pinyin => Capability::Pinyin,
        }
    }

    fn to_client(self) -> pb::Capability {
        match self {
            Capability::Pinyin => pb::Capability::Pinyin,
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Capability::Pinyin => "pinyin",
        })
    }
}

/// Service state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    /// Available.
    Available,
    /// Degraded: still usable, but slower or partly limited; see the reason.
    Degraded,
    /// Unavailable: temporarily not accepting requests for this capability; see the reason.
    Unavailable,
}

impl ServiceState {
    /// The frontend may send requests for this capability (available or degraded).
    pub fn usable(self) -> bool {
        matches!(self, ServiceState::Available | ServiceState::Degraded)
    }

    fn to_client(self) -> pb::ServiceState {
        match self {
            ServiceState::Available => pb::ServiceState::Available,
            ServiceState::Degraded => pb::ServiceState::Degraded,
            ServiceState::Unavailable => pb::ServiceState::Unavailable,
        }
    }
}

impl fmt::Display for ServiceState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ServiceState::Available => "available",
            ServiceState::Degraded => "degraded",
            ServiceState::Unavailable => "unavailable",
        })
    }
}

/// Status reason.
///
/// The external protocol has only a limited set of reasons; the extra `Timeout`, `Conflict` and `ProtocolMismatch`
/// are mapped to `OTHER` when converted to protocol messages, and the specifics go in `detail`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusReason {
    /// No reason when available.
    None,
    /// Backend is starting, or the first connection has not completed yet.
    Starting,
    /// Backend is restarting.
    Restarting,
    /// Backend failed; it needs repair or a service restart.
    Failed,
    /// A dependency is missing; `detail` says what is missing.
    DependencyMissing,
    /// Responses are slow.
    SlowResponse,
    /// The Gateway cannot reach the backend, or the connection was interrupted.
    Unreachable,
    /// Request timed out: no reply within the configured timeout; treated as a failure.
    Timeout,
    /// No registered backend declares this capability.
    NotConfigured,
    /// Two or more backends declare the same capability.
    Conflict,
    /// The backend's engine protocol version is incompatible with the Gateway.
    ProtocolMismatch,
    /// Other reason; see `detail`.
    Other,
}

impl StatusReason {
    fn to_client(self) -> pb::StatusReason {
        match self {
            StatusReason::None => pb::StatusReason::None,
            StatusReason::Starting => pb::StatusReason::Starting,
            StatusReason::Restarting => pb::StatusReason::Restarting,
            StatusReason::Failed => pb::StatusReason::Failed,
            StatusReason::DependencyMissing => pb::StatusReason::DependencyMissing,
            StatusReason::SlowResponse => pb::StatusReason::SlowResponse,
            StatusReason::Unreachable => pb::StatusReason::Unreachable,
            StatusReason::NotConfigured => pb::StatusReason::NotConfigured,
            StatusReason::Timeout | StatusReason::Conflict | StatusReason::ProtocolMismatch => {
                pb::StatusReason::Other
            }
            StatusReason::Other => pb::StatusReason::Other,
        }
    }
}

/// The current status of one capability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityStatus {
    pub capability: Capability,
    pub state: ServiceState,
    pub reason: StatusReason,
    /// Short explanation for humans. Contains no recognized text or pinyin content.
    pub detail: String,
    /// Identifier of the backend routed to. `None` when there is no usable route (not registered, conflicting, or the backend is not connected).
    pub route: Option<String>,
}

impl CapabilityStatus {
    /// The frontend may send requests for this capability.
    pub fn usable(&self) -> bool {
        self.state.usable()
    }

    /// Converts to the client protocol's `CapabilityStatus` message.
    pub fn to_client_proto(&self) -> pb::CapabilityStatus {
        pb::CapabilityStatus {
            capability: self.capability.to_client() as i32,
            state: self.state.to_client() as i32,
            reason: self.reason.to_client() as i32,
            detail: self.detail.clone(),
            usable: self.usable(),
        }
    }
}

/// The current state of one backend in the registry.
///
/// Declarations (`capabilities` and so on) are the result of the last successful discovery and are kept after the backend disconnects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendStatus {
    pub id: String,
    pub address: String,
    /// Whether the transport is connected and capability discovery has completed.
    pub connected: bool,
    pub engine_id: Option<String>,
    pub protocol_version: Option<u32>,
    pub protocol_minor: Option<u32>,
    /// The version the backend reports for itself (free-form); only for display and troubleshooting.
    pub engine_version: Option<String>,
    /// Labels and annotations declared by the backend, kept as-is; empty if it has never connected. Keys the Gateway does not recognize are included.
    pub labels: BTreeMap<String, String>,
    pub annotations: BTreeMap<String, String>,
    /// Capabilities declared by the backend.
    pub capabilities: Vec<Capability>,
    pub state: ServiceState,
    pub reason: StatusReason,
    pub detail: String,
}

impl BackendStatus {
    /// Converts to the client protocol's `BackendStatus` message (for display only).
    pub fn to_client_proto(&self) -> pb::BackendStatus {
        pb::BackendStatus {
            backend_id: self.id.clone(),
            engine_id: self.engine_id.clone().unwrap_or_default(),
            capabilities: self
                .capabilities
                .iter()
                .map(|capability| capability.to_client() as i32)
                .collect(),
            connected: self.connected,
            state: self.state.to_client() as i32,
            reason: self.reason.to_client() as i32,
            detail: self.detail.clone(),
        }
    }
}

/// All status at one moment: one entry per capability and one per backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub capabilities: Vec<CapabilityStatus>,
    pub backends: Vec<BackendStatus>,
}

impl Snapshot {
    /// Converts to the client protocol's `GetCapabilitiesResponse`: all capabilities and all backends.
    pub fn to_overview(&self) -> pb::GetCapabilitiesResponse {
        pb::GetCapabilitiesResponse {
            protocol_version: pinshuo_proto::CLIENT_PROTOCOL_VERSION,
            capabilities: self.capabilities.iter().map(CapabilityStatus::to_client_proto).collect(),
            backends: self.backends.iter().map(BackendStatus::to_client_proto).collect(),
        }
    }

    /// The status of one capability. The snapshot always contains all capabilities, so this returns `None` only when the capability is absent.
    pub fn capability(&self, capability: Capability) -> Option<&CapabilityStatus> {
        self.capabilities
            .iter()
            .find(|status| status.capability == capability)
    }

    /// The status of one backend.
    pub fn backend(&self, id: &str) -> Option<&BackendStatus> {
        self.backends.iter().find(|backend| backend.id == id)
    }
}
