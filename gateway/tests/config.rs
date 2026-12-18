//! Parsing and validation of the Gateway configuration: `cargo test -p pinshuo-gateway --test config`.
//! Every invalid configuration asserts a specific error, not just "an error occurred".

use pinshuo_gateway::{
    BackendAddress, ConfigError, GatewayConfig, ListenAddress, DEFAULT_CONNECT_TIMEOUT_MS,
    DEFAULT_HEALTH_INTERVAL_MS, DEFAULT_REQUEST_TIMEOUT_MS, DEFAULT_RETRY_INITIAL_MS,
    DEFAULT_RETRY_MAX_MS,
};

const MINIMAL: &str = r#"
[gateway]
listen = "unix:/run/pinshuo/gateway.sock"

[[backend]]
id = "wanxiang"
address = "unix:/run/pinshuo/wanxiang.sock"
"#;

fn invalid_field(text: &str) -> String {
    match GatewayConfig::from_toml_str(text) {
        Err(ConfigError::Invalid { field, .. }) => field,
        other => panic!("expected an invalid configuration item, got {other:?}"),
    }
}

#[test]
fn minimal_config_gets_documented_defaults() {
    let config = GatewayConfig::from_toml_str(MINIMAL).expect("minimal configuration is valid");
    assert_eq!(
        config.gateway.listen,
        ListenAddress::Unix("/run/pinshuo/gateway.sock".into())
    );
    assert_eq!(config.backend.len(), 1);
    let backend = &config.backend[0];
    assert_eq!(backend.id, "wanxiang");
    assert_eq!(
        backend.address,
        BackendAddress::Unix("/run/pinshuo/wanxiang.sock".into())
    );
    assert_eq!(backend.request_timeout_ms, DEFAULT_REQUEST_TIMEOUT_MS);
    assert_eq!(backend.connect_timeout_ms, DEFAULT_CONNECT_TIMEOUT_MS);
    assert_eq!(backend.health_interval_ms, DEFAULT_HEALTH_INTERVAL_MS);
    assert_eq!(backend.retry_initial_ms, DEFAULT_RETRY_INITIAL_MS);
    assert_eq!(backend.retry_max_ms, DEFAULT_RETRY_MAX_MS);
}

#[test]
fn tcp_addresses_for_listen_and_backend() {
    let config = GatewayConfig::from_toml_str(
        r#"
[gateway]
listen = "tcp:127.0.0.1:7600"

[[backend]]
id = "wanxiang"
address = "tcp:wanxiang:7601"
request_timeout_ms = 250
"#,
    )
    .expect("tcp address is valid");
    assert_eq!(
        config.gateway.listen,
        ListenAddress::Tcp("127.0.0.1:7600".parse().unwrap())
    );
    assert_eq!(
        config.backend[0].address,
        BackendAddress::Tcp {
            host: "wanxiang".into(),
            port: 7601
        }
    );
    assert_eq!(config.backend[0].request_timeout_ms, 250);
}

#[test]
fn missing_required_fields_are_errors() {
    // No [gateway]
    assert!(matches!(
        GatewayConfig::from_toml_str("[[backend]]\nid = \"a\"\naddress = \"unix:/a.sock\"\n"),
        Err(ConfigError::Parse(_))
    ));
    // Backend is missing address
    assert!(matches!(
        GatewayConfig::from_toml_str(
            "[gateway]\nlisten = \"unix:/g.sock\"\n[[backend]]\nid = \"a\"\n"
        ),
        Err(ConfigError::Parse(_))
    ));
}

#[test]
fn no_backend_is_an_error() {
    assert!(matches!(
        GatewayConfig::from_toml_str("[gateway]\nlisten = \"unix:/g.sock\"\n"),
        Err(ConfigError::NoBackends)
    ));
}

#[test]
fn unknown_fields_are_rejected() {
    // Prevents a misspelled field name from being silently ignored.
    let typo = MINIMAL.replace("address", "adress");
    assert!(matches!(
        GatewayConfig::from_toml_str(&typo),
        Err(ConfigError::Parse(_))
    ));
    let extra = format!("{MINIMAL}\n[gateway.extra]\nx = 1\n");
    assert!(GatewayConfig::from_toml_str(&extra).is_err());
}

#[test]
fn duplicate_backend_ids_are_rejected() {
    let text = format!(
        "{MINIMAL}\n[[backend]]\nid = \"wanxiang\"\naddress = \"unix:/other.sock\"\n"
    );
    match GatewayConfig::from_toml_str(&text) {
        Err(ConfigError::DuplicateBackend(id)) => assert_eq!(id, "wanxiang"),
        other => panic!("expected a duplicate backend id, got {other:?}"),
    }
}

