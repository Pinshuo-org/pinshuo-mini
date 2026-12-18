//! Rust-side wrapper of the shell's callback table (`PinshuoHost`): `ShellHost` implements the `UiHost` and `PinyinHost` that the core requires.
//!
//! Two lifetime rules (they keep the plugin from crashing on unload):
//! 1. The shell's function pointers live in the shell's .so, which fcitx5 may unload. So **every** call the core makes into the shell first passes through [`Gate`]:
//!    after `close` nothing is called any more; calls already in progress (`poster_post` on other threads) are waited for by `close`.
//! 2. Background threads return to the main thread only through [`PosterHandle`]. The shell object it holds is released with `poster_free`, also through `Gate`:
//!    after the plugin is closed the release is skipped (the shell object leaks a very small structure, in exchange for never calling unloaded code).
//!
//! The current synchronous controller does not call timers or posters; they are implemented to the `UiHost` contract for future event streams or background tasks.

use std::cell::{Cell, OnceCell};
use std::ffi::{c_char, c_int, c_void, CString};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use pinshuo_frontend_core::host::{MainPoster, PinyinHost, TimerHandle, UiHost};
use pinshuo_frontend_core::PinyinView;

/// A task to run on the main thread. The shell releases it exactly once after receiving it; running is optional, at most once.
#[repr(C)]
pub struct PinshuoTask {
    pub(crate) run: Option<Box<dyn FnOnce()>>,
}

impl PinshuoTask {
    pub fn new(f: Box<dyn FnOnce()>) -> *mut PinshuoTask {
        Box::into_raw(Box::new(PinshuoTask { run: Some(f) }))
    }
}

#[repr(C)]
pub struct PinshuoView {
    pub show: c_int,
    pub preedit: *const c_char,
    pub cursor: c_int,
    pub n_candidates: u32,
    pub candidates: *const *const c_char,
    pub highlight: c_int,
    pub n_labels: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PinshuoHost {
    pub render: unsafe extern "C" fn(ic: *mut c_void, view: *const PinshuoView),
    pub commit: unsafe extern "C" fn(ic: *mut c_void, text: *const c_char),
    pub start_timer:
        unsafe extern "C" fn(ic: *mut c_void, delay_us: u64, task: *mut PinshuoTask) -> *mut c_void,
    pub cancel_timer: unsafe extern "C" fn(timer: *mut c_void),
    pub poster_new: unsafe extern "C" fn(ic: *mut c_void) -> *mut c_void,
    pub poster_post: unsafe extern "C" fn(poster: *mut c_void, task: *mut PinshuoTask),
    pub poster_free: unsafe extern "C" fn(poster: *mut c_void),
    pub log: unsafe extern "C" fn(level: c_int, msg: *const c_char),
}

// ---------------------------------------------------------------------------
// Gate
// ---------------------------------------------------------------------------

/// Upper limit for waiting on calls in progress to return. When it is reached, the wait is abandoned and this is noted on stderr (fixed text only).
const CLOSE_WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct GateState {
    closed: bool,
    active: usize,
}

#[derive(Default)]
pub struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

pub struct GateGuard<'a>(&'a Gate);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Gate {
    /// Enter: returns `None` if closed. The guard is held during the call.
    pub fn enter(&self) -> Option<GateGuard<'_>> {
        let mut state = lock(&self.state);
        if state.closed {
            return None;
        }
        state.active += 1;
        Some(GateGuard(self))
    }

    /// Closes, and waits for calls in progress to return. Returns whether all of them finished within the deadline.
    pub fn close(&self) -> bool {
        let deadline = Instant::now() + CLOSE_WAIT;
        let mut state = lock(&self.state);
        state.closed = true;
        while state.active > 0 {
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            state = self
                .changed
                .wait_timeout(state, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }
}

impl Drop for GateGuard<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.0.state);
        state.active -= 1;
        if state.active == 0 {
            self.0.changed.notify_all();
        }
    }
}

// ---------------------------------------------------------------------------
// Shared part of the plugin
// ---------------------------------------------------------------------------

pub struct PluginShared {
    pub ops: PinshuoHost,
    pub gate: Gate,
}

