//! 部署示例配置(deploy/gateway.example.toml)的检查:
//! 用 Gateway 自己的解析器读一遍,字段值与默认值一致,并且每个配置项上方都有注释。
//! 放在这里是因为命令行客户端的开发依赖里已经有 Gateway 库;这个测试不启动任何服务。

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
    let config = GatewayConfig::load(&example_path()).expect("示例配置应能被 Gateway 解析");

    assert_eq!(
        config.gateway.listen,
        ListenAddress::Unix(PathBuf::from("/run/pinshuo/gateway.sock"))
    );
    assert_eq!(config.backend.len(), 1, "mini 只登记一个拼音后端");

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
    let text = std::fs::read_to_string(example_path()).expect("读取示例配置");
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
            .unwrap_or_else(|| panic!("示例配置缺少配置项 {key}"));
        assert!(
            index > 0 && lines[index - 1].starts_with('#'),
            "配置项 {key} 上方应有注释"
        );
    }
}

#[test]
fn a_misspelled_key_in_the_example_would_be_rejected_by_the_parser() {
    // 确认示例依赖的解析器确实拒绝未知字段(deny_unknown_fields):拼错的字段不会被静默忽略。
    let text = std::fs::read_to_string(example_path()).expect("读取示例配置");
    let with_typo = text.replace("retry_max_ms = 5000", "retry_max_mz = 5000");
    assert!(GatewayConfig::from_toml_str(&with_typo).is_err());
}

/// 换后端用的配置(deploy/gateway.<后端>.example.toml):能被 Gateway 解析,只登记一个后端,
/// 后端 id 与套接字文件名一致(compose.yaml 里各服务的 `--listen` 是 `<id>.sock`)。
#[test]
fn per_backend_examples_register_exactly_one_matching_backend() {
    for id in ["rime-ice", "rime-frost", "qingjian", "libime"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../deploy/gateway.{id}.example.toml"));
        let config = GatewayConfig::load(&path)
            .unwrap_or_else(|e| panic!("gateway.{id}.example.toml 应能被 Gateway 解析: {e}"));
        assert_eq!(
            config.gateway.listen,
            ListenAddress::Unix(PathBuf::from("/run/pinshuo/gateway.sock"))
        );
        assert_eq!(config.backend.len(), 1, "{id}: mini 只登记一个拼音后端");
        assert_eq!(config.backend[0].id, id);
        assert_eq!(
            config.backend[0].address,
            BackendAddress::Unix(PathBuf::from(format!("/run/pinshuo/{id}.sock")))
        );
    }
}
