//! Key-flow tests of the pinyin controller, run against the in-process fake Gateway (real gRPC, real sockets).
//!
//! Covers: typing → candidates → paging → picking → commit → cancel → backspace → reset → focus loss → backend error → composition lost →
//! Gateway disconnect and reconnect → timeout. Assertions use exact values. Logs must not contain input.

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

    /// Sends a run of keys in sequence; each one must be consumed.
    fn type_all(&self, keys: &[u32]) {
        for &key in keys {
            assert!(self.ctl.key(key), "key {key:#x} should be consumed");
        }
    }
}

/// First-page candidates for pinyin "ni" (12 in total, 3 pages).
const NI_PAGE_1: &[&str] = &["你", "尼", "妮", "泥", "倪"];
const NI_PAGE_2: &[&str] = &["拟", "腻", "逆", "匿", "溺"];

// ---------------------------------------------------------------------------
// Normal flow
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

    // Digit 2 on page 2 is 腻 (index 1 on the page), not 尼 from page 1.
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
        "Enter commits the pinyin letters themselves"
    );
    assert!(!rig.ctl.composing());
}

#[test]
fn escape_cancels_without_committing() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    assert!(rig.ctl.key(K_ESCAPE));
    assert!(rig.host.commits.borrow().is_empty(), "cancel commits nothing");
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

    // Clicking does nothing when there is no composition.
    rig.ctl.pick_row(0);
    assert_eq!(rig.gw.calls("PinyinSelect"), 1);
}

#[test]
fn digits_beyond_the_page_are_swallowed_without_a_request() {
    let rig = Rig::unix();
    rig.type_all(&[K_H, K_A, K_O]); // "hao" has only 5 candidates, so page 1 is full
    assert!(rig.ctl.key(digit(9)), "digit 9 is beyond this page: swallowed, reported as consumed");
    assert_eq!(rig.ctl.view().preedit, "hao", "composition unchanged");
    assert_eq!(rig.gw.calls("PinyinSelect"), 0, "no request is sent when swallowed");
    assert!(rig.host.commits.borrow().is_empty());
}

#[test]
fn digit_zero_is_not_a_select_key_and_goes_to_the_gateway() {
    let rig = Rig::unix();
    rig.type_all(&[K_H, K_A, K_O]);
    // Digit 0 goes to the Gateway; this fake Gateway answers it as unhandled, so the key is handed back to the application and the composition is unchanged.
    assert!(!rig.ctl.key(digit(0)));
    assert_eq!(rig.gw.calls("PinyinSelect"), 0);
    assert_eq!(rig.ctl.view().preedit, "hao");
    let keys = rig.gw.state.lock().unwrap().keys_received.clone();
    assert_eq!(keys.last(), Some(&0x30), "the virtual key code of digit 0 is 0x30");
}

#[test]
fn keys_outside_a_composition_are_not_sent_to_the_gateway() {
    let rig = Rig::unix();
    for key in [digit(1), K_SPACE, K_RETURN, K_PAGE_DOWN, K_ESCAPE, K_BACKSPACE, 0x21 /* ! */] {
        assert!(!rig.ctl.key(key), "key {key:#x} is not ours without a composition");
    }
    assert_eq!(rig.gw.calls("PinyinKey"), 0, "non-letter keys send no request when there is no composition");
    assert_eq!(rig.gw.session_count(), 0, "and no session is opened");
    assert!(rig.host.renders.borrow().is_empty(), "no redraw without a change");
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
// Session, reset, focus
// ---------------------------------------------------------------------------

#[test]
fn application_reset_clears_the_gateway_and_the_view_and_the_session_stays() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    rig.ctl.reset_by_application();
    assert_eq!(rig.gw.calls("PinyinReset"), 1);
    assert!(!rig.ctl.composing());
    assert_eq!(rig.gw.session_count(), 1, "session kept");

    assert!(rig.ctl.key(K_H));
    assert_eq!(rig.ctl.view().preedit, "h", "starts over after reset");
    assert_eq!(rig.gw.calls("OpenSession"), 1, "no new session opened for the reset");
}

#[test]
fn losing_focus_resets_closes_the_session_and_the_next_key_opens_a_new_one() {
    let rig = Rig::unix();
    rig.type_all(&[K_N]);
    rig.ctl.release();
    assert_eq!(rig.gw.calls("PinyinReset"), 1, "focus loss while composing resets first");
    assert_eq!(rig.gw.calls("CloseSession"), 1);
    assert_eq!(rig.gw.session_count(), 0);
    assert!(!rig.ctl.composing());

    assert!(rig.ctl.key(K_H));
    assert_eq!(rig.gw.calls("OpenSession"), 2, "the next input reopens the session");
    assert_eq!(rig.gw.session_count(), 1);
    assert_eq!(rig.ctl.view().preedit, "h");
}

#[test]
fn releasing_without_a_composition_only_closes_the_session() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_ESCAPE]); // after cancel the session is still open, with no composition
    assert_eq!(rig.gw.session_count(), 1);
    rig.ctl.release();
    assert_eq!(rig.gw.calls("PinyinReset"), 0, "no reset is sent without a composition");
    assert_eq!(rig.gw.calls("CloseSession"), 1);
    assert_eq!(rig.gw.session_count(), 0);
}

// ---------------------------------------------------------------------------
// Backend errors and composition lost
// ---------------------------------------------------------------------------

