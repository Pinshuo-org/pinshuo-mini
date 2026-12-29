//! The Gateway address, resolved like the Windows frontend's: the environment variable, then `frontend.toml`, then the default.
//!
//! The IMK server is started by the system, not from a shell, so it sees no `PINSHUO_MINI_GATEWAY` unless it was set with `launchctl setenv`;
//! to use another address, write `gateway = "tcp:127.0.0.1:port"` to `~/.config/pinshuo-mini/frontend.toml`.

use pinshuo_frontend_core::{GatewayAddress, GATEWAY_ADDR_ENV};
use serde::Deserialize;

/// The loopback port `deploy/macos/pinshuo-mini.sh` publishes, the same as `deploy/compose.tcp.yaml`.
pub const DEFAULT_GATEWAY: &str = "tcp:127.0.0.1:7001";

/// Config file path, relative to the config directory.
pub const CONFIG_FILE: &str = "pinshuo-mini/frontend.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrontendFile {
    gateway: Option<String>,
}

/// Resolves from the two sources; `config_text` is the content of `frontend.toml`. An invalid value is an error and never falls back silently.
pub fn resolve(env: Option<&str>, config_text: Option<&str>) -> Result<GatewayAddress, String> {
    if let Some(value) = env.filter(|v| !v.is_empty()) {
        return GatewayAddress::parse(value).map_err(|e| format!("{GATEWAY_ADDR_ENV}: {e}"));
    }
    if let Some(text) = config_text {
        let file: FrontendFile =
            toml::from_str(text).map_err(|e| format!("{CONFIG_FILE} invalid: {e}"))?;
        if let Some(value) = file.gateway {
            return GatewayAddress::parse(&value).map_err(|e| format!("{CONFIG_FILE} gateway: {e}"));
        }
    }
    GatewayAddress::parse(DEFAULT_GATEWAY)
}

/// Resolves from the process environment and `$XDG_CONFIG_HOME` (or `~/.config`).
pub fn resolve_from_environment() -> Result<GatewayAddress, String> {
    let non_empty = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let directory = non_empty("XDG_CONFIG_HOME")
        .or_else(|| non_empty("HOME").map(|home| format!("{home}/.config")));
    let text = directory.and_then(|dir| std::fs::read_to_string(format!("{dir}/{CONFIG_FILE}")).ok());
    resolve(non_empty(GATEWAY_ADDR_ENV).as_deref(), text.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_then_file_then_default() {
        let file = "gateway = \"tcp:127.0.0.1:7002\"\n";
        let tcp = |text| GatewayAddress::parse(text).unwrap();
        assert_eq!(resolve(Some("tcp:127.0.0.1:7003"), Some(file)), Ok(tcp("tcp:127.0.0.1:7003")));
        assert_eq!(resolve(Some(""), Some(file)), Ok(tcp("tcp:127.0.0.1:7002")));
        assert_eq!(resolve(None, None), Ok(tcp(DEFAULT_GATEWAY)));
    }

    #[test]
    fn invalid_values_are_errors() {
        assert!(resolve(Some("localhost:7001"), None).is_err());
        assert!(resolve(None, Some("gatway = \"tcp:127.0.0.1:7001\"")).is_err());
    }
}
