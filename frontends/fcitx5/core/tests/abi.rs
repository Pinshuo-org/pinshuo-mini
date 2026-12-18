//! Tests that go through the C ABI against the in-process fake Gateway (`frontends/core/tests/common`: a real tonic server on a real Unix socket).
//!
//! Rust functions stand in for the shell here: they record what the core drew, what it committed and what it logged. This way the parts outside fcitx5 (address parsing, connection,
//! controller, modifier checks, session open and close, failure handling) can be tested on machines without fcitx5. The translation of the shell to fcitx5 is covered by the integration tests in the container (tests/*.cpp).

#[path = "../../../core/tests/common/mod.rs"]
#[allow(dead_code)]
mod common;

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::Mutex;

use common::FakeGateway;
use pinshuo_mini_fcitx5_core::host::{PinshuoHost, PinshuoTask, PinshuoView};
use pinshuo_mini_fcitx5_core::*;

// ---- Fake shell: callbacks that record the core's calls ----

#[derive(Default)]
struct Shell {
    /// Each draw: `None` means clear, `Some((preedit, cursor, candidates, highlight))`.
    renders: Vec<Option<(String, i32, Vec<String>, i32)>>,
    commits: Vec<String>,
    logs: Vec<String>,
}

thread_local! {
    static SHELL: RefCell<Shell> = RefCell::new(Shell::default());
}

fn text(ptr: *const c_char) -> String {
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
}

unsafe extern "C" fn render(_ic: *mut c_void, view: *const PinshuoView) {
    let view = unsafe { &*view };
    let entry = (view.show != 0).then(|| {
        let candidates = (0..view.n_candidates as usize).map(|i| text(unsafe { *view.candidates.add(i) })).collect();
        (text(view.preedit), view.cursor, candidates, view.highlight)
    });
    SHELL.with(|s| s.borrow_mut().renders.push(entry));
}
unsafe extern "C" fn commit(_ic: *mut c_void, t: *const c_char) {
    SHELL.with(|s| s.borrow_mut().commits.push(text(t)));
}
unsafe extern "C" fn start_timer(_: *mut c_void, _: u64, task: *mut PinshuoTask) -> *mut c_void {
    unsafe { pinshuo_task_free(task) };
    std::ptr::null_mut()
}
unsafe extern "C" fn cancel_timer(_: *mut c_void) {}
unsafe extern "C" fn poster_new(_: *mut c_void) -> *mut c_void {
    std::ptr::null_mut()
}
unsafe extern "C" fn poster_post(_: *mut c_void, task: *mut PinshuoTask) {
    unsafe { pinshuo_task_free(task) };
}
unsafe extern "C" fn poster_free(_: *mut c_void) {}
unsafe extern "C" fn log(_level: c_int, msg: *const c_char) {
    SHELL.with(|s| s.borrow_mut().logs.push(text(msg)));
}

const HOST: PinshuoHost = PinshuoHost { render, commit, start_timer, cancel_timer, poster_new, poster_post, poster_free, log };

// ---- Environment: the address comes from an environment variable, which the tests change serially ----

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn with_env<T>(gateway: Option<&str>, f: impl FnOnce() -> T) -> T {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let empty = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", empty.path());
    std::env::remove_var("XDG_RUNTIME_DIR");
    match gateway {
        Some(value) => std::env::set_var("PINSHUO_MINI_GATEWAY", value),
        None => std::env::remove_var("PINSHUO_MINI_GATEWAY"),
    }
    f()
}

fn open(gateway: &FakeGateway) -> *mut PinshuoMini {
    let mini = with_env(Some(&gateway.address.to_string()), || {
        let mut err = [0 as c_char; 256];
        unsafe { pinshuo_mini_new(&HOST, err.as_mut_ptr(), err.len()) }
    });
    assert!(!mini.is_null());
    mini
}

fn key(ic: *mut PinshuoIc, name: u32) -> bool {
    unsafe { pinshuo_ic_key(ic, name, 0, 0) != 0 }
}

fn shell<T>(f: impl FnOnce(&Shell) -> T) -> T {
    SHELL.with(|s| f(&s.borrow()))
}

fn reset_shell() {
    SHELL.with(|s| *s.borrow_mut() = Shell::default());
}

