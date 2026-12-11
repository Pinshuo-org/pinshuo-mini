//! 日志里不能出现拼音、预编辑、候选和上屏文字。单独一个测试文件(单独一个进程):它设置日志文件的环境变量,不影响别的测试。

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
        // 正常输入、上屏、取消、重置、焦点离开
        c.type_keys(&[K_H, K_A, K_O]);
        c.key(digit(1));
        c.type_keys(&[K_N, K_I]);
        c.key(K_ESCAPE);
        c.type_keys(&[K_N, K_I]);
        c.request(&ToProxy::Reset);
        c.type_keys(&[K_H, K_A, K_O]);
        c.request(&ToProxy::Focus { focus_in: false });
        // 失败路径:传输失败、能力不可用、会话过期、组合丢失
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
    assert!(!log.is_empty(), "失败路径应当留下日志,否则这个测试什么也没检查");
    for secret in ["hao", "ni", "好", "你", "尼", "妮", "号", "浩"] {
        // 日志行里的英文词里可能含 "ni"(例如 "connection" 没有,但保险起见按整词查)。
        let hit = log.split(|c: char| !c.is_alphanumeric()).any(|w| w == secret) || (secret.chars().any(|c| !c.is_ascii()) && log.contains(secret));
        assert!(!hit, "日志里出现了 {secret:?}:\n{log}");
    }
    let _ = std::fs::remove_file(&path);
}