#[test]
fn capability_unavailable_passes_the_key_to_the_app_and_keeps_the_session() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    rig.gw.set_pinyin_unavailable(true); // backend disconnected: the Gateway lost the composition
    assert!(!rig.ctl.key(K_X), "pinyin unavailable: the key is handed back to the application");
    assert!(!rig.ctl.composing(), "the local composition is discarded");
    assert!(rig.host.commits.borrow().is_empty());
    assert!(
        rig.host.all_logs().contains("PinyinKey refused with ClientError code 3"),
        "the log records only the error code: {}",
        rig.host.all_logs()
    );
    assert_eq!(rig.gw.session_count(), 1, "session kept, not reopened");

    rig.gw.set_pinyin_unavailable(false);
    assert!(rig.ctl.key(K_H));
    assert_eq!(rig.ctl.view().preedit, "h", "after recovery the Gateway reports the composition lost, and the new composition starts from h");
    assert_eq!(rig.gw.calls("OpenSession"), 1);
}

#[test]
fn gateway_reporting_lost_composition_restarts_the_preedit_from_the_new_key() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    rig.gw.lose_compositions();

    assert!(rig.ctl.key(K_H));
    let view = rig.host.last_render();
    assert_eq!(view.preedit, "h", "the old ni must not be shown after the loss");
    assert!(view.composing);
    assert!(rig.host.all_logs().contains("composition lost on the gateway"));
}

#[test]
fn a_failed_select_drops_the_composition_and_hands_the_digit_to_the_app() {
    let rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);
    // The Gateway side cleared the composition (the snapshot number did not change), but the frontend still thinks there is one: picking is refused (INVALID_CANDIDATE).
    for session in rig.gw.state.lock().unwrap().sessions.values_mut() {
        session.preedit.clear();
    }
    assert!(!rig.ctl.key(digit(1)), "pick failed: the digit is handed back to the application");
    assert!(rig.host.all_logs().contains("PinyinSelect refused with ClientError code 9"));
    assert!(!rig.ctl.composing());
    assert!(rig.host.commits.borrow().is_empty());
}

// ---------------------------------------------------------------------------
// Transport layer: disconnect, reconnect, timeout, Gateway starting after the frontend
// ---------------------------------------------------------------------------

#[test]
fn transport_failure_passes_keys_to_the_app_and_recovers_after_the_gateway_restarts() {
    let mut rig = Rig::unix();
    rig.type_all(&[K_N, K_I]);

    rig.gw.restart(); // stop and start again: all sessions lost, existing connections receive GOAWAY
    assert!(!rig.ctl.key(K_H), "composing and the Gateway does not know the session: key handed back to the application");
    assert!(!rig.ctl.composing());
    assert!(
        rig.host.all_logs().contains("PinyinKey refused with ClientError code 2"),
        "the error code of UNKNOWN_SESSION is 2: {}",
        rig.host.all_logs()
    );

    // The session ID is forgotten. A letter key with no composition reopens the session and retries once, so the first letter is not lost.
    assert!(rig.ctl.key(K_N));
    assert_eq!(rig.ctl.view().preedit, "n");
    assert_eq!(rig.gw.calls("OpenSession"), 1, "reopened on the new Gateway");
}

#[test]
fn first_letter_after_gateway_restart_is_not_lost_when_not_composing() {
    let mut rig = Rig::unix();
    rig.type_all(&[K_N, K_ESCAPE]); // after cancel the session is still open, but with no composition
    assert!(!rig.ctl.composing());

    rig.gw.restart();
    assert!(rig.ctl.key(K_I), "session ID expired: forgotten, reopened and retried, the letter is not handed to the application");
    assert_eq!(rig.ctl.view().preedit, "i");
    assert_eq!(rig.gw.calls("OpenSession"), 1);
    assert_eq!(rig.gw.calls("PinyinKey"), 2, "the new Gateway receives two: the first is rejected because the session expired, the second is the retry");
}

#[test]
fn gateway_down_while_composing_hands_keys_back_then_works_when_it_is_back() {
    let mut rig = Rig::tcp();
    rig.type_all(&[K_N, K_I]);
    rig.gw.stop();

    assert!(!rig.ctl.key(K_H), "cannot connect: key handed back to the application");
    assert!(!rig.ctl.composing());
    assert!(
        rig.host.all_logs().contains("PinyinKey failed with gRPC status"),
        "a transport failure logs only the method name and status code: {}",
        rig.host.all_logs()
    );

    rig.gw.restart();
    assert!(rig.ctl.key(K_N), "the frontend does not need restarting once the Gateway is back");
    assert_eq!(rig.ctl.view().preedit, "n");
}

#[test]
fn a_gateway_that_is_not_up_yet_does_not_fail_at_creation() {
    let port = free_port();
    let address = GatewayAddress::Tcp(format!("127.0.0.1:{port}").parse().unwrap());
    let host = Rc::new(RecordingHost::default());
    let ctl = PinyinController::new(client_for(&address, "test"), host.clone());

    assert!(!ctl.key(K_N), "no Gateway: key handed back to the application, no panic");
    assert!(host.all_logs().contains("failed with gRPC status"));

    let mut gw = FakeGateway::start_tcp(port);
    assert!(ctl.key(K_N), "the same frontend works directly once the Gateway is up");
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

    assert!(ctl.key(K_N), "first start a composition normally");
    gw.state.lock().unwrap().key_delay = Duration::from_secs(3);

    let started = Instant::now();
    assert!(!ctl.key(K_I), "timeout: key handed back to the application");
    let waited = started.elapsed();
    assert!(waited < Duration::from_millis(1500), "the main thread waits at most one timeout: {waited:?}");
    assert!(host.all_logs().contains("PinyinKey failed with gRPC status 4"), "DEADLINE_EXCEEDED is 4: {}", host.all_logs());
    assert!(!ctl.composing());
}

// ---------------------------------------------------------------------------
// Both transports run the same flow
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