fn last_render() -> Option<(String, i32, Vec<String>, i32)> {
    shell(|s| s.renders.last().cloned().expect("at least one render"))
}

const PAGE1: [&str; 5] = ["你", "尼", "妮", "泥", "倪"];

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

struct Fixture {
    gateway: FakeGateway,
    mini: *mut PinshuoMini,
    ic: *mut PinshuoIc,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        reset_shell();
        let dir = tempfile::tempdir().unwrap();
        let gateway = FakeGateway::start_unix(&common::socket_path(&dir));
        let mini = open(&gateway);
        let ic = unsafe { pinshuo_ic_new(mini, std::ptr::null_mut()) };
        assert!(!ic.is_null());
        Self { gateway, mini, ic, _dir: dir }
    }

    fn type_ni(&self) {
        assert!(key(self.ic, common::K_N));
        assert!(key(self.ic, common::K_I));
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe {
            pinshuo_ic_free(self.ic);
            pinshuo_mini_close(self.mini);
            pinshuo_mini_free(self.mini);
        }
    }
}

// ---- Address ----

fn new_error(gateway: Option<&str>) -> String {
    let mut err = [0 as c_char; 512];
    let mini = with_env(gateway, || unsafe { pinshuo_mini_new(&HOST, err.as_mut_ptr(), err.len()) });
    assert!(mini.is_null(), "cannot create without a usable address");
    text(err.as_ptr())
}

#[test]
fn a_missing_address_is_refused_with_the_names_of_the_ways_to_set_it() {
    let message = new_error(None);
    assert!(message.contains("PINSHUO_MINI_GATEWAY"), "{message}");
    assert!(message.contains("XDG_RUNTIME_DIR"), "{message}");
}

#[test]
fn an_invalid_address_is_refused_and_never_replaced_by_a_default() {
    let message = new_error(Some("localhost:50051"));
    assert!(message.contains("PINSHUO_MINI_GATEWAY"), "{message}");
}

#[test]
fn a_null_host_is_refused_without_crashing() {
    let mut err = [0 as c_char; 64];
    let mini = unsafe { pinshuo_mini_new(std::ptr::null(), err.as_mut_ptr(), err.len()) };
    assert!(mini.is_null());
    assert!(!text(err.as_ptr()).is_empty());
}

#[test]
fn a_gateway_that_is_not_up_does_not_stop_the_plugin_from_being_created() {
    reset_shell();
    let dir = tempfile::tempdir().unwrap();
    let address = format!("unix:{}", dir.path().join("nobody-listens.sock").display());
    let mini = with_env(Some(&address), || {
        let mut err = [0 as c_char; 64];
        unsafe { pinshuo_mini_new(&HOST, err.as_mut_ptr(), err.len()) }
    });
    assert!(!mini.is_null());
    let mut out = [0 as c_char; 256];
    assert_eq!(unsafe { pinshuo_mini_capabilities(mini, out.as_mut_ptr(), out.len()) }, 0);
    assert!(!text(out.as_ptr()).is_empty(), "a failure writes one line of explanation");
    let ic = unsafe { pinshuo_ic_new(mini, std::ptr::null_mut()) };
    assert!(!key(ic, common::K_N), "Gateway not running: letter keys go back to the application");
    unsafe {
        pinshuo_ic_free(ic);
        pinshuo_mini_free(mini);
    }
    assert_eq!(panic_count(), 0);
}

// ---- Input ----

#[test]
fn capabilities_are_read_from_the_gateway() {
    let f = Fixture::new();
    let mut out = [0 as c_char; 256];
    assert_eq!(unsafe { pinshuo_mini_capabilities(f.mini, out.as_mut_ptr(), out.len()) }, 1);
    assert!(text(out.as_ptr()).starts_with("pinyin=usable"), "{}", text(out.as_ptr()));
    assert_eq!(f.gateway.calls("GetCapabilities"), 1);
}