impl PluginShared {
    pub fn new(ops: PinshuoHost) -> Arc<Self> {
        Arc::new(Self { ops, gate: Gate::default() })
    }

    /// Writes to the shell's log. Falls back to stderr when the plugin is closed.
    pub fn log(&self, level: c_int, message: &str) {
        let text = c_string(message);
        if let Some(_guard) = self.gate.enter() {
            // SAFETY: the callback table is provided by the shell; while the plugin is not closed, the code it points to is still loaded.
            unsafe { (self.ops.log)(level, text.as_ptr()) };
        } else {
            crate::stderr_line(&format!("pinshuo-mini: {message}"));
        }
    }
}

/// Strips NUL and converts to a C string. Text such as the preedit that comes from the Gateway should not contain NUL in theory, but that must not cause a panic.
pub fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Return to the main thread
// ---------------------------------------------------------------------------

/// The shell's poster. It can be used on any thread (`poster_post` and `poster_free` are thread-safe themselves; the shell guarantees this).
pub struct PosterHandle {
    plugin: Arc<PluginShared>,
    raw: *mut c_void,
}

// SAFETY: the shell contract says poster_post/poster_free may be called on any thread (see the header); the raw pointer is used only in these two calls.
unsafe impl Send for PosterHandle {}
unsafe impl Sync for PosterHandle {}

impl PosterHandle {
    fn post(&self, f: Box<dyn FnOnce() + Send>) {
        // After the plugin is closed, the task is dropped; close() waits for the calls here to return.
        let Some(_guard) = self.plugin.gate.enter() else {
            return;
        };
        let task = PinshuoTask::new(f);
        // SAFETY: raw comes from poster_new; ownership of task passes to the shell.
        unsafe { (self.plugin.ops.poster_post)(self.raw, task) };
    }
}

impl Drop for PosterHandle {
    fn drop(&mut self) {
        if self.raw.is_null() {
            return;
        }
        if let Some(_guard) = self.plugin.gate.enter() {
            // SAFETY: raw comes from poster_new and is released only once.
            unsafe { (self.plugin.ops.poster_free)(self.raw) };
        }
    }
}

// ---------------------------------------------------------------------------
// ShellHost
// ---------------------------------------------------------------------------

/// The shell adapter for one input context.
pub struct ShellHost {
    plugin: Arc<PluginShared>,
    ic: *mut c_void,
    poster: OnceCell<MainPoster>,
    /// The input context is being destroyed: no more drawing (the input context in the shell is already half torn down, so refreshing the UI makes no sense).
    detached: Cell<bool>,
}

impl ShellHost {
    pub fn new(plugin: Arc<PluginShared>, ic: *mut c_void) -> Rc<Self> {
        Rc::new(Self { plugin, ic, poster: OnceCell::new(), detached: Cell::new(false) })
    }

    /// Later `render` calls do nothing. Called before the input context is destroyed.
    pub fn detach(&self) {
        self.detached.set(true);
    }

    fn call_render(&self, view: &PinshuoView) {
        if self.detached.get() {
            return;
        }
        let Some(_guard) = self.plugin.gate.enter() else {
            return;
        };
        // SAFETY: the strings view points to are valid during the call.
        unsafe { (self.plugin.ops.render)(self.ic, view) };
    }

    fn clear(&self) {
        let preedit = c_string("");
        let view = PinshuoView {
            show: 0,
            preedit: preedit.as_ptr(),
            cursor: -1,
            n_candidates: 0,
            candidates: std::ptr::null(),
            highlight: 0,
            n_labels: 0,
        };
        self.call_render(&view);
    }
}

/// The core's cursor is a byte offset in the preedit, and the shell also uses bytes. When it falls inside a character or past the end, no cursor is set (-1).
pub fn cursor_for(preedit: &str, byte_cursor: u32) -> c_int {
    let at = byte_cursor as usize;
    if at <= preedit.len() && preedit.is_char_boundary(at) {
        at as c_int
    } else {
        -1
    }
}

