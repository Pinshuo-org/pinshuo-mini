//! Gateway 地址的解析:`unix:/绝对路径`,或 `tcp:127.0.0.1:端口`(只允许回环地址,端口不为 0)。
//!
//! 与 Gateway 的监听地址规则一致(见 gateway/src/config.rs)。错误信息只说明格式,不回显其他内容。

use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;

/// 客户端要连接的 Gateway 地址。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Address {
    Unix(PathBuf),
    Tcp(SocketAddr),
}

impl FromStr for Address {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if let Some(path) = text.strip_prefix("unix:") {
            let path = PathBuf::from(path);
            return if path.is_absolute() {
                Ok(Address::Unix(path))
            } else {
                Err("unix 地址必须是绝对路径,写成 unix:/路径".to_string())
            };
        }
        if let Some(sock) = text.strip_prefix("tcp:") {
            let addr: SocketAddr = sock
                .parse()
                .map_err(|_| "tcp 地址需要写成 tcp:127.0.0.1:端口".to_string())?;
            if !addr.ip().is_loopback() {
                return Err("tcp 地址只允许回环地址,写成 tcp:127.0.0.1:端口".to_string());
            }
            if addr.port() == 0 {
                return Err("tcp 端口不能为 0".to_string());
            }
            return Ok(Address::Tcp(addr));
        }
        Err("地址只接受 unix:/绝对路径 或 tcp:127.0.0.1:端口".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_unix_and_loopback_tcp() {
        assert_eq!(
            Address::from_str("unix:/run/user/1000/pinshuo/gateway.sock").unwrap(),
            Address::Unix(PathBuf::from("/run/user/1000/pinshuo/gateway.sock"))
        );
        assert_eq!(
            Address::from_str("tcp:127.0.0.1:7001").unwrap(),
            Address::Tcp("127.0.0.1:7001".parse().unwrap())
        );
    }

    #[test]
    fn rejects_relative_unix_and_non_loopback_and_zero_port() {
        assert!(Address::from_str("unix:relative.sock").is_err());
        assert!(Address::from_str("tcp:0.0.0.0:7001").is_err());
        assert!(Address::from_str("tcp:127.0.0.1:0").is_err());
        assert!(Address::from_str("http://127.0.0.1:7001").is_err());
    }
}
