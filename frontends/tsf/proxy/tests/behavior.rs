//! 代理的行为测试:真的 `Server` 加真的 tonic 假 Gateway,线协议客户端扮演 DLL。传输是回环 TCP(命名管道的部分见 `winpipe.rs`)。
//! 每个测试对应 README 里"测试"一节列的一条场景。

mod common;

use common::*;
use pinshuo_mini_tsf_ipc::{FromProxy, RenderState, ToProxy, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_SUPER, PROTOCOL_VERSION};

fn render(preedit: &str, highlight: u32, candidates: &[&str]) -> RenderState {
    RenderState { composing: true, preedit: preedit.into(), cursor: preedit.len() as u32, highlight, candidates: candidates.iter().map(|s| s.to_string()).collect() }
}

const NI_PAGE_1: [&str; 5] = ["你", "尼", "妮", "泥", "倪"];
const NI_PAGE_2: [&str; 5] = ["拟", "腻", "逆", "匿", "溺"];

#[test]
fn typing_shows_preedit_and_the_first_page_and_a_digit_commits() {
    let h = Harness::start();
    let mut c = h.connect();

    let (effects, eaten) = c.key(K_N);
    assert!(eaten);
    assert_eq!(last_render(&effects).preedit, "n");
    let (effects, eaten) = c.key(K_I);
    assert!(eaten);
    assert_eq!(last_render(&effects), render("ni", 0, &NI_PAGE_1));

    // 数字 1:先上屏,后清空预编辑和候选。
    let (effects, eaten) = c.key(digit(1));
    assert!(eaten);
    assert_eq!(effects, vec![FromProxy::Commit("你".into()), FromProxy::Render(RenderState::default())]);
    assert_eq!(h.gateway.session_count(), 1, "一条连接一个 Gateway 会话");
}

#[test]
fn space_commits_the_highlighted_candidate() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_H, K_A, K_O]);
    let (effects, eaten) = c.key(K_SPACE);
    assert!(eaten);
    assert_eq!(commits(&effects), vec!["好"]);
    assert!(!last_render(&effects).composing);
}

#[test]
fn page_down_shows_the_next_page_and_a_digit_picks_from_it() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N, K_I]);
    let (effects, eaten) = c.key(K_PAGE_DOWN);
    assert!(eaten);
    assert_eq!(last_render(&effects), render("ni", 0, &NI_PAGE_2));
    let (effects, _) = c.key(digit(2));
    assert_eq!(commits(&effects), vec!["腻"]);
}

#[test]
fn a_digit_beyond_the_page_is_swallowed_without_a_request() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_H, K_A, K_O]); // 只有 5 个候选,第 9 个不存在
    let before = h.gateway.calls("PinyinSelect");
    let (effects, eaten) = c.key(digit(9));
    assert!(eaten, "数字被吞掉");
    assert!(effects.is_empty(), "没有任何效果:{effects:?}");
    assert_eq!(h.gateway.calls("PinyinSelect"), before, "不发请求");
    // 组合不变:空格仍然上屏第一个候选
    let (effects, _) = c.key(K_SPACE);
    assert_eq!(commits(&effects), vec!["好"]);
}

#[test]
fn escape_cancels_the_composition_without_committing() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N, K_I]);
    let (effects, eaten) = c.key(K_ESCAPE);
    assert!(eaten);
    assert!(commits(&effects).is_empty());
    assert_eq!(last_render(&effects), RenderState::default());
}

#[test]
fn mouse_pick_commits_the_row() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N, K_I]);
    let (effects, eaten) = c.request(&ToProxy::PickRow(2));
    assert!(eaten);
    assert_eq!(commits(&effects), vec!["妮"]);
    // 超出当前页的行什么也不做
    c.type_keys(&[K_N, K_I]);
    let (effects, _) = c.request(&ToProxy::PickRow(7));
    assert!(commits(&effects).is_empty());
}

