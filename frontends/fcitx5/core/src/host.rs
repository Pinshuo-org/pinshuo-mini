//! 壳的回调表(`PinshuoHost`)在 Rust 一侧的包装:`ShellHost` 实现核心要求的 `UiHost` 和 `PinyinHost`。
//!
//! 生命周期的两条规矩(决定了插件卸载时不崩溃):
//! 1. 壳的函数指针住在壳的 .so 里,.so 会被 fcitx5 卸载。所以核心对壳的**每一次**调用都先过 [`Gate`]:
//!    `close` 之后一律不再调用;正在调用中的(其他线程里的 `poster_post`)由 `close` 等它们返回。
//! 2. 后台线程只通过 [`PosterHandle`] 回主线程。它持有的壳对象用 `poster_free` 释放,同样过 `Gate`:
//!    插件关闭之后释放被跳过(壳对象泄漏一个很小的结构,换来不调用已卸载的代码)。
//!
//! 当前的同步控制器不调用定时器和投递器;它们按 `UiHost` 的约定实现,给将来的事件流或后台任务用。

use std::cell::{Cell, OnceCell};
use std::ffi::{c_char, c_int, c_void, CString};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use pinshuo_frontend_core::host::{MainPoster, PinyinHost, TimerHandle, UiHost};
use pinshuo_frontend_core::PinyinView;

/// 要在主线程上运行的任务。壳拿到后恰好释放一次;运行可有可无,最多一次。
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

/// 等进行中的调用返回的上限。到了就放弃等待并在 stderr 说一声(只有固定文字)。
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
    /// 进入:已关闭返回 `None`。守卫在调用期间持有。
    pub fn enter(&self) -> Option<GateGuard<'_>> {
        let mut state = lock(&self.state);
        if state.closed {
            return None;
        }
        state.active += 1;
        Some(GateGuard(self))
    }

    /// 关闭并等进行中的调用都返回。返回是否在期限内等完。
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
// 插件共享部分
// ---------------------------------------------------------------------------

pub struct PluginShared {
    pub ops: PinshuoHost,
    pub gate: Gate,
}

impl PluginShared {
    pub fn new(ops: PinshuoHost) -> Arc<Self> {
        Arc::new(Self { ops, gate: Gate::default() })
    }

    /// 写壳的日志。插件已关闭时退到 stderr。
    pub fn log(&self, level: c_int, message: &str) {
        let text = c_string(message);
        if let Some(_guard) = self.gate.enter() {
            // SAFETY: 回调表由壳提供,插件未关闭时它指向的代码还在。
            unsafe { (self.ops.log)(level, text.as_ptr()) };
        } else {
            crate::stderr_line(&format!("pinshuo-mini: {message}"));
        }
    }
}

/// 去掉 NUL 后转成 C 字符串(预编辑等来自 Gateway 的文字理论上不含 NUL,但不能因此 panic)。
pub fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// 回主线程
// ---------------------------------------------------------------------------

/// 壳的投递器。可以在任意线程上使用(`poster_post`、`poster_free` 本身线程安全,壳保证)。
pub struct PosterHandle {
    plugin: Arc<PluginShared>,
    raw: *mut c_void,
}

// SAFETY: 壳约定 poster_post/poster_free 可在任意线程调用(见头文件);裸指针只在这两个调用里用。
unsafe impl Send for PosterHandle {}
unsafe impl Sync for PosterHandle {}

impl PosterHandle {
    fn post(&self, f: Box<dyn FnOnce() + Send>) {
        // 插件关闭后丢弃任务;关闭时 close() 会等这里的调用返回。
        let Some(_guard) = self.plugin.gate.enter() else {
            return;
        };
        let task = PinshuoTask::new(f);
        // SAFETY: raw 来自 poster_new;task 的所有权交给壳。
        unsafe { (self.plugin.ops.poster_post)(self.raw, task) };
    }
}

impl Drop for PosterHandle {
    fn drop(&mut self) {
        if self.raw.is_null() {
            return;
        }
        if let Some(_guard) = self.plugin.gate.enter() {
            // SAFETY: raw 来自 poster_new,只释放一次。
            unsafe { (self.plugin.ops.poster_free)(self.raw) };
        }
    }
}

// ---------------------------------------------------------------------------
// ShellHost
// ---------------------------------------------------------------------------

/// 一个输入上下文的壳适配。
pub struct ShellHost {
    plugin: Arc<PluginShared>,
    ic: *mut c_void,
    poster: OnceCell<MainPoster>,
    /// 输入上下文正在销毁:不再画(壳里的输入上下文已经半拆,此时刷新界面没有意义)。
    detached: Cell<bool>,
}

impl ShellHost {
    pub fn new(plugin: Arc<PluginShared>, ic: *mut c_void) -> Rc<Self> {
        Rc::new(Self { plugin, ic, poster: OnceCell::new(), detached: Cell::new(false) })
    }

    /// 之后的 `render` 什么也不做。输入上下文销毁前调用。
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
        // SAFETY: view 指向的字符串在调用期间有效。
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

/// 核心的光标是预编辑里的字节偏移,壳也按字节用。落在字符中间或超出长度时不设置光标(-1)。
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
        // 至少 1 微秒:0 会让壳把精度参数之外的东西也当成"立刻"。
        let micros = u64::try_from(delay.as_micros()).unwrap_or(u64::MAX).max(1);
        // SAFETY: task 的所有权交给壳(运行或释放)。
        let timer = unsafe { (self.plugin.ops.start_timer)(self.ic, micros, task) };
        if timer.is_null() {
            return TimerHandle::inert();
        }
        let plugin = self.plugin.clone();
        TimerHandle::new(move || {
            if let Some(_guard) = plugin.gate.enter() {
                // SAFETY: timer 来自 start_timer,只销毁一次。
                unsafe { (plugin.ops.cancel_timer)(timer) };
            }
        })
    }

    fn main_thread_poster(&self) -> MainPoster {
        self.poster
            .get_or_init(|| {
                let raw = match self.plugin.gate.enter() {
                    // SAFETY: 在主线程上创建(输入上下文的弱引用只能在主线程上取)。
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
        // SAFETY: 字符串在调用期间有效。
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
        // close 返回时,进行中的调用必须已经完成。
        assert!(finished.load(Ordering::SeqCst), "close() returned while a call was still running");
        worker.join().unwrap();
    }

    #[test]
    fn the_cursor_is_a_byte_offset_inside_the_preedit() {
        assert_eq!(cursor_for("ni", 0), 0);
        assert_eq!(cursor_for("ni", 2), 2);
        assert_eq!(cursor_for("ni", 3), -1, "超出长度不设置光标");
        assert_eq!(cursor_for("aé", 2), -1, "落在多字节字符中间不设置光标");
        assert_eq!(cursor_for("aé", 3), 3);
    }
}
