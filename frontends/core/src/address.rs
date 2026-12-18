//! Parsing of Gateway addresses. The syntax matches the Gateway's `gateway.listen` (see `gateway/src/config.rs`); the frontend and the Gateway use the same rules.
//!
//! Only two forms are accepted:
//! - `unix:/absolute/path`: Unix socket (Linux and others).
//! - `tcp:127.0.0.1:port`: loopback TCP (Windows uses only this form). The port must not be 0.
//!
//! Any other form is an error; it never silently falls back to another address or transport. Defaults are not defined here: the adapter decides them, for example IBus uses a socket under `$XDG_RUNTIME_DIR`.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Environment variable from which the frontend reads the Gateway address. The adapter reads it first; if it is not set, the config file or the adapter's own default is used.
pub const GATEWAY_ADDR_ENV: &str = "PINSHUO_MINI_GATEWAY";

/// `sockaddr_un.sun_path` is 108 bytes including the trailing NUL, so the path is at most 107 bytes.
const MAX_UNIX_PATH_LENGTH: usize = 107;

const EXPECTED: &str = "expected unix:/absolute/path or tcp:127.0.0.1:port";

/// A parsed Gateway address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayAddress {
    Unix(PathBuf),
    Tcp(SocketAddr),
}

impl GatewayAddress {
    /// Parses an address text. The error states the expected form and includes the text received (config content, not input).
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(path) = text.strip_prefix("unix:") {
            if !path.starts_with('/') || path.len() > MAX_UNIX_PATH_LENGTH {
                return Err(format!("invalid Gateway address ({EXPECTED}), got: {text}"));
            }
            return Ok(GatewayAddress::Unix(PathBuf::from(path)));
        }
        if let Some(sock) = text.strip_prefix("tcp:") {
            let addr: SocketAddr = sock
                .parse()
                .map_err(|_| format!("invalid Gateway address ({EXPECTED}), got: {text}"))?;
            if !addr.ip().is_loopback() {
                return Err(format!("Gateway address must be a loopback address ({EXPECTED}), got: {text}"));
            }
            if addr.port() == 0 {
                return Err(format!("Gateway port must not be 0, got: {text}"));
            }
            return Ok(GatewayAddress::Tcp(addr));
        }
        Err(format!("invalid Gateway address ({EXPECTED}), got: {text}"))
    }
}

impl fmt::Display for GatewayAddress {
    /// The form written back to the config file; the inverse of [`GatewayAddress::parse`].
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
        let longest = format!("unix:/{}", "a".repeat(106)); // path is 107 bytes
        assert_eq!(parse(&longest).to_string(), longest);
        let too_long = format!("unix:/{}", "a".repeat(107)); // path is 108 bytes
        assert!(GatewayAddress::parse(&too_long).unwrap_err().contains("invalid"));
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
            assert!(message.contains("Gateway address") || message.contains("port"), "{bad}: {message}");
        }
    }

    #[test]
    fn the_error_quotes_the_configured_text() {
        let message = GatewayAddress::parse("localhost:50051").unwrap_err();
        assert!(message.contains("got: localhost:50051"), "{message}");
        assert!(message.contains("unix:/absolute/path"), "{message}");
    }
}