#[test]
fn releases_and_modifier_chords_are_handed_back_without_a_request() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N]); // 有组合时也一样
    let before = h.gateway.calls("PinyinKey");
    for mods in [MOD_CTRL, MOD_ALT, MOD_SUPER, MOD_SHIFT, MOD_SHIFT | MOD_CTRL] {
        let (effects, eaten) = c.request(&ToProxy::Key { keysym: K_I, mods, release: false, probe: false });
        assert!(!eaten, "mods {mods:#x} must be handed back");
        assert!(effects.is_empty());
    }
    let (_, eaten) = c.request(&ToProxy::Key { keysym: K_I, mods: 0, release: true, probe: false });
    assert!(!eaten, "抬起事件交还应用");
    assert_eq!(h.gateway.calls("PinyinKey"), before, "这些键都不发给 Gateway");
}

#[test]
fn without_a_composition_only_letters_start_one() {
    let h = Harness::start();
    let mut c = h.connect();
    for k in [K_SPACE, digit(1), K_ESCAPE, K_PAGE_DOWN, K_F1, 0x2c /* , */] {
        let (effects, eaten) = c.key(k);
        assert!(!eaten, "key {k:#x} with no composition goes back to the application");
        assert!(effects.is_empty());
    }
    assert_eq!(h.gateway.calls("PinyinKey"), 0);
    assert_eq!(h.gateway.calls("OpenSession"), 0, "没有开始组合就不开会话");
}

#[test]
fn a_probe_answers_without_changing_anything() {
    let h = Harness::start();
    let mut c = h.connect();
    // 没有组合:只有字母会被吃掉
    assert!(c.probe(K_N, 0));
    assert!(!c.probe(K_SPACE, 0));
    assert!(!c.probe(digit(1), 0));
    // 带修饰键、抬起都不会
    for mods in [MOD_CTRL, MOD_ALT, MOD_SUPER, MOD_SHIFT] {
        assert!(!c.probe(K_N, mods));
    }
    assert_eq!(h.gateway.calls("PinyinKey"), 0, "探测不碰 Gateway");
    assert_eq!(h.gateway.calls("OpenSession"), 0);
    // 组合中:有虚拟键的键都算吃掉;没有虚拟键的不算
    c.type_keys(&[K_N, K_I]);
    assert!(c.probe(K_SPACE, 0));
    assert!(c.probe(digit(1), 0));
    assert!(c.probe(K_PAGE_DOWN, 0));
    assert!(!c.probe(K_F1, 0));
    // 探测之后状态没变:空格仍然上屏第一个候选
    let (effects, _) = c.key(K_SPACE);
    assert_eq!(commits(&effects), vec!["你"]);
}

#[test]
fn focus_out_resets_then_closes_the_session_and_typing_starts_a_new_one() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N, K_I]);
    let (effects, eaten) = c.request(&ToProxy::Focus { focus_in: false });
    assert!(!eaten);
    assert_eq!(last_render(&effects), RenderState::default(), "焦点离开丢弃预编辑");
    assert_eq!(h.gateway.calls("PinyinReset"), 1);
    assert_eq!(h.gateway.calls("CloseSession"), 1);
    assert_eq!(h.gateway.session_count(), 0);
    // 焦点进来什么也不做;再输入就重新开会话
    let (_, eaten) = c.request(&ToProxy::Focus { focus_in: true });
    assert!(!eaten);
    c.type_keys(&[K_N, K_I]);
    assert_eq!(h.gateway.calls("OpenSession"), 2);
    let (effects, _) = c.key(digit(1));
    assert_eq!(commits(&effects), vec!["你"]);
}

#[test]
fn an_application_reset_clears_the_composition_but_keeps_the_session() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N, K_I]);
    let (effects, _) = c.request(&ToProxy::Reset);
    assert_eq!(last_render(&effects), RenderState::default());
    assert_eq!(h.gateway.calls("PinyinReset"), 1);
    assert_eq!(h.gateway.session_count(), 1, "会话保留");
    assert_eq!(h.gateway.calls("OpenSession"), 1);
    // 没有组合时重置不发请求
    c.request(&ToProxy::Reset);
    assert_eq!(h.gateway.calls("PinyinReset"), 1);
}

#[test]
fn a_dropped_connection_resets_and_closes_its_session() {
    let h = Harness::start();
    {
        let mut c = h.connect();
        c.type_keys(&[K_N, K_I]);
        assert_eq!(h.gateway.session_count(), 1);
    } // 连接断开,没有 Bye
    assert!(wait_for(5, || h.gateway.session_count() == 0), "断开后会话被关闭");
    assert_eq!(h.gateway.calls("PinyinReset"), 1, "组合中断开:先 Reset");
    assert_eq!(h.gateway.calls("CloseSession"), 1);
}

