//! Sources and defaults for the Gateway address. Three levels, first match wins (same as the IBus frontend):
//! 1. Environment variable `PINSHUO_MINI_GATEWAY` (see `pinshuo_frontend_core::GATEWAY_ADDR_ENV`).
//! 2. Config file `$XDG_CONFIG_HOME/pinshuo-mini/frontend.toml` (`~/.config/...` when XDG_CONFIG_HOME is unset), which accepts one key:
//!    `gateway = "unix:/absolute/path"` or `gateway = "tcp:127.0.0.1:port"`. Unknown keys are an error.
//! 3. Default: `unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`. Without XDG_RUNTIME_DIR it is an error; it does not fall back to /tmp.
//!
//! A value that is set but invalid is always an error; it is never silently replaced by the default.

use std::io::ErrorKind;

use pinshuo_frontend_core::{GatewayAddress, GATEWAY_ADDR_ENV};
use serde::Deserialize;

/// The config file path is relative to the XDG config directory.
pub const CONFIG_RELATIVE_PATH: &str = "pinshuo-mini/frontend.toml";
/// The default socket is relative to the XDG runtime directory.
pub const DEFAULT_SOCKET_RELATIVE_PATH: &str = "pinshuo-mini/gateway.sock";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrontendFile {
    gateway: Option<String>,
}

/// Resolves the address from the three sources. The arguments are raw values (environment variable, config file contents, XDG_RUNTIME_DIR), which makes testing easy.
pub fn resolve(
    env: Option<&str>,
    config_text: Option<&str>,
    runtime_dir: Option<&str>,
) -> Result<GatewayAddress, String> {
    if let Some(value) = env.filter(|v| !v.is_empty()) {
        return GatewayAddress::parse(value).map_err(|e| format!("{GATEWAY_ADDR_ENV}: {e}"));
    }
    if let Some(text) = config_text {
        let file: FrontendFile =
            toml::from_str(text).map_err(|e| format!("{CONFIG_RELATIVE_PATH} invalid: {e}"))?;
        if let Some(value) = file.gateway {
            return GatewayAddress::parse(&value)
                .map_err(|e| format!("gateway in {CONFIG_RELATIVE_PATH}: {e}"));
        }
    }
    match runtime_dir.filter(|d| !d.is_empty()) {
        Some(dir) => GatewayAddress::parse(&format!(
            "unix:{}/{}",
            dir.trim_end_matches('/'),
            DEFAULT_SOCKET_RELATIVE_PATH
        )),
        None => Err(format!(
            "No Gateway address: set the environment variable {GATEWAY_ADDR_ENV}, or the config file {CONFIG_RELATIVE_PATH}, or set XDG_RUNTIME_DIR to use the default socket"
        )),
    }
}

/// Reads the three sources from the process environment and the file system. A missing config file is not an error; one that exists but cannot be read is.
pub fn load() -> Result<GatewayAddress, String> {
    let env = std::env::var(GATEWAY_ADDR_ENV).ok();
    let config_home = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/.config")));
    let config_text = match config_home.map(|dir| format!("{dir}/{CONFIG_RELATIVE_PATH}")) {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(format!("failed to read {path}: {}", e.kind())),
        },
        None => None,
    };
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").ok();
    resolve(env.as_deref(), config_text.as_deref(), runtime_dir.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn unix(path: &str) -> GatewayAddress {
        GatewayAddress::Unix(PathBuf::from(path))
    }

    #[test]
    fn the_environment_wins_over_the_file_and_the_default() {
        let got = resolve(
            Some("tcp:127.0.0.1:50051"),
            Some("gateway = \"unix:/run/a.sock\""),
            Some("/run/user/1000"),
        )
        .unwrap();
        assert_eq!(got, GatewayAddress::Tcp("127.0.0.1:50051".parse().unwrap()));
    }

    #[test]
    fn an_empty_environment_value_counts_as_unset() {
        let got = resolve(Some(""), None, Some("/run/user/1000")).unwrap();
        assert_eq!(got, unix("/run/user/1000/pinshuo-mini/gateway.sock"));
    }

    #[test]
    fn the_file_is_used_when_the_environment_is_unset() {
        let got = resolve(None, Some("gateway = \"unix:/srv/gw.sock\"\n"), Some("/run/user/1000")).unwrap();
        assert_eq!(got, unix("/srv/gw.sock"));
    }

    #[test]
    fn the_default_is_the_unix_socket_under_the_runtime_dir() {
        assert_eq!(
            resolve(None, None, Some("/run/user/1000")).unwrap(),
            unix("/run/user/1000/pinshuo-mini/gateway.sock")
        );
        assert_eq!(
            resolve(None, None, Some("/run/user/1000/")).unwrap(),
            unix("/run/user/1000/pinshuo-mini/gateway.sock"),
            "a trailing slash is not repeated"
        );
    }

    #[test]
    fn without_any_source_it_says_what_to_set() {
        let message = resolve(None, None, None).unwrap_err();
        assert!(message.contains("PINSHUO_MINI_GATEWAY"), "{message}");
        assert!(message.contains("XDG_RUNTIME_DIR"), "{message}");
    }

    #[test]
    fn an_invalid_value_is_an_error_and_never_falls_back() {
        let bad_env = resolve(Some("localhost:50051"), None, Some("/run/user/1000")).unwrap_err();
        assert!(bad_env.contains("PINSHUO_MINI_GATEWAY"), "{bad_env}");
        let bad_file = resolve(None, Some("gateway = \"0.0.0.0:50051\""), Some("/run/user/1000")).unwrap_err();
        assert!(bad_file.contains("frontend.toml"), "{bad_file}");
    }

    #[test]
    fn unknown_keys_in_the_file_are_refused() {
        let message = resolve(None, Some("gatway = \"unix:/srv/gw.sock\""), Some("/run/user/1000")).unwrap_err();
        assert!(message.contains("invalid"), "{message}");
    }
}
