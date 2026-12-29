//! The engine end to end: the fake Gateway of `frontends/core` over loopback TCP (the transport the Mac uses), a real `Client` and session,
//! the real key routing; only the IMK surface and the main queue are test doubles.

mod common;

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use common::core_common::FakeGateway;
use common::{RecordingSurface, TestDispatcher};
use pinshuo_frontend_core::{Client, Connection};
use pinshuo_mini_macos_logic::engine::{Engine, LogFn, CALL_TIMEOUT};
use pinshuo_mini_macos_logic::keys::{flags, key_code, MacKey};
use pinshuo_mini_macos_logic::main_thread::MainThread;

struct Rig {
    gw: FakeGateway,
    surface: Rc<RecordingSurface>,
    engine: Engine,
}

fn rig() -> Rig {
    let gw = FakeGateway::start_tcp(0);
    let client = Rc::new(Client::new(Connection::new(&gw.address).unwrap(), CALL_TIMEOUT, "macos"));
    let surface = Rc::new(RecordingSurface::default());
    let log: LogFn = Arc::new(|_, _| {});
    let engine = Engine::new(&client, surface.clone(), MainThread::new(TestDispatcher::new()), log);
    Rig { gw, surface, engine }
}

fn text_key(c: char) -> MacKey {
    MacKey::new(0, &c.to_string(), 0)
}

fn type_word(r: &Rig, word: &str) {
    for c in word.chars() {
        assert!(r.engine.key_down(&text_key(c)), "{c} not consumed");
    }
}

fn marked(r: &Rig) -> Option<String> {
    r.surface.marked.borrow().as_ref().map(|(t, _)| t.clone())
}

fn shown(r: &Rig) -> Vec<String> {
    r.surface.candidates.borrow().as_ref().map(|c| c.texts.clone()).unwrap_or_default()
}

#[test]
fn typing_shows_marked_text_and_candidates_then_space_commits() {
    let r = rig();
    type_word(&r, "ni");
    assert_eq!(marked(&r).as_deref(), Some("ni"));
    assert_eq!(shown(&r).first().map(String::as_str), Some("你"));
    assert_eq!(r.engine.candidate_texts(), shown(&r));
    assert!(r.engine.key_down(&MacKey::new(key_code::SPACE, " ", 0)));
    assert_eq!(*r.surface.inserted.borrow(), vec!["你".to_string()]);
    assert_eq!(marked(&r), None);
    assert!(shown(&r).is_empty());
    assert!(!r.engine.composing());
}

#[test]
fn digit_selects_the_row_and_click_selects_by_text() {
    let r = rig();
    type_word(&r, "ni");
    assert!(r.engine.key_down(&text_key('2')));
    assert_eq!(*r.surface.inserted.borrow(), vec!["尼".to_string()]);
    type_word(&r, "hao");
    assert!(!r.engine.pick_text("不在这页"));
    assert!(r.engine.pick_text("号"));
    assert_eq!(r.surface.inserted.borrow().last().map(String::as_str), Some("号"));
}

#[test]
fn keys_for_the_app_send_nothing() {
    let r = rig();
    assert!(!r.engine.key_down(&MacKey::new(0, "n", flags::COMMAND)));
    assert!(!r.engine.key_down(&MacKey::new(0, "N", flags::SHIFT)));
    assert!(!r.engine.key_down(&MacKey::new(0, "N", flags::CAPS_LOCK)));
    assert!(!r.engine.key_down(&text_key('1')), "a digit with no composition goes to the app");
    assert!(r.gw.state.lock().unwrap().keys_received.is_empty());
}

#[test]
fn gateway_down_hands_keys_to_the_app_without_hanging() {
    let Rig { gw, surface, engine } = rig();
    let mut gw = gw;
    gw.stop();
    let started = std::time::Instant::now();
    assert!(!engine.key_down(&text_key('n')), "the letter goes to the app");
    assert!(started.elapsed() < Duration::from_secs(3), "bounded by the connect and call deadlines");
    assert!(surface.marked.borrow().is_none());
}

#[test]
fn commit_composition_and_deactivate_drop_the_composition() {
    let r = rig();
    type_word(&r, "ni");
    r.engine.commit_composition();
    assert_eq!(marked(&r), None);
    assert!(shown(&r).is_empty());
    type_word(&r, "ni");
    r.engine.deactivate();
    assert_eq!(marked(&r), None);
    assert!(r.surface.inserted.borrow().is_empty(), "the pinyin letters are not inserted");
    assert!(r.gw.state.lock().unwrap().sessions.is_empty(), "the session is closed");
}
