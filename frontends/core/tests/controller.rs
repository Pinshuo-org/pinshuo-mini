//! 拼音控制器的按键流程测试,对着进程内的假 Gateway 跑(真的 gRPC,真的 socket)。
//!
//! 覆盖:输入 → 候选 → 翻页 → 选词 → 上屏 → 取消 → 退格 → 重置 → 焦点离开 → 后端错误 → 组合丢失 →
//! Gateway 断开和重连 → 超时。断言都写具体取值。日志不得含输入内容。

mod common;

use std::rc::Rc;
use std::time::{Duration, Instant};

use common::*;
use pinshuo_frontend_core::{GatewayAddress, PinyinController, PinyinView, DEFAULT_CALL_TIMEOUT};
use tempfile::TempDir;

struct Rig {
    _dir: Option<TempDir>,
    gw: FakeGateway,
    host: Rc<RecordingHost>,
    ctl: PinyinController,
    address: GatewayAddress,
}

impl Rig {
    fn unix() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let gw = FakeGateway::start_unix(&socket_path(&dir));
        let address = gw.address.clone();
        Self::build(Some(dir), gw, address, DEFAULT_CALL_TIMEOUT)
    }

    fn tcp() -> Self {
        let gw = FakeGateway::start_tcp(0);
        let address = gw.address.clone();
        Self::build(None, gw, address, DEFAULT_CALL_TIMEOUT)
    }

    fn build(dir: Option<TempDir>, gw: FakeGateway, address: GatewayAddress, timeout: Duration) -> Self {
        let host = Rc::new(RecordingHost::default());
        let client = client_with_timeout(&address, timeout, "test");
        let ctl = PinyinController::new(client, host.clone());
        Self { _dir: dir, gw, host, ctl, address }
    }

    /// 连续发送一串键,每个都必须被消费。
    fn type_all(&self, keys: &[u32]) {
        for &key in keys {
            assert!(self.ctl.key(key), "key {key:#x} should be consumed");
        }
    }
}

/// 拼音 "ni" 的第一页候选(总数 12,共 3 页)。
const NI_PAGE_1: &[&str] = &["你", "尼", "妮", "泥", "倪"];
const NI_PAGE_2: &[&str] = &["拟", "腻", "逆", "匿", "溺"];

// ---------------------------------------------------------------------------
// 正常流程
// ---------------------------------------------------------------------------

#[test]
fn typing_shows_candidates_then_paging_and_selecting_commits_the_right_one() {
    let rig = Rig::unix();

    assert!(rig.ctl.key(K_N));
    let after_n = rig.host.last_render();
    assert_eq!(after_n.preedit, "n");
    assert!(after_n.composing);

    assert!(rig.ctl.key(K_I));
    let view = rig.host.last_render();
    assert_eq!(view.preedit, "ni");
    assert_eq!(view.cursor, 2);
    assert_eq!(view.page, page(2, 0, 3, 12, NI_PAGE_1));

    assert!(rig.ctl.key(K_PAGE_DOWN), "PgDn is consumed while composing");
    assert_eq!(rig.host.last_render().page, page(2, 1, 3, 12, NI_PAGE_2));
    assert_eq!(rig.gw.calls("PinyinPage"), 1);

    // 第 2 页的数字 2 是 腻(页内下标 1),不是第 1 页的 尼。
    assert!(rig.ctl.key(digit(2)));
    assert_eq!(*rig.host.commits.borrow(), vec!["腻".to_string()]);
    let done = rig.host.last_render();
    assert!(!done.composing);
    assert_eq!(done.preedit, "");
    assert_eq!(done, PinyinView::default());
    assert_eq!(rig.gw.calls("PinyinSelect"), 1);
}

#[test]
fn space_commits_the_highlighted_candidate_and_return_commits_the_raw_preedit() {
    let rig = Rig::unix();
    rig.type_all(&[K_H, K_A, K_O]);
    assert!(rig.ctl.key(K_SPACE));
    assert_eq!(*rig.host.commits.borrow(), vec!["好".to_string()]);

    rig.type_all(&[K_N, K_I]);
    assert!(rig.ctl.key(K_RETURN));
    assert_eq!(
        *rig.host.commits.borrow(),
        vec!["好".to_string(), "ni".to_string()],
        "回车上屏的是拼音字母本身"
    );
    assert!(!rig.ctl.composing());
}

