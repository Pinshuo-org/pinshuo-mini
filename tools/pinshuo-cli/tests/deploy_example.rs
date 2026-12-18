//! Checks of the deployment example config (deploy/gateway.example.toml):
//! read with the Gateway's own parser; field values match the defaults, and every config item has a comment above it.
//! It lives here because the command-line client's dev dependencies already include the Gateway library; this test starts no service.

use std::path::PathBuf;

use pinshuo_gateway::{
    BackendAddress, GatewayConfig, ListenAddress, DEFAULT_CONNECT_TIMEOUT_MS,
    DEFAULT_HEALTH_INTERVAL_MS, DEFAULT_REQUEST_TIMEOUT_MS, DEFAULT_RETRY_INITIAL_MS,
    DEFAULT_RETRY_MAX_MS,
};

fn example_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../deploy/gateway.example.toml")
}

#[test]
fn example_parses_with_gateway_config_and_matches_defaults() {
    let config = GatewayConfig::load(&example_path()).expect("the example config should be parseable by the Gateway");

    assert_eq!(
        config.gateway.listen,
        ListenAddress::Unix(PathBuf::from("/run/pinshuo/gateway.sock"))
    );
    assert_eq!(config.backend.len(), 1, "mini registers only one pinyin backend");

    let backend = &config.backend[0];
    assert_eq!(backend.id, "wanxiang");
    assert_eq!(
        backend.address,
        BackendAddress::Unix(PathBuf::from("/run/pinshuo/wanxiang.sock"))
    );
    assert_eq!(backend.request_timeout_ms, DEFAULT_REQUEST_TIMEOUT_MS);
    assert_eq!(backend.connect_timeout_ms, DEFAULT_CONNECT_TIMEOUT_MS);
    assert_eq!(backend.health_interval_ms, DEFAULT_HEALTH_INTERVAL_MS);
    assert_eq!(backend.retry_initial_ms, DEFAULT_RETRY_INITIAL_MS);
    assert_eq!(backend.retry_max_ms, DEFAULT_RETRY_MAX_MS);
}

#[test]
fn example_lists_every_configured_key_with_a_comment_above_it() {
    let text = std::fs::read_to_string(example_path()).expect("read the example config");
    let lines: Vec<&str> = text.lines().collect();
    let keys = [
        "listen",
        "id",
        "address",
        "request_timeout_ms",
        "connect_timeout_ms",
        "health_interval_ms",
        "retry_initial_ms",
        "retry_max_ms",
    ];
    for key in keys {
        let prefix = format!("{key} = ");
        let index = lines
            .iter()
            .position(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("the example config is missing the item {key}"));
        assert!(
            index > 0 && lines[index - 1].starts_with('#'),
            "config item {key} should have a comment above it"
        );
    }
}

#[test]
fn a_misspelled_key_in_the_example_would_be_rejected_by_the_parser() {
    // Confirm that the parser the example depends on really rejects unknown fields (deny_unknown_fields): a misspelled field is not silently ignored.
    let text = std::fs::read_to_string(example_path()).expect("read the example config");
    let with_typo = text.replace("retry_max_ms = 5000", "retry_max_mz = 5000");
    assert!(GatewayConfig::from_toml_str(&with_typo).is_err());
}

/// Config for switching backends (deploy/gateway.<backend>.example.toml): parseable by the Gateway, registers only one backend,
/// the backend id matches the socket file name (the `--listen` of each service in compose.yaml is `<id>.sock`).
#[test]
fn per_backend_examples_register_exactly_one_matching_backend() {
    for id in ["rime-ice", "rime-frost", "qingjian", "libime"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../deploy/gateway.{id}.example.toml"));
        let config = GatewayConfig::load(&path)
            .unwrap_or_else(|e| panic!("gateway.{id}.example.toml should be parseable by the Gateway: {e}"));
        assert_eq!(
            config.gateway.listen,
            ListenAddress::Unix(PathBuf::from("/run/pinshuo/gateway.sock"))
        );
        assert_eq!(config.backend.len(), 1, "{id}: mini registers only one pinyin backend");
        assert_eq!(config.backend[0].id, id);
        assert_eq!(
            config.backend[0].address,
            BackendAddress::Unix(PathBuf::from(format!("/run/pinshuo/{id}.sock")))
        );
    }
}
