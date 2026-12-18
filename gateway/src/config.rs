//! Gateway configuration: TOML parsing, field validation and defaults.
//!
//! Rules:
//! - A missing required field (`gateway.listen`, and each backend's `id` and `address`) is an error.
//! - Tuning fields (timeouts, intervals, retries) use the defaults defined here when omitted, and are all listed in `deploy/gateway.example.toml`.
//! - Invalid values (address format, range, duplicate id, no backends) always produce a clear error; they are never silently replaced by a default or another transport.
//! - Unknown fields are an error, so a misspelled field name is not silently ignored.

use std::collections::HashSet;
use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

/// Default per-request timeout (milliseconds).
pub const DEFAULT_REQUEST_TIMEOUT_MS: u64 = 500;
/// Default connection establishment timeout (milliseconds).
pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 1000;
/// Default health check interval (milliseconds).
pub const DEFAULT_HEALTH_INTERVAL_MS: u64 = 1000;
/// Default wait before the first reconnect attempt (milliseconds); it doubles after each attempt.
pub const DEFAULT_RETRY_INITIAL_MS: u64 = 200;
/// Default upper limit for the reconnect wait (milliseconds).
pub const DEFAULT_RETRY_MAX_MS: u64 = 5000;
/// Upper limit for any duration setting (milliseconds): one hour.
pub const MAX_DURATION_MS: u64 = 3_600_000;

/// Maximum length of a backend identifier.
const MAX_ID_LEN: usize = 32;

/// The complete Gateway configuration. Corresponds to the `[gateway]` TOML table and several `[[backend]]` tables.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GatewayConfig {
    pub gateway: GatewaySection,
    #[serde(default)]
    pub backend: Vec<BackendConfig>,
}

/// The `[gateway]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawGatewaySection")]
pub struct GatewaySection {
    /// Frontend listen address: the Gateway serves ClientService here.
    pub listen: ListenAddress,
    /// Allows a `tcp:` listen address that is not a loopback address (for example `tcp:0.0.0.0:7001` inside a container). Default false: the frontend protocol has no authentication,
    /// so only loopback or a Unix socket may be listened on. Enabling it requires that the container's port is mapped only to the host's `127.0.0.1` (`deploy/compose.tcp.yaml`).
    pub allow_non_loopback: bool,
}

/// Raw form of the `[gateway]` table: the address must be validated together with `allow_non_loopback`, so the string is read first.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGatewaySection {
    listen: String,
    #[serde(default)]
    allow_non_loopback: bool,
}

impl TryFrom<RawGatewaySection> for GatewaySection {
    type Error = String;

    fn try_from(raw: RawGatewaySection) -> Result<Self, Self::Error> {
        let listen = ListenAddress::parse(&raw.listen, raw.allow_non_loopback)?;
        Ok(GatewaySection {
            listen,
            allow_non_loopback: raw.allow_non_loopback,
        })
    }
}

/// One `[[backend]]` registration entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackendConfig {
    /// Backend identifier; unique within the configuration.
    pub id: String,
    /// Backend address: `unix:/absolute/path` or `tcp:host:port`.
    #[serde(deserialize_with = "de_backend_address")]
    pub address: BackendAddress,
    #[serde(default = "default_request_timeout_ms")]
    pub request_timeout_ms: u64,
    #[serde(default = "default_connect_timeout_ms")]
    pub connect_timeout_ms: u64,
    #[serde(default = "default_health_interval_ms")]
    pub health_interval_ms: u64,
    #[serde(default = "default_retry_initial_ms")]
    pub retry_initial_ms: u64,
    #[serde(default = "default_retry_max_ms")]
    pub retry_max_ms: u64,
}

/// Deserializes an address field: reads the string first, then validates it with the same parsing rules. The error message is passed into the configuration error unchanged.
fn de_backend_address<'de, D>(deserializer: D) -> Result<BackendAddress, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let text = String::deserialize(deserializer)?;
    BackendAddress::try_from(text).map_err(serde::de::Error::custom)
}

fn default_request_timeout_ms() -> u64 {
    DEFAULT_REQUEST_TIMEOUT_MS
}

fn default_connect_timeout_ms() -> u64 {
    DEFAULT_CONNECT_TIMEOUT_MS
}

fn default_health_interval_ms() -> u64 {
    DEFAULT_HEALTH_INTERVAL_MS
}

fn default_retry_initial_ms() -> u64 {
    DEFAULT_RETRY_INITIAL_MS
}

fn default_retry_max_ms() -> u64 {
    DEFAULT_RETRY_MAX_MS
}

impl BackendConfig {
    pub fn request_timeout(&self) -> Duration {
        Duration::from_millis(self.request_timeout_ms)
    }

    pub fn connect_timeout(&self) -> Duration {
        Duration::from_millis(self.connect_timeout_ms)
    }

    pub fn health_interval(&self) -> Duration {
        Duration::from_millis(self.health_interval_ms)
    }

    pub fn retry_initial(&self) -> Duration {
        Duration::from_millis(self.retry_initial_ms)
    }

    pub fn retry_max(&self) -> Duration {
        Duration::from_millis(self.retry_max_ms)
    }
}

/// Frontend listen address. By default only `unix:/absolute/path` and `tcp:127.0.0.1:port` (loopback, port not 0) are accepted;
/// when `allow_non_loopback = true`, the tcp IP is unrestricted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenAddress {
    Unix(PathBuf),
    Tcp(SocketAddr),
}

/// Backend address: `unix:/absolute/path`, or `tcp:host:port`. The host may be a container service name; it is not limited to loopback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendAddress {
    Unix(PathBuf),
    Tcp { host: String, port: u16 },
}