impl UiHost for ShellHost {
    fn start_timer(&self, delay: Duration, f: Box<dyn FnOnce()>) -> TimerHandle {
        let Some(_guard) = self.plugin.gate.enter() else {
            return TimerHandle::inert();
        };
        let task = PinshuoTask::new(f);
        // At least 1 microsecond: with 0, the shell would treat more than the precision argument as "immediate".
        let micros = u64::try_from(delay.as_micros()).unwrap_or(u64::MAX).max(1);
        // SAFETY: ownership of task passes to the shell (to run or release it).
        let timer = unsafe { (self.plugin.ops.start_timer)(self.ic, micros, task) };
        if timer.is_null() {
            return TimerHandle::inert();
        }
        let plugin = self.plugin.clone();
        TimerHandle::new(move || {
            if let Some(_guard) = plugin.gate.enter() {
                // SAFETY: timer comes from start_timer and is destroyed only once.
                unsafe { (plugin.ops.cancel_timer)(timer) };
            }
        })
    }

    fn main_thread_poster(&self) -> MainPoster {
        self.poster
            .get_or_init(|| {
                let raw = match self.plugin.gate.enter() {
                    // SAFETY: created on the main thread (a weak reference to the input context can only be taken on the main thread).
                    Some(_guard) => unsafe { (self.plugin.ops.poster_new)(self.ic) },
                    None => std::ptr::null_mut(),
                };
                let handle = Arc::new(PosterHandle { plugin: self.plugin.clone(), raw });
                Arc::new(move |f: Box<dyn FnOnce() + Send>| {
                    if !handle.raw.is_null() {
                        handle.post(f);
                    }
                })
            })
            .clone()
    }

    fn log_info(&self, message: &str) {
        self.plugin.log(0, message);
    }

    fn log_warn(&self, message: &str) {
        self.plugin.log(1, message);
    }
}

impl PinyinHost for ShellHost {
    fn render(&self, view: &PinyinView) {
        if !view.composing {
            self.clear();
            return;
        }
        let preedit = c_string(&view.preedit);
        let texts: Vec<CString> = view.page.texts.iter().map(|t| c_string(t)).collect();
        let pointers: Vec<*const c_char> = texts.iter().map(|t| t.as_ptr()).collect();
        let count = pointers.len();
        let c_view = PinshuoView {
            show: 1,
            preedit: preedit.as_ptr(),
            cursor: cursor_for(&view.preedit, view.cursor),
            n_candidates: count as u32,
            candidates: pointers.as_ptr(),
            highlight: (view.page.highlight_in_page as usize).min(count.saturating_sub(1)) as c_int,
            n_labels: count.min(9) as c_int,
        };
        self.call_render(&c_view);
    }

    fn commit(&self, text: &str) {
        let text = c_string(text);
        let Some(_guard) = self.plugin.gate.enter() else {
            return;
        };
        // SAFETY: the string is valid during the call.
        unsafe { (self.plugin.ops.commit)(self.ic, text.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_closed_gate_refuses_new_calls() {
        let gate = Gate::default();
        assert!(gate.enter().is_some());
        assert!(gate.close());
        assert!(gate.enter().is_none());
    }

    #[test]
    fn close_waits_for_a_call_in_progress() {
        let gate = Arc::new(Gate::default());
        let finished = Arc::new(AtomicBool::new(false));
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let worker = {
            let (gate, finished) = (gate.clone(), finished.clone());
            std::thread::spawn(move || {
                let guard = gate.enter().expect("open");
                entered_tx.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(200));
                finished.store(true, Ordering::SeqCst);
                drop(guard);
            })
        };
        entered_rx.recv().unwrap();
        assert!(gate.close());
        // When close returns, calls in progress must already have completed.
        assert!(finished.load(Ordering::SeqCst), "close() returned while a call was still running");
        worker.join().unwrap();
    }

    #[test]
    fn the_cursor_is_a_byte_offset_inside_the_preedit() {
        assert_eq!(cursor_for("ni", 0), 0);
        assert_eq!(cursor_for("ni", 2), 2);
        assert_eq!(cursor_for("ni", 3), -1, "past the end sets no cursor");
        assert_eq!(cursor_for("aé", 2), -1, "inside a multi-byte character sets no cursor");
        assert_eq!(cursor_for("aé", 3), 3);
    }
}