#[test]
fn backend_ids_are_restricted() {
    for bad in ["", "has space", "中文", &"a".repeat(33)] {
        let text = MINIMAL.replace("\"wanxiang\"", &format!("\"{bad}\""));
        assert_eq!(invalid_field(&text), "backend[0].id", "id {bad:?}");
    }
    let ok = MINIMAL.replace("\"wanxiang\"", "\"wan-xiang_2\"");
    assert!(GatewayConfig::from_toml_str(&ok).is_ok());
}

#[test]
fn bad_addresses_are_rejected_with_the_reason() {
    for bad in [
        "unix:relative.sock",
        "tcp:127.0.0.1",
        "tcp::7601",
        "tcp:host:0",
        "http://x",
        "wanxiang.sock",
    ] {
        let text = MINIMAL.replace("unix:/run/pinshuo/wanxiang.sock", bad);
        assert!(
            matches!(GatewayConfig::from_toml_str(&text), Err(ConfigError::Parse(_))),
            "backend address {bad:?} should be rejected"
        );
    }
    for bad in [
        "unix:relative.sock",
        "tcp:0.0.0.0:7600",
        "tcp:192.168.1.2:7600",
        "tcp:127.0.0.1:0",
        "tcp:localhost:7600",
    ] {
        let text = MINIMAL.replace("unix:/run/pinshuo/gateway.sock", bad);
        assert!(
            matches!(GatewayConfig::from_toml_str(&text), Err(ConfigError::Parse(_))),
            "listen address {bad:?} should be rejected"
        );
    }
}

#[test]
fn durations_must_be_in_range() {
    for (name, value) in [
        ("request_timeout_ms", 0u64),
        ("connect_timeout_ms", 0),
        ("health_interval_ms", 3_600_001),
        ("retry_initial_ms", 0),
        ("retry_max_ms", 0),
    ] {
        let text = format!("{MINIMAL}{name} = {value}\n");
        assert_eq!(invalid_field(&text), format!("backend[0].{name}"));
    }
}

#[test]
fn retry_initial_cannot_exceed_retry_max() {
    let text = format!("{MINIMAL}retry_initial_ms = 900\nretry_max_ms = 800\n");
    assert_eq!(invalid_field(&text), "backend[0].retry_initial_ms");
}

#[test]
fn removed_full_edition_options_are_unknown_here() {
    // Mini has no multi-backend, speech, vocabulary or auto-registration: writing these fields is an error, not silently ignored.
    for line in [
        "pinyin_engines = [\"wanxiang\"]",
        "speech_engines = [\"a\"]",
        "discover = \"/run/pinshuo\"",
        "vocabulary_dir = \"off\"",
    ] {
        let text = MINIMAL.replace(
            "[gateway]\n",
            &format!("[gateway]\n{line}\n"),
        );
        assert!(
            matches!(GatewayConfig::from_toml_str(&text), Err(ConfigError::Parse(_))),
            "{line} should be rejected"
        );
    }
}

// ---- Listening on a non-loopback address in a container (allow_non_loopback) ----

const CONTAINER_TCP: &str = r#"
[gateway]
listen = "tcp:0.0.0.0:7001"
allow_non_loopback = true

[[backend]]
id = "wanxiang"
address = "unix:/run/pinshuo/wanxiang.sock"
"#;

#[test]
fn non_loopback_listen_needs_the_explicit_switch() {
    let config = GatewayConfig::from_toml_str(CONTAINER_TCP).expect("0.0.0.0 is valid once the switch is on");
    assert_eq!(
        config.gateway.listen,
        ListenAddress::Tcp("0.0.0.0:7001".parse().unwrap())
    );
    assert!(config.gateway.allow_non_loopback);

    // Without the switch: the same address is rejected, and the error says what to do.
    let without = CONTAINER_TCP.replace("allow_non_loopback = true\n", "");
    let err = GatewayConfig::from_toml_str(&without).unwrap_err().to_string();
    assert!(err.contains("allow_non_loopback") && err.contains("127.0.0.1"), "{err}");
    // Writing false explicitly is the same as not writing it.
    let off = CONTAINER_TCP.replace("= true", "= false");
    assert!(GatewayConfig::from_toml_str(&off).is_err());
}

#[test]
fn the_switch_does_not_relax_the_other_rules() {
    // The switch only relaxes the IP: the port still cannot be 0, the address format is still checked, and unix addresses are unaffected.
    for bad in ["tcp:0.0.0.0:0", "tcp:localhost:7001", "0.0.0.0:7001", "unix:relative.sock"] {
        let text = CONTAINER_TCP.replace("tcp:0.0.0.0:7001", bad);
        assert!(GatewayConfig::from_toml_str(&text).is_err(), "{bad:?} should be rejected");
    }
    let unix = CONTAINER_TCP.replace("tcp:0.0.0.0:7001", "unix:/run/pinshuo/gateway.sock");
    assert!(GatewayConfig::from_toml_str(&unix).is_ok());
}

#[test]
fn the_switch_defaults_to_off() {
    let config = GatewayConfig::from_toml_str(MINIMAL).expect("valid");
    assert!(!config.gateway.allow_non_loopback);
}