#[test]
fn escape_cancels_without_committing() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    assert!(rig.ctl.key(K_ESCAPE));
    assert!(rig.host.commits.borrow().is_empty(), "取消不上屏");
    assert!(!rig.ctl.composing());
    assert_eq!(rig.host.last_render(), PinyinView::default());
}

#[test]
fn backspace_removes_one_letter_and_removing_the_last_cancels() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    assert!(rig.ctl.key(K_BACKSPACE));
    let view = rig.host.last_render();
    assert_eq!(view.preedit, "n");
    assert!(view.composing);

    assert!(rig.ctl.key(K_BACKSPACE));
    assert!(!rig.ctl.composing());
    assert!(rig.host.commits.borrow().is_empty());
}

#[test]
fn clicking_a_candidate_row_selects_it_like_a_digit() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    rig.ctl.pick_row(1);
    assert_eq!(*rig.host.commits.borrow(), vec!["尼".to_string()]);
    assert!(!rig.ctl.composing());

    // 没有组合时点击什么也不做。
    rig.ctl.pick_row(0);
    assert_eq!(rig.gw.calls("PinyinSelect"), 1);
}

#[test]
fn digits_beyond_the_page_are_swallowed_without_a_request() {
    let rig = Rig::unix();
    rig.type_all(&[K_H, K_A, K_O]); // "hao" 只有 5 个候选,第 1 页满了
    assert!(rig.ctl.key(digit(9)), "数字 9 超出本页:吞掉,返回已消费");
    assert_eq!(rig.ctl.view().preedit, "hao", "组合不变");
    assert_eq!(rig.gw.calls("PinyinSelect"), 0, "吞掉时不发请求");
    assert!(rig.host.commits.borrow().is_empty());
}

#[test]
fn digit_zero_is_not_a_select_key_and_goes_to_the_gateway() {
    let rig = Rig::unix();
    rig.type_all(&[K_H, K_A, K_O]);
    // 数字 0 交给 Gateway;这个假 Gateway 对它回未处理,所以键交还应用,组合不变。
    assert!(!rig.ctl.key(digit(0)));
    assert_eq!(rig.gw.calls("PinyinSelect"), 0);
    assert_eq!(rig.ctl.view().preedit, "hao");
    let keys = rig.gw.state.lock().unwrap().keys_received.clone();
    assert_eq!(keys.last(), Some(&0x30), "数字 0 的虚拟键码是 0x30");
}

#[test]
fn keys_outside_a_composition_are_not_sent_to_the_gateway() {
    let rig = Rig::unix();
    for key in [digit(1), K_SPACE, K_RETURN, K_PAGE_DOWN, K_ESCAPE, K_BACKSPACE, 0x21 /* ! */] {
        assert!(!rig.ctl.key(key), "key {key:#x} is not ours without a composition");
    }
    assert_eq!(rig.gw.calls("PinyinKey"), 0, "没有组合时非字母键不发请求");
    assert_eq!(rig.gw.session_count(), 0, "也不开会话");
    assert!(rig.host.renders.borrow().is_empty(), "没有变化就不重画");
}

#[test]
fn uppercase_virtual_keys_start_a_composition_too() {
    let rig = Rig::unix();
    assert!(rig.ctl.key(0x4E)); // 'N'
    assert_eq!(rig.ctl.view().preedit, "n");
}

#[test]
fn committing_the_raw_text_never_reaches_the_logs() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    assert!(rig.ctl.key(K_SPACE));
    rig.type_all(&[K_H, K_A, K_O]);
    assert!(rig.ctl.key(K_RETURN));
    let logs = rig.host.all_logs();
    for secret in ["ni", "hao", "你", "好"] {
        assert!(!logs.contains(secret), "log leaks {secret:?}: {logs}");
    }
}

// ---------------------------------------------------------------------------
// 会话、重置、焦点
// ---------------------------------------------------------------------------

#[test]
fn application_reset_clears_the_gateway_and_the_view_and_the_session_stays() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    rig.ctl.reset_by_application();
    assert_eq!(rig.gw.calls("PinyinReset"), 1);
    assert!(!rig.ctl.composing());
    assert_eq!(rig.gw.session_count(), 1, "会话保留");

    assert!(rig.ctl.key(K_H));
    assert_eq!(rig.ctl.view().preedit, "h", "重置后从头开始");
    assert_eq!(rig.gw.calls("OpenSession"), 1, "没有为重置再开会话");
}