#[test]
fn typing_ni_shows_the_first_page_and_a_digit_commits() {
    let f = Fixture::new();
    assert!(key(f.ic, common::K_N));
    assert_eq!(last_render().unwrap().0, "n", "the first letter starts a composition");
    assert!(key(f.ic, common::K_I));
    let (preedit, cursor, candidates, highlight) = last_render().expect("composing view");
    assert_eq!(preedit, "ni");
    assert_eq!(cursor, 2, "the cursor in the preedit is a byte offset");
    assert_eq!(candidates, strings(&PAGE1));
    assert_eq!(highlight, 0);
    assert!(key(f.ic, common::digit(1)));
    assert_eq!(shell(|s| s.commits.clone()), strings(&["你"]));
    assert_eq!(last_render(), None, "after commit, the preedit and candidates are cleared");
    assert!(!key(f.ic, common::digit(1)), "with no composition, digits go back to the application");
    assert_eq!(f.gateway.calls("OpenSession"), 1);
    assert_eq!(f.gateway.calls("PinyinKey"), 2, "digits with no composition sent no request");
    assert_eq!(f.gateway.calls("PinyinSelect"), 1);
}

#[test]
fn space_commits_page_down_moves_on_and_a_digit_picks_from_the_second_page() {
    let f = Fixture::new();
    f.type_ni();
    assert!(key(f.ic, common::K_PAGE_DOWN));
    assert_eq!(last_render().unwrap().2, strings(&["拟", "腻", "逆", "匿", "溺"]));
    assert!(key(f.ic, common::digit(2)));
    assert_eq!(shell(|s| s.commits.clone()), strings(&["腻"]));
    f.type_ni();
    assert!(key(f.ic, common::K_SPACE));
    assert_eq!(shell(|s| s.commits.clone()), strings(&["腻", "你"]));
}

#[test]
fn escape_cancels_without_committing_and_backspace_shortens() {
    let f = Fixture::new();
    f.type_ni();
    assert!(key(f.ic, common::K_BACKSPACE));
    assert_eq!(last_render().unwrap().0, "n");
    f.type_ni();
    assert!(key(f.ic, common::K_ESCAPE));
    assert_eq!(last_render(), None);
    assert!(shell(|s| s.commits.is_empty()));
}

#[test]
fn clicking_a_row_selects_by_the_in_page_index() {
    let f = Fixture::new();
    f.type_ni();
    unsafe { pinshuo_ic_pick(f.ic, 2) };
    assert_eq!(shell(|s| s.commits.clone()), strings(&["妮"]));
    unsafe { pinshuo_ic_pick(f.ic, -1) }; // a negative row number is ignored, no panic
    assert_eq!(panic_count(), 0);
}

#[test]
fn releases_and_modified_keys_go_back_to_the_application_and_send_nothing() {
    let f = Fixture::new();
    const SHIFT: u32 = 1;
    const CTRL: u32 = 4;
    const ALT: u32 = 8;
    const SUPER: u32 = 64;
    for states in [SHIFT, CTRL, ALT, SUPER, CTRL | SHIFT] {
        assert_eq!(unsafe { pinshuo_ic_key(f.ic, common::K_N, states, 0) }, 0, "states {states:#x}");
    }
    assert_eq!(unsafe { pinshuo_ic_key(f.ic, common::K_N, 0, 1) }, 0, "release event");
    assert_eq!(f.gateway.calls("OpenSession"), 0);
    assert_eq!(f.gateway.calls("PinyinKey"), 0);
    // CapsLock (2) and NumLock (16) do not count as modifiers.
    assert_eq!(unsafe { pinshuo_ic_key(f.ic, common::K_N, 2 | 16, 0) }, 1);
    // a Ctrl key during a composition also goes back to the application, and the composition is unaffected.
    assert_eq!(unsafe { pinshuo_ic_key(f.ic, common::K_N, CTRL, 0) }, 0);
    assert_eq!(last_render().unwrap().0, "n");
}

#[test]
fn keys_without_a_composition_go_back_except_letters() {
    let f = Fixture::new();
    for sym in [common::digit(1), common::K_SPACE, common::K_RETURN, common::K_ESCAPE, common::K_BACKSPACE, 0xffbe /* F1 */] {
        assert!(!key(f.ic, sym), "{sym:#x}");
    }
    assert_eq!(f.gateway.calls("PinyinKey"), 0);
}

// ---- Lifecycle ----

