//! Gateway 地址的来源。两级,先到先用:
//! 1. 环境变量 `PINSHUO_MINI_GATEWAY`(见 `pinshuo_frontend_core::GATEWAY_ADDR_ENV`)。
//! 2. 配置文件 `%APPDATA%\pinshuo-mini\frontend.toml`(非 Windows:`$XDG_CONFIG_HOME/pinshuo-mini/frontend.toml`,
//!    没有就 `$HOME/.config/pinshuo-mini/frontend.toml`),只认一个键 `gateway`,未知的键报错。
//!
//! 写法与 Gateway 的 `gateway.listen` 一致:Windows 上用 `tcp:127.0.0.1:端口`。
//! 没有默认值:Windows 上没有像 `$XDG_RUNTIME_DIR` 那样天然的位置,Gateway 的端口由部署决定。
//! 都没有或写错时明确报错,不用别的地址凑合(与 IBus 前端的"写了但无效的值一律报错"一致)。

use pinshuo_frontend_core::{GatewayAddress, GATEWAY_ADDR_ENV};
use serde::Deserialize;

/// 配置文件相对于配置目录的路径。
pub const CONFIG_FILE: &str = "pinshuo-mini/frontend.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrontendFile {
    gateway: Option<String>,
}

/// 配置目录:Windows 是 `%APPDATA%`,其他平台是 `$XDG_CONFIG_HOME` 或 `$HOME/.config`。`get` 注入环境变量读取,方便测试。
pub fn config_directory(get: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let non_empty = |name: &str| get(name).filter(|v| !v.is_empty());
    if cfg!(windows) {
        return non_empty("APPDATA");
    }
    non_empty("XDG_CONFIG_HOME").or_else(|| non_empty("HOME").map(|h| format!("{h}/.config")))
}

/// 按两级来源解析。`config_text` 是配置文件内容(没有文件时为 `None`)。
pub fn resolve(env: Option<&str>, config_text: Option<&str>) -> Result<GatewayAddress, String> {
    if let Some(value) = env.filter(|v| !v.is_empty()) {
        return GatewayAddress::parse(value).map_err(|e| format!("{GATEWAY_ADDR_ENV}: {e}"));
    }
    if let Some(text) = config_text {
        let file: FrontendFile = toml::from_str(text).map_err(|e| format!("{CONFIG_FILE} 无效: {e}"))?;
        if let Some(value) = file.gateway {
            return GatewayAddress::parse(&value).map_err(|e| format!("{CONFIG_FILE} 的 gateway: {e}"));
        }
    }
    Err(format!("没有 Gateway 地址:设置环境变量 {GATEWAY_ADDR_ENV},或在配置文件 {CONFIG_FILE} 里写 gateway = \"tcp:127.0.0.1:端口\""))
}

/// 读环境变量和配置文件,解析最终地址。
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
    fn without_any_source_it_says_what_to_set() {
        let message = resolve(None, None).unwrap_err();
        assert!(message.contains("PINSHUO_MINI_GATEWAY") && message.contains("frontend.toml"), "{message}");
        // 文件在但没有 gateway 键,同样是没有地址
        assert!(resolve(None, Some("")).is_err());
    }

    #[test]
    fn invalid_values_are_errors_and_never_fall_back() {
        let bad_env = resolve(Some("localhost:50051"), Some("gateway = \"tcp:127.0.0.1:50052\"")).unwrap_err();
        assert!(bad_env.contains("PINSHUO_MINI_GATEWAY"), "{bad_env}");
        let bad_file = resolve(None, Some("gateway = \"0.0.0.0:50051\"")).unwrap_err();
        assert!(bad_file.contains("frontend.toml"), "{bad_file}");
        assert!(resolve(Some("tcp:0.0.0.0:50051"), None).is_err(), "只接受回环地址");
        assert!(resolve(Some("tcp:127.0.0.1:0"), None).is_err(), "端口不为 0");
    }

    #[test]
    fn unknown_keys_in_the_file_are_refused() {
        assert!(resolve(None, Some("gatway = \"tcp:127.0.0.1:50052\"")).unwrap_err().contains("无效"));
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
        // 环境变量优先
        let env: HashMap<String, String> = [(key.to_string(), dir_s), (GATEWAY_ADDR_ENV.to_string(), "tcp:127.0.0.1:7002".to_string())].into();
        let get = move |k: &str| env.get(k).cloned();
        assert_eq!(resolve_from_environment(&get).unwrap(), tcp(7002));
        // 没有任何来源
        assert!(resolve_from_environment(&|_| None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