#[test]
fn losing_focus_resets_closes_the_session_and_the_next_key_opens_a_new_one() {
    let rig = Rig::unix();
    rig.type_all(&[K_N]);
    rig.ctl.release();
    assert_eq!(rig.gw.calls("PinyinReset"), 1, "组合中焦点离开先重置");
    assert_eq!(rig.gw.calls("CloseSession"), 1);
    assert_eq!(rig.gw.session_count(), 0);
    assert!(!rig.ctl.composing());

    assert!(rig.ctl.key(K_H));
    assert_eq!(rig.gw.calls("OpenSession"), 2, "下一次输入重新打开会话");
    assert_eq!(rig.gw.session_count(), 1);
    assert_eq!(rig.ctl.view().preedit, "h");
}

#[test]
fn releasing_without_a_composition_only_closes_the_session() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_ESCAPE]); // 取消后会话还开着,没有组合
    assert_eq!(rig.gw.session_count(), 1);
    rig.ctl.release();
    assert_eq!(rig.gw.calls("PinyinReset"), 0, "没有组合就不发重置");
    assert_eq!(rig.gw.calls("CloseSession"), 1);
    assert_eq!(rig.gw.session_count(), 0);
}

// ---------------------------------------------------------------------------
// 后端错误与组合丢失
// ---------------------------------------------------------------------------

#[test]
fn capability_unavailable_passes_the_key_to_the_app_and_keeps_the_session() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    rig.gw.set_pinyin_unavailable(true); // 后端断开:Gateway 丢了组合
    assert!(!rig.ctl.key(K_X), "拼音不可用:按键交还应用");
    assert!(!rig.ctl.composing(), "本地组合丢弃");
    assert!(rig.host.commits.borrow().is_empty());
    assert!(
        rig.host.all_logs().contains("PinyinKey refused with ClientError code 3"),
        "日志只写错误码: {}",
        rig.host.all_logs()
    );
    assert_eq!(rig.gw.session_count(), 1, "会话保留,不重开");

    rig.gw.set_pinyin_unavailable(false);
    assert!(rig.ctl.key(K_H));
    assert_eq!(rig.ctl.view().preedit, "h", "恢复后 Gateway 报告组合丢失,新组合从 h 开始");
    assert_eq!(rig.gw.calls("OpenSession"), 1);
}

#[test]
fn gateway_reporting_lost_composition_restarts_the_preedit_from_the_new_key() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    rig.gw.lose_compositions();

    assert!(rig.ctl.key(K_H));
    let view = rig.host.last_render();
    assert_eq!(view.preedit, "h", "丢失后不得显示旧的 ni");
    assert!(view.composing);
    assert!(rig.host.all_logs().contains("composition lost on the gateway"));
}

#[test]
fn a_failed_select_drops_the_composition_and_hands_the_digit_to_the_app() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    // Gateway 那边的组合被清掉了(快照号没变),前端还以为有组合:选词会被拒绝(INVALID_CANDIDATE)。
    for session in rig.gw.state.lock().unwrap().sessions.values_mut() {
        session.preedit.clear();
    }
    assert!(!rig.ctl.key(digit(1)), "选词失败:数字交还应用");
    assert!(rig.host.all_logs().contains("PinyinSelect refused with ClientError code 9"));
    assert!(!rig.ctl.composing());
    assert!(rig.host.commits.borrow().is_empty());
}

// ---------------------------------------------------------------------------
// 传输层:断开、重连、超时、Gateway 晚于前端启动
// ---------------------------------------------------------------------------

#[test]
fn transport_failure_passes_keys_to_the_app_and_recovers_after_the_gateway_restarts() {
    let mut rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);

    rig.gw.restart(); // 停止再启动:会话全部丢失,已有连接收到 GOAWAY
    assert!(!rig.ctl.key(K_H), "组合中 Gateway 不认得会话:键交还应用");
    assert!(!rig.ctl.composing());
    assert!(
        rig.host.all_logs().contains("PinyinKey refused with ClientError code 2"),
        "UNKNOWN_SESSION 的错误码是 2: {}",
        rig.host.all_logs()
    );

    // 会话 ID 已忘掉。没有组合时的字母键会重新打开会话并重试一次,第一个字母不丢。
    assert!(rig.ctl.key(K_N));
    assert_eq!(rig.ctl.view().preedit, "n");
    assert_eq!(rig.gw.calls("OpenSession"), 1, "新 Gateway 上重新打开");
}

