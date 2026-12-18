//! Proxy behavior tests: a real `Server` plus a fake Gateway on real tonic, with a wire-protocol client playing the DLL. Transport is loopback TCP (for the named pipe part see `winpipe.rs`).
//! Each test matches one scenario listed in the README's "Build and test" section.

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

    // Digit 1: commit first, then clear preedit and candidates.
    let (effects, eaten) = c.key(digit(1));
    assert!(eaten);
    assert_eq!(effects, vec![FromProxy::Commit("你".into()), FromProxy::Render(RenderState::default())]);
    assert_eq!(h.gateway.session_count(), 1, "one Gateway session per connection");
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
    c.type_keys(&[K_H, K_A, K_O]); // only 5 candidates; there is no 9th
    let before = h.gateway.calls("PinyinSelect");
    let (effects, eaten) = c.key(digit(9));
    assert!(eaten, "the digit is swallowed");
    assert!(effects.is_empty(), "no effects at all: {effects:?}");
    assert_eq!(h.gateway.calls("PinyinSelect"), before, "no request is sent");
    // composition unchanged: space still commits the first candidate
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
    // a row beyond the current page does nothing
    c.type_keys(&[K_N, K_I]);
    let (effects, _) = c.request(&ToProxy::PickRow(7));
    assert!(commits(&effects).is_empty());
}

#[test]
fn releases_and_modifier_chords_are_handed_back_without_a_request() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N]); // same while composing
    let before = h.gateway.calls("PinyinKey");
    for mods in [MOD_CTRL, MOD_ALT, MOD_SUPER, MOD_SHIFT, MOD_SHIFT | MOD_CTRL] {
        let (effects, eaten) = c.request(&ToProxy::Key { keysym: K_I, mods, release: false, probe: false });
        assert!(!eaten, "mods {mods:#x} must be handed back");
        assert!(effects.is_empty());
    }
    let (_, eaten) = c.request(&ToProxy::Key { keysym: K_I, mods: 0, release: true, probe: false });
    assert!(!eaten, "key-up events go back to the application");
    assert_eq!(h.gateway.calls("PinyinKey"), before, "none of these keys are sent to the Gateway");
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
    assert_eq!(h.gateway.calls("OpenSession"), 0, "no session is opened before composition starts");
}

#[test]
fn a_probe_answers_without_changing_anything() {
    let h = Harness::start();
    let mut c = h.connect();
    // not composing: only letters are eaten
    assert!(c.probe(K_N, 0));
    assert!(!c.probe(K_SPACE, 0));
    assert!(!c.probe(digit(1), 0));
    // not with modifiers, and not on key-up
    for mods in [MOD_CTRL, MOD_ALT, MOD_SUPER, MOD_SHIFT] {
        assert!(!c.probe(K_N, mods));
    }
    assert_eq!(h.gateway.calls("PinyinKey"), 0, "probing does not touch the Gateway");
    assert_eq!(h.gateway.calls("OpenSession"), 0);
    // composing: any key with a virtual key counts as eaten; keys without one do not
    c.type_keys(&[K_N, K_I]);
    assert!(c.probe(K_SPACE, 0));
    assert!(c.probe(digit(1), 0));
    assert!(c.probe(K_PAGE_DOWN, 0));
    assert!(!c.probe(K_F1, 0));
    // state is unchanged after probing: space still commits the first candidate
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
    assert_eq!(last_render(&effects), RenderState::default(), "focus out discards the preedit");
    assert_eq!(h.gateway.calls("PinyinReset"), 1);
    assert_eq!(h.gateway.calls("CloseSession"), 1);
    assert_eq!(h.gateway.session_count(), 0);
    // focus in does nothing; typing again opens a new session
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
    assert_eq!(h.gateway.session_count(), 1, "the session is kept");
    assert_eq!(h.gateway.calls("OpenSession"), 1);
    // reset without a composition sends no request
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
    } // connection dropped without Bye
    assert!(wait_for(5, || h.gateway.session_count() == 0), "the session is closed after disconnect");
    assert_eq!(h.gateway.calls("PinyinReset"), 1, "disconnect while composing: Reset first");
    assert_eq!(h.gateway.calls("CloseSession"), 1);
}

#[test]
fn bye_closes_the_connection_and_the_session() {
    let h = Harness::start();
    let mut c = h.connect();
    c.type_keys(&[K_N]);
    c.send(&ToProxy::Bye);
    assert!(c.try_recv().is_none(), "the proxy closes the connection");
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
    assert!(!eaten, "transport failure: the key goes back to the application");
    assert_eq!(last_render(&effects), RenderState::default(), "the local composition is discarded");
    // the Gateway comes back (fresh, all sessions gone): the first letter starts a new composition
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
    assert!(eaten, "input continues after recovery");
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
    assert_eq!(last_render(&effects).preedit, "h", "the old ni is gone; only the newly typed letter remains");
}

#[test]
fn protocol_errors_close_only_that_connection() {
    let h = Harness::start();
    let mut good = h.connect();
    good.type_keys(&[K_N]);

    // wrong version
    let mut bad = Client::open(h.proxy);
    bad.send(&ToProxy::Hello { version: PROTOCOL_VERSION + 1, instance: 1, pid: 1 });
    assert!(bad.try_recv().is_none());
    // unknown message type
    let mut bad = Client::open(h.proxy);
    bad.send_raw(&[1, 0, 0, 0, 0x7f]);
    assert!(bad.try_recv().is_none());
    // wrong direction: a proxy message sent from the DLL side
    let mut bad = h.connect();
    bad.send(&ToProxy::Bye); // first confirm this connection works, then send KeyReply as raw bytes
    let mut bad = h.connect();
    bad.send_raw(&FromProxy::KeyReply { eaten: true }.encode());
    assert!(bad.try_recv().is_none());
    // oversized frame length
    let mut bad = Client::open(h.proxy);
    bad.send_raw(&[0xff, 0xff, 0xff, 0x7f, 1]);
    assert!(bad.try_recv().is_none());

    // the other connection is unaffected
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