#[test]
fn releasing_resets_then_closes_the_session_and_typing_opens_a_new_one() {
    let f = Fixture::new();
    f.type_ni();
    unsafe { pinshuo_ic_release(f.ic) };
    assert_eq!(last_render(), None, "focus loss clears the display");
    assert_eq!((f.gateway.calls("PinyinReset"), f.gateway.calls("CloseSession")), (1, 1));
    assert_eq!(f.gateway.session_count(), 0);
    assert!(key(f.ic, common::K_N));
    assert_eq!(f.gateway.calls("OpenSession"), 2);
}

#[test]
fn an_application_reset_clears_the_composition_and_keeps_the_session() {
    let f = Fixture::new();
    f.type_ni();
    unsafe { pinshuo_ic_reset(f.ic) };
    assert_eq!(last_render(), None);
    assert_eq!(f.gateway.calls("PinyinReset"), 1);
    assert_eq!(f.gateway.calls("CloseSession"), 0);
    assert_eq!(f.gateway.session_count(), 1);
}

#[test]
fn freeing_a_composing_context_resets_and_closes_but_draws_nothing_more() {
    let mut f = Fixture::new();
    f.type_ni();
    let renders = shell(|s| s.renders.len());
    unsafe { pinshuo_ic_free(f.ic) };
    f.ic = unsafe { pinshuo_ic_new(f.mini, std::ptr::null_mut()) }; // give Drop something to release
    assert_eq!(shell(|s| s.renders.len()), renders, "a destroyed input context no longer refreshes the UI");
    assert_eq!((f.gateway.calls("PinyinReset"), f.gateway.calls("CloseSession")), (1, 1));
}

#[test]
fn two_contexts_have_their_own_sessions() {
    let f = Fixture::new();
    let other = unsafe { pinshuo_ic_new(f.mini, std::ptr::null_mut()) };
    f.type_ni();
    assert!(key(other, common::K_H));
    assert_eq!(f.gateway.session_count(), 2);
    unsafe { pinshuo_ic_free(other) };
    assert_eq!(f.gateway.session_count(), 1);
}

// ---- Failure ----

#[test]
fn a_gateway_that_goes_away_drops_the_composition_and_the_next_start_reconnects() {
    let mut f = Fixture::new();
    f.type_ni();
    f.gateway.stop();
    assert!(!key(f.ic, common::K_H), "Gateway disconnected: key goes back to the application");
    assert_eq!(last_render(), None, "composition is discarded");
    f.gateway.restart();
    assert!(key(f.ic, common::K_N), "after the Gateway comes back, the first letter starts a new composition");
    assert_eq!(last_render().unwrap().0, "n");
    assert_eq!(panic_count(), 0);
}

#[test]
fn a_lost_composition_clears_the_stale_preedit_first() {
    let f = Fixture::new();
    f.type_ni();
    f.gateway.lose_compositions();
    assert!(key(f.ic, common::K_H));
    assert_eq!(last_render().unwrap().0, "h", "the old ni is gone, the new composition is h");
}

#[test]
fn logs_never_contain_what_was_typed_or_shown() {
    let mut f = Fixture::new();
    f.type_ni();
    assert!(key(f.ic, common::digit(1)));
    f.type_ni();
    f.gateway.stop();
    key(f.ic, common::K_H);
    f.gateway.restart();
    f.type_ni();
    f.gateway.lose_compositions();
    key(f.ic, common::K_H);
    unsafe { pinshuo_ic_release(f.ic) };
    let logs = shell(|s| s.logs.join("\n"));
    assert!(!logs.is_empty(), "there is a log on failure");
    for secret in ["ni", "hao", "你", "尼", "好", "拟"] {
        assert!(!logs.contains(secret), "the log contains {secret:?}: {logs}");
    }
}

#[test]
fn a_null_context_is_harmless() {
    let null = std::ptr::null_mut::<PinshuoIc>();
    unsafe {
        assert_eq!(pinshuo_ic_key(null, 0x6e, 0, 0), 0);
        pinshuo_ic_pick(null, 0);
        pinshuo_ic_reset(null);
        pinshuo_ic_release(null);
        pinshuo_ic_free(null);
        pinshuo_task_free(std::ptr::null_mut());
        pinshuo_task_run(std::ptr::null_mut());
    }
}