#[test]
fn first_letter_after_gateway_restart_is_not_lost_when_not_composing() {
    let mut rig = Rig::unix();
    rig.type_all(&[K_N, K_ESCAPE]); // 取消后会话还开着,但没有组合
    assert!(!rig.ctl.composing());

    rig.gw.restart();
    assert!(rig.ctl.key(K_I), "会话 ID 过期:忘掉后重开并重试,字母不交给应用");
    assert_eq!(rig.ctl.view().preedit, "i");
    assert_eq!(rig.gw.calls("OpenSession"), 1);
    assert_eq!(rig.gw.calls("PinyinKey"), 2, "新 Gateway 收到两次:第一次因会话过期被拒,第二次是重试");
}

#[test]
fn gateway_down_while_composing_hands_keys_back_then_works_when_it_is_back() {
    let mut rig = Rig::tcp();
    rig.type_all(&[K_N, K_I]);
    rig.gw.stop();

    assert!(!rig.ctl.key(K_H), "连不上:按键交还应用");
    assert!(!rig.ctl.composing());
    assert!(
        rig.host.all_logs().contains("PinyinKey failed with gRPC status"),
        "传输失败只写方法名和状态码: {}",
        rig.host.all_logs()
    );

    rig.gw.restart();
    assert!(rig.ctl.key(K_N), "Gateway 回来后不用重启前端");
    assert_eq!(rig.ctl.view().preedit, "n");
}

#[test]
fn a_gateway_that_is_not_up_yet_does_not_fail_at_creation() {
    let port = free_port();
    let address = GatewayAddress::Tcp(format!("127.0.0.1:{port}").parse().unwrap());
    let host = Rc::new(RecordingHost::default());
    let ctl = PinyinController::new(client_for(&address, "test"), host.clone());

    assert!(!ctl.key(K_N), "没有 Gateway:按键交还应用,不 panic");
    assert!(host.all_logs().contains("failed with gRPC status"));

    let mut gw = FakeGateway::start_tcp(port);
    assert!(ctl.key(K_N), "Gateway 起来后同一个前端直接可用");
    assert_eq!(ctl.view().preedit, "n");
    gw.stop();
}

#[test]
fn a_slow_gateway_is_bounded_by_the_call_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let gw = FakeGateway::start_unix(&socket_path(&dir));
    let address = gw.address.clone();
    let host = Rc::new(RecordingHost::default());
    let ctl = PinyinController::new(client_with_timeout(&address, Duration::from_millis(200), "test"), host.clone());

    assert!(ctl.key(K_N), "先正常开始一个组合");
    gw.state.lock().unwrap().key_delay = Duration::from_secs(3);

    let started = Instant::now();
    assert!(!ctl.key(K_I), "超时:按键交还应用");
    let waited = started.elapsed();
    assert!(waited < Duration::from_millis(1500), "主线程最多等一个超时: {waited:?}");
    assert!(host.all_logs().contains("PinyinKey failed with gRPC status 4"), "DEADLINE_EXCEEDED 是 4: {}", host.all_logs());
    assert!(!ctl.composing());
}

// ---------------------------------------------------------------------------
// 两种传输跑同一套流程
// ---------------------------------------------------------------------------

#[test]
fn the_same_flow_works_over_loopback_tcp() {
    let rig = Rig::tcp();
    assert!(matches!(rig.address, GatewayAddress::Tcp(_)));
    rig.type_all(&[K_H, K_A, K_O]);
    assert!(rig.ctl.key(K_SPACE));
    assert_eq!(*rig.host.commits.borrow(), vec!["好".to_string()]);
}

#[test]
fn the_same_flow_works_over_a_unix_socket() {
    let rig = Rig::unix();
    assert!(matches!(rig.address, GatewayAddress::Unix(_)));
    rig.type_all(&[K_H, K_A, K_O]);
    assert!(rig.ctl.key(K_SPACE));
    assert_eq!(*rig.host.commits.borrow(), vec!["好".to_string()]);
}
