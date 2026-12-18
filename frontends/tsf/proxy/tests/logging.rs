//! Logs must not contain pinyin, preedit, candidates or committed text. This is a separate test file (a separate process): it sets the log file environment variable without affecting other tests.

mod common;

use common::*;
use pinshuo_mini_tsf_ipc::ToProxy;

#[test]
fn the_proxy_log_never_contains_what_the_user_typed_or_the_candidates() {
    let path = std::env::temp_dir().join(format!("pinshuo-mini-proxy-log-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&path);
    std::env::set_var("PINSHUO_MINI_PROXY_LOG", &path);

    let mut h = Harness::start();
    {
        let mut c = h.connect();
        // normal input, commit, cancel, reset, focus out
        c.type_keys(&[K_H, K_A, K_O]);
        c.key(digit(1));
        c.type_keys(&[K_N, K_I]);
        c.key(K_ESCAPE);
        c.type_keys(&[K_N, K_I]);
        c.request(&ToProxy::Reset);
        c.type_keys(&[K_H, K_A, K_O]);
        c.request(&ToProxy::Focus { focus_in: false });
        // failure paths: transport failure, capability unavailable, session expired, composition lost
        c.type_keys(&[K_H, K_A, K_O]);
        h.gateway.stop();
        c.key(K_SPACE);
        h.gateway.restart();
        wait_for(10, || c.key(K_H).1);
        h.gateway.set_pinyin_unavailable(true);
        c.key(K_A);
        h.gateway.set_pinyin_unavailable(false);
        wait_for(5, || c.key(K_H).1);
        h.gateway.lose_compositions();
        c.key(K_A);
    }
    drop(h);

    let log = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(!log.is_empty(), "failure paths should leave log lines, otherwise this test checks nothing");
    for secret in ["hao", "ni", "好", "你", "尼", "妮", "号", "浩"] {
        // English words in log lines may contain "ni" ("connection" does not, but match whole words to be safe).
        let hit = log.split(|c: char| !c.is_alphanumeric()).any(|w| w == secret) || (secret.chars().any(|c| !c.is_ascii()) && log.contains(secret));
        assert!(!hit, "log contains {secret:?}:\n{log}");
    }
    let _ = std::fs::remove_file(&path);
}