impl ListenAddress {
    /// Parses the frontend listen address. When `allow_non_loopback` is false only loopback tcp is accepted (the default); when true any IP is allowed,
    /// including `0.0.0.0`, but the port still cannot be 0.
    pub fn parse(text: &str, allow_non_loopback: bool) -> Result<Self, String> {
        if let Some(path) = text.strip_prefix("unix:") {
            return Ok(ListenAddress::Unix(absolute_unix_path(path, text)?));
        }
        if let Some(sock) = text.strip_prefix("tcp:") {
            let addr: SocketAddr = sock.parse().map_err(|_| {
                format!("invalid listen address; tcp must be written as tcp:127.0.0.1:port, got: {text}")
            })?;
            if !addr.ip().is_loopback() && !allow_non_loopback {
                return Err(format!(
                    "only loopback listen addresses are allowed, got {}: {text}. To listen on 0.0.0.0 inside a container, set allow_non_loopback = true in [gateway],\
                     and map the port only to the host's 127.0.0.1 (see deploy/compose.tcp.yaml)",
                    addr.ip()
                ));
            }
            if addr.port() == 0 {
                return Err(format!("listen port must not be 0: {text}"));
            }
            return Ok(ListenAddress::Tcp(addr));
        }
        Err(format!(
            "invalid listen address; only unix:/absolute/path or tcp:127.0.0.1:port is accepted, got: {text}"
        ))
    }
}

impl TryFrom<String> for ListenAddress {
    type Error = String;

    /// Default rule: only loopback addresses are accepted.
    fn try_from(text: String) -> Result<Self, Self::Error> {
        ListenAddress::parse(&text, false)
    }
}

impl TryFrom<String> for BackendAddress {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if let Some(path) = text.strip_prefix("unix:") {
            return Ok(BackendAddress::Unix(absolute_unix_path(path, &text)?));
        }
        if let Some(sock) = text.strip_prefix("tcp:") {
            let invalid = || {
                format!("invalid backend address; tcp must be written as tcp:host:port (IPv6 as tcp:[address]:port), got: {text}")
            };
            let (host, port) = sock.rsplit_once(':').ok_or_else(invalid)?;
            let host = match host.strip_prefix('[') {
                Some(inner) => inner.strip_suffix(']').ok_or_else(invalid)?,
                None => host,
            };
            if host.is_empty() {
                return Err(invalid());
            }
            let port: u16 = port.parse().map_err(|_| invalid())?;
            if port == 0 {
                return Err(format!("backend port must not be 0: {text}"));
            }
            return Ok(BackendAddress::Tcp {
                host: host.to_string(),
                port,
            });
        }
        Err(format!(
            "invalid backend address; only unix:/absolute/path or tcp:host:port is accepted, got: {text}"
        ))
    }
}

fn absolute_unix_path(path: &str, text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(format!("a unix address must be an absolute path (unix:/path): {text}"))
    }
}

impl fmt::Display for BackendAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackendAddress::Unix(path) => write!(f, "unix:{}", path.display()),
            BackendAddress::Tcp { host, port } if host.contains(':') => {
                write!(f, "tcp:[{host}]:{port}")
            }
            BackendAddress::Tcp { host, port } => write!(f, "tcp:{host}:{port}"),
        }
    }
}

/// Configuration error. The message only states the cause and the configuration item; it contains no recognized text or pinyin content.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("failed to read configuration file {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse configuration file: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("invalid configuration item {field}: {message}")]
    Invalid { field: String, message: String },
    #[error("duplicate backend id: {0}")]
    DuplicateBackend(String),
    #[error("at least one backend must be registered (a [[backend]] table is required)")]
    NoBackends,
}

impl GatewayConfig {
    /// Reads and validates the configuration file.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_toml_str(&text)
    }

    /// Parses and validates TOML text.
    pub fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        let config: GatewayConfig = toml::from_str(text)?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        if self.backend.is_empty() {
            return Err(ConfigError::NoBackends);
        }
        let mut seen = HashSet::new();
        for (index, backend) in self.backend.iter().enumerate() {
            let label = format!("backend[{index}]");
            if !valid_id(&backend.id) {
                return Err(invalid(
                    format!("{label}.id"),
                    format!(
                        "backend id must be 1 to {MAX_ID_LEN} letters, digits, hyphens or underscores, got {:?}",
                        backend.id
                    ),
                ));
            }
            if !seen.insert(backend.id.as_str()) {
                return Err(ConfigError::DuplicateBackend(backend.id.clone()));
            }
            check_duration(&label, "request_timeout_ms", backend.request_timeout_ms)?;
            check_duration(&label, "connect_timeout_ms", backend.connect_timeout_ms)?;
            check_duration(&label, "health_interval_ms", backend.health_interval_ms)?;
            check_duration(&label, "retry_initial_ms", backend.retry_initial_ms)?;
            check_duration(&label, "retry_max_ms", backend.retry_max_ms)?;
            if backend.retry_initial_ms > backend.retry_max_ms {
                return Err(invalid(
                    format!("{label}.retry_initial_ms"),
                    format!(
                        "must not be greater than retry_max_ms({} > {})",
                        backend.retry_initial_ms, backend.retry_max_ms
                    ),
                ));
            }
        }
        Ok(())
    }
}

fn invalid(field: String, message: String) -> ConfigError {
    ConfigError::Invalid { field, message }
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn check_duration(label: &str, name: &str, value: u64) -> Result<(), ConfigError> {
    if value == 0 || value > MAX_DURATION_MS {
        return Err(invalid(
            format!("{label}.{name}"),
            format!("must be between 1 and {MAX_DURATION_MS} milliseconds, got {value}"),
        ));
    }
    Ok(())
}
