//! Gateway 地址的来源和默认值。三级,先到先用(与 IBus 前端一致):
//! 1. 环境变量 `PINSHUO_MINI_GATEWAY`(见 `pinshuo_frontend_core::GATEWAY_ADDR_ENV`)。
//! 2. 配置文件 `$XDG_CONFIG_HOME/pinshuo-mini/frontend.toml`(没有 XDG_CONFIG_HOME 时是 `~/.config/...`),只认一个键:
//!    `gateway = "unix:/绝对路径"` 或 `gateway = "tcp:127.0.0.1:端口"`。未知的键报错。
//! 3. 默认值:`unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`。没有 XDG_RUNTIME_DIR 时报错,不退回 /tmp。
//!
//! 写了但无效的值一律报错,不静默改用默认值。

use std::io::ErrorKind;

use pinshuo_frontend_core::{GatewayAddress, GATEWAY_ADDR_ENV};
use serde::Deserialize;

/// 配置文件的路径相对于 XDG 配置目录。
pub const CONFIG_RELATIVE_PATH: &str = "pinshuo-mini/frontend.toml";
/// 默认 socket 相对于 XDG 运行时目录。
pub const DEFAULT_SOCKET_RELATIVE_PATH: &str = "pinshuo-mini/gateway.sock";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrontendFile {
    gateway: Option<String>,
}

/// 按三级来源解析地址。参数都是原始值(环境变量、配置文件内容、XDG_RUNTIME_DIR),便于测试。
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
            toml::from_str(text).map_err(|e| format!("{CONFIG_RELATIVE_PATH} 无效: {e}"))?;
        if let Some(value) = file.gateway {
            return GatewayAddress::parse(&value)
                .map_err(|e| format!("{CONFIG_RELATIVE_PATH} 的 gateway: {e}"));
        }
    }
    match runtime_dir.filter(|d| !d.is_empty()) {
        Some(dir) => GatewayAddress::parse(&format!(
            "unix:{}/{}",
            dir.trim_end_matches('/'),
            DEFAULT_SOCKET_RELATIVE_PATH
        )),
        None => Err(format!(
            "没有 Gateway 地址:设置环境变量 {GATEWAY_ADDR_ENV},或配置文件 {CONFIG_RELATIVE_PATH},或设置 XDG_RUNTIME_DIR 使用默认 socket"
        )),
    }
}

/// 从进程环境和文件系统读三级来源。配置文件不存在不算错;存在但读不出来算错。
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
            Err(e) => return Err(format!("读取 {path} 失败: {}", e.kind())),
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
            "末尾的斜杠不重复"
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
        assert!(message.contains("无效"), "{message}");
    }
}
