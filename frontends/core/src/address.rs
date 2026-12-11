//! Gateway 地址的解析。写法与 Gateway 的 `gateway.listen` 一致(见 `gateway/src/config.rs`),前端和 Gateway 用同一套规则。
//!
//! 只接受两种写法:
//! - `unix:/绝对路径`:Unix socket(Linux 等)。
//! - `tcp:127.0.0.1:端口`:回环 TCP(Windows 只用这一种)。端口不为 0。
//!
//! 其他写法一律报错,不静默改用别的地址或传输。默认值不在这里定:由适配层决定,例如 IBus 用 `$XDG_RUNTIME_DIR` 下的 socket。

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

/// 前端读取 Gateway 地址的环境变量。适配层先读它;没设置时再读配置文件或自己的默认值。
pub const GATEWAY_ADDR_ENV: &str = "PINSHUO_MINI_GATEWAY";

/// `sockaddr_un.sun_path` 为 108 字节,含结尾的 NUL,所以路径最多 107 字节。
const MAX_UNIX_PATH_LENGTH: usize = 107;

const EXPECTED: &str = "应为 unix:/绝对路径 或 tcp:127.0.0.1:端口";

/// 解析后的 Gateway 地址。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayAddress {
    Unix(PathBuf),
    Tcp(SocketAddr),
}

impl GatewayAddress {
    /// 解析一段地址文本。错误信息说明期望的写法,并带上收到的文本(配置内容,不是输入内容)。
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(path) = text.strip_prefix("unix:") {
            if !path.starts_with('/') || path.len() > MAX_UNIX_PATH_LENGTH {
                return Err(format!("Gateway 地址无效({EXPECTED}),收到: {text}"));
            }
            return Ok(GatewayAddress::Unix(PathBuf::from(path)));
        }
        if let Some(sock) = text.strip_prefix("tcp:") {
            let addr: SocketAddr = sock
                .parse()
                .map_err(|_| format!("Gateway 地址无效({EXPECTED}),收到: {text}"))?;
            if !addr.ip().is_loopback() {
                return Err(format!("Gateway 地址只允许回环地址({EXPECTED}),收到: {text}"));
            }
            if addr.port() == 0 {
                return Err(format!("Gateway 端口不能为 0,收到: {text}"));
            }
            return Ok(GatewayAddress::Tcp(addr));
        }
        Err(format!("Gateway 地址无效({EXPECTED}),收到: {text}"))
    }
}

impl fmt::Display for GatewayAddress {
    /// 写回配置文件时的形式,与 [`GatewayAddress::parse`] 互逆。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GatewayAddress::Unix(path) => write!(f, "unix:{}", path.display()),
            GatewayAddress::Tcp(addr) => write!(f, "tcp:{addr}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> GatewayAddress {
        GatewayAddress::parse(text).unwrap_or_else(|e| panic!("{text} should parse: {e}"))
    }

    #[test]
    fn accepts_an_absolute_unix_socket_path() {
        assert_eq!(
            parse("unix:/run/user/1000/pinshuo-mini/gateway.sock"),
            GatewayAddress::Unix(PathBuf::from("/run/user/1000/pinshuo-mini/gateway.sock"))
        );
    }

    #[test]
    fn accepts_loopback_tcp_with_a_port_in_range() {
        assert_eq!(
            parse("tcp:127.0.0.1:50051"),
            GatewayAddress::Tcp("127.0.0.1:50051".parse().unwrap())
        );
        assert_eq!(parse("tcp:127.0.0.1:1").to_string(), "tcp:127.0.0.1:1");
        assert_eq!(parse("tcp:127.0.0.1:65535").to_string(), "tcp:127.0.0.1:65535");
        assert_eq!(parse("tcp:[::1]:50051").to_string(), "tcp:[::1]:50051");
    }

    #[test]
    fn display_round_trips_through_parse() {
        for text in ["unix:/run/x/gateway.sock", "tcp:127.0.0.1:50051"] {
            assert_eq!(parse(text).to_string(), text);
        }
    }

    #[test]
    fn unix_path_length_is_limited_to_what_sockaddr_un_holds() {
        let longest = format!("unix:/{}", "a".repeat(106)); // 路径 107 字节
        assert_eq!(parse(&longest).to_string(), longest);
        let too_long = format!("unix:/{}", "a".repeat(107)); // 路径 108 字节
        assert!(GatewayAddress::parse(&too_long).unwrap_err().contains("无效"));
    }

    #[test]
    fn rejects_relative_and_empty_unix_paths() {
        for bad in ["unix:", "unix:relative/path", "unix:./x.sock"] {
            assert!(GatewayAddress::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_every_other_form_without_falling_back() {
        for bad in [
            "",
            "localhost:50051",
            "0.0.0.0:50051",
            "tcp:0.0.0.0:50051",
            "tcp:192.168.1.5:50051",
            "tcp:127.0.0.1",
            "tcp:127.0.0.1:",
            "tcp:127.0.0.1:0",
            "tcp:127.0.0.1:65536",
            "tcp:localhost:50051",
            "127.0.0.1:50051",
            "http://127.0.0.1:50051",
            "UNIX:/x",
        ] {
            let message = GatewayAddress::parse(bad).unwrap_err();
            assert!(message.contains("Gateway 地址") || message.contains("端口"), "{bad}: {message}");
        }
    }

    #[test]
    fn the_error_quotes_the_configured_text() {
        let message = GatewayAddress::parse("localhost:50051").unwrap_err();
        assert!(message.contains("收到: localhost:50051"), "{message}");
        assert!(message.contains("unix:/绝对路径"), "{message}");
    }
}
