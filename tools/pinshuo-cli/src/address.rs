//! Parsing of Gateway addresses: `unix:/absolute/path`, or `tcp:127.0.0.1:port` (loopback addresses only, port not 0).
//!
//! Matches the Gateway's listen address rules (see gateway/src/config.rs). Error messages only describe the format and echo nothing else.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;

/// The Gateway address the client connects to.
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
                Err("unix address must be an absolute path, written as unix:/path".to_string())
            };
        }
        if let Some(sock) = text.strip_prefix("tcp:") {
            let addr: SocketAddr = sock
                .parse()
                .map_err(|_| "tcp address must be written as tcp:127.0.0.1:port".to_string())?;
            if !addr.ip().is_loopback() {
                return Err("tcp address must be a loopback address, written as tcp:127.0.0.1:port".to_string());
            }
            if addr.port() == 0 {
                return Err("tcp port must not be 0".to_string());
            }
            return Ok(Address::Tcp(addr));
        }
        Err("address must be unix:/absolute/path or tcp:127.0.0.1:port".to_string())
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