#[test]
fn bye_closes_the_connection_and_the_session() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N]);
    c.send(&ToProxy::Bye);
    assert!(c.try_recv().is_none(), "代理关掉连接");
    assert!(wait_for(5, || h.gateway.session_count() == 0));
}

#[test]
fn two_connections_have_independent_sessions() {
    let h = Harness::start();
    let mut a = h.connect();
    let mut b = h.connect();
    a.type_keys(&[K_N, K_I]);
    b.type_keys(&[K_H, K_A, K_O]);
    assert_eq!(h.gateway.session_count(), 2);
    let (effects, _) = a.key(digit(1));
    assert_eq!(commits(&effects), vec!["你"]);
    let (effects, _) = b.key(digit(1));
    assert_eq!(commits(&effects), vec!["好"]);
}

#[test]
fn the_gateway_going_away_drops_the_composition_and_hands_the_key_back_then_it_recovers() {
    let mut h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N, K_I]);
    h.gateway.stop();
    let (effects, eaten) = c.key(K_SPACE);
    assert!(!eaten, "传输失败:按键交还应用");
    assert_eq!(last_render(&effects), RenderState::default(), "丢弃本地组合");
    // Gateway 回来(全新的,会话都没了):第一个字母重新开始组合
    h.gateway.restart();
    assert!(wait_for(10, || {
        let (_, eaten) = c.key(K_N);
        eaten
    }));
    let (effects, _) = c.key(K_I);
    assert_eq!(last_render(&effects).candidates, NI_PAGE_1);
}

#[test]
fn an_unavailable_pinyin_capability_hands_keys_back() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N]);
    h.gateway.set_pinyin_unavailable(true);
    let (effects, eaten) = c.key(K_I);
    assert!(!eaten);
    assert_eq!(last_render(&effects), RenderState::default());
    h.gateway.set_pinyin_unavailable(false);
    let (effects, eaten) = c.key(K_N);
    assert!(eaten, "恢复后可以继续输入");
    assert_eq!(last_render(&effects).preedit, "n");
}

#[test]
fn a_composition_lost_on_the_gateway_is_replaced_by_the_new_result() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N, K_I]);
    h.gateway.lose_compositions();
    let (effects, eaten) = c.key(K_H);
    assert!(eaten);
    assert_eq!(last_render(&effects).preedit, "h", "旧的 ni 丢了,只剩新输入的字母");
}

#[test]
fn protocol_errors_close_only_that_connection() {
    let h = Harness::start();
    let mut good = h.connect();
    good.type_keys(&[K_N]);

    // 版本不对
    let mut bad = Client::open(h.proxy);
    bad.send(&ToProxy::Hello { version: PROTOCOL_VERSION + 1, instance: 1, pid: 1 });
    assert!(bad.try_recv().is_none());
    // 未知消息类型
    let mut bad = Client::open(h.proxy);
    bad.send_raw(&[1, 0, 0, 0, 0x7f]);
    assert!(bad.try_recv().is_none());
    // 方向不对:代理消息从 DLL 一侧发来
    let mut bad = h.connect();
    bad.send(&ToProxy::Bye); // 先确认这条连接是好的,再用裸字节发 KeyReply
    let mut bad = h.connect();
    bad.send_raw(&FromProxy::KeyReply { eaten: true }.encode());
    assert!(bad.try_recv().is_none());
    // 超长的帧长度
    let mut bad = Client::open(h.proxy);
    bad.send_raw(&[0xff, 0xff, 0xff, 0x7f, 1]);
    assert!(bad.try_recv().is_none());

    // 另一条连接不受影响
    let (effects, eaten) = good.key(K_I);
    assert!(eaten);
    assert_eq!(last_render(&effects).preedit, "ni");
}

#[test]
fn a_key_before_hello_is_not_eaten() {
    let h = Harness::start();
    let mut c = Client::open(h.proxy);
    let (_, eaten) = c.key(K_N);
    assert!(!eaten);
    assert_eq!(h.gateway.calls("OpenSession"), 0);
}
