//! Gateway address sources, in order of precedence (the first one found wins):
//! 1. environment variable `PINSHUO_MINI_GATEWAY` (see `pinshuo_frontend_core::GATEWAY_ADDR_ENV`).
//! 2. config file `%APPDATA%\pinshuo-mini\frontend.toml` (on non-Windows: `$XDG_CONFIG_HOME/pinshuo-mini/frontend.toml`,
//!    otherwise `$HOME/.config/pinshuo-mini/frontend.toml`), which accepts only one key, `gateway`; unknown keys are an error.
//!
//! The format matches the Gateway's `gateway.listen`; on Windows use `tcp:127.0.0.1:<port>`.
//! If neither source is set, the default `tcp:127.0.0.1:7001` is used, the loopback port that `deploy/compose.tcp.yaml` maps to the host.
//! An invalid value that is set is always an error; it never falls back to the default (same as the IBus frontend).

use pinshuo_frontend_core::{GatewayAddress, GATEWAY_ADDR_ENV};
use serde::Deserialize;

/// Address used when there is neither an environment variable nor a config file: `deploy/compose.tcp.yaml` maps the Gateway to this loopback port on the host.
pub const DEFAULT_GATEWAY: &str = "tcp:127.0.0.1:7001";

/// Config file path, relative to the config directory.
pub const CONFIG_FILE: &str = "pinshuo-mini/frontend.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrontendFile {
    gateway: Option<String>,
}

/// Config directory: `%APPDATA%` on Windows, `$XDG_CONFIG_HOME` or `$HOME/.config` elsewhere. `get` injects the environment-variable lookup, for tests.
pub fn config_directory(get: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let non_empty = |name: &str| get(name).filter(|v| !v.is_empty());
    if cfg!(windows) {
        return non_empty("APPDATA");
    }
    non_empty("XDG_CONFIG_HOME").or_else(|| non_empty("HOME").map(|h| format!("{h}/.config")))
}

/// Resolves from the two sources. `config_text` is the config file content (`None` if there is no file).
pub fn resolve(env: Option<&str>, config_text: Option<&str>) -> Result<GatewayAddress, String> {
    if let Some(value) = env.filter(|v| !v.is_empty()) {
        return GatewayAddress::parse(value).map_err(|e| format!("{GATEWAY_ADDR_ENV}: {e}"));
    }
    if let Some(text) = config_text {
        let file: FrontendFile = toml::from_str(text).map_err(|e| format!("{CONFIG_FILE} invalid: {e}"))?;
        if let Some(value) = file.gateway {
            return GatewayAddress::parse(&value).map_err(|e| format!("{CONFIG_FILE} gateway: {e}"));
        }
    }
    GatewayAddress::parse(DEFAULT_GATEWAY).map_err(|e| format!("default address {DEFAULT_GATEWAY} invalid: {e}"))
}

/// Reads the environment variable and the config file, and resolves the final address.
pub fn resolve_from_environment(get: &dyn Fn(&str) -> Option<String>) -> Result<GatewayAddress, String> {
    let text = config_directory(get).and_then(|dir| {
        let sep = if cfg!(windows) { '\\' } else { '/' };
        let path = format!("{dir}{sep}{}", CONFIG_FILE.replace('/', &sep.to_string()));
        std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
    });
    resolve(get(GATEWAY_ADDR_ENV).as_deref(), text.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn tcp(port: u16) -> GatewayAddress {
        GatewayAddress::Tcp(format!("127.0.0.1:{port}").parse().unwrap())
    }

    #[test]
    fn the_environment_wins_over_the_file() {
        assert_eq!(resolve(Some("tcp:127.0.0.1:50051"), Some("gateway = \"tcp:127.0.0.1:50052\"")).unwrap(), tcp(50051));
    }

    #[test]
    fn an_empty_environment_value_counts_as_unset() {
        assert_eq!(resolve(Some(""), Some("gateway = \"tcp:127.0.0.1:50052\"")).unwrap(), tcp(50052));
    }

    #[test]
    fn without_any_source_it_uses_the_deployment_default() {
        assert_eq!(resolve(None, None).unwrap(), tcp(7001));
        // the file exists but has no gateway key; the default is used too
        assert_eq!(resolve(None, Some("")).unwrap(), tcp(7001));
        // the default is the port that compose.tcp.yaml maps
        assert_eq!(DEFAULT_GATEWAY, "tcp:127.0.0.1:7001");
    }

    #[test]
    fn invalid_values_are_errors_and_never_fall_back() {
        let bad_env = resolve(Some("localhost:50051"), Some("gateway = \"tcp:127.0.0.1:50052\"")).unwrap_err();
        assert!(bad_env.contains("PINSHUO_MINI_GATEWAY"), "{bad_env}");
        let bad_file = resolve(None, Some("gateway = \"0.0.0.0:50051\"")).unwrap_err();
        assert!(bad_file.contains("frontend.toml"), "{bad_file}");
        assert!(resolve(Some("tcp:0.0.0.0:50051"), None).is_err(), "only loopback addresses are accepted");
        assert!(resolve(Some("tcp:127.0.0.1:0"), None).is_err(), "port must not be 0");
    }

    #[test]
    fn unknown_keys_in_the_file_are_refused() {
        assert!(resolve(None, Some("gatway = \"tcp:127.0.0.1:50052\"")).unwrap_err().contains("invalid"));
    }

    #[test]
    fn the_file_is_read_from_the_config_directory() {
        let dir = std::env::temp_dir().join(format!("pinshuo-mini-proxy-addr-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("pinshuo-mini")).unwrap();
        std::fs::write(dir.join("pinshuo-mini").join("frontend.toml"), "gateway = \"tcp:127.0.0.1:7001\"\n").unwrap();
        let key = if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" };
        let dir_s = dir.to_string_lossy().to_string();
        let env: HashMap<String, String> = [(key.to_string(), dir_s.clone())].into();
        let get = move |k: &str| env.get(k).cloned();
        assert_eq!(resolve_from_environment(&get).unwrap(), tcp(7001));
        // environment variable takes precedence
        let env: HashMap<String, String> = [(key.to_string(), dir_s), (GATEWAY_ADDR_ENV.to_string(), "tcp:127.0.0.1:7002".to_string())].into();
        let get = move |k: &str| env.get(k).cloned();
        assert_eq!(resolve_from_environment(&get).unwrap(), tcp(7002));
        // no source at all: default address
        assert_eq!(resolve_from_environment(&|_| None).unwrap(), tcp(7001));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
