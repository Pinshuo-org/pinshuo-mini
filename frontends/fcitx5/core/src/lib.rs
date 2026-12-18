//! Core of the Pinshuo mini fcitx5 frontend (Rust cdylib): passes `pinshuo-frontend-core` (the framework-independent core) through a hand-written C ABI to the thinnest C++ shell.
//! The ABI is in `include/pinshuo_mini_fcitx5.h`. The shell is in `../src` and only translates between fcitx5 objects and these calls; it has no business logic.
//!
//! Rules:
//! - **Panics do not cross the ABI**: every `extern "C"` entry point is wrapped by [`guarded`] with `catch_unwind`. On error it returns a default value and writes one line to stderr
//!   (only the function name, no input content), and increments [`panic_count`]. The package's panic strategy must be unwind (see Cargo.toml).
//! - **Main thread**: `PinshuoMini`, `PinshuoIc` and the `Rc`s inside them are used only on fcitx5's main thread (the core's controller is not `Send`).
//! - **Unload safety**: see `Gate` in `host.rs`. The library itself carries `-z nodelete` (see build.rs), so thread and thread-local destructors never run in unloaded code.

pub mod config;
pub mod host;
pub mod keys;

use std::ffi::{c_char, c_int, c_void};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use pinshuo_frontend_core::{Client, Connection, PinyinController, DEFAULT_CALL_TIMEOUT};

use host::{PinshuoHost, PinshuoTask, PluginShared, ShellHost};

/// The frontend_id for `OpenSession` (used only for the Gateway's logs and status display).
pub(crate) const FRONTEND_ID: &str = "fcitx5";

// ---------------------------------------------------------------------------
// Panic fallback
// ---------------------------------------------------------------------------

static PANICS: AtomicUsize = AtomicUsize::new(0);

/// Number of panics caught so far (for tests and diagnostics).
pub fn panic_count() -> usize {
    PANICS.load(Ordering::SeqCst)
}

pub(crate) fn stderr_line(text: &str) {
    use std::io::Write;
    // Not eprintln!: it panics when stderr is closed.
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// Runs `f`; returns `default` on panic.
fn guarded<T>(name: &str, default: T, f: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(_) => {
            PANICS.fetch_add(1, Ordering::SeqCst);
            stderr_line(&format!("pinshuo-mini: internal error (panic) in {name}"));
            default
        }
    }
}

/// Writes `text` into a C buffer (NUL-terminated; truncated at a character boundary if it does not fit).
fn write_c_buffer(out: *mut c_char, out_len: usize, text: &str) {
    if out.is_null() || out_len == 0 {
        return;
    }
    let mut end = text.len().min(out_len - 1);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    // SAFETY: the caller guarantees out is writable for out_len bytes; end < out_len.
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), out.cast::<u8>(), end);
        *out.add(end) = 0;
    }
}

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

/// `PinshuoMini` in the header: the connection to the Gateway (shared by all input contexts) plus the shell's callback table.
pub struct PinshuoMini {
    shared: Arc<PluginShared>,
    client: Rc<Client>,
}

/// # Safety
/// `host` points to a fully filled callback table; `err` is NULL or points to `err_len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_mini_new(
    host: *const PinshuoHost,
    err: *mut c_char,
    err_len: usize,
) -> *mut PinshuoMini {
    guarded("pinshuo_mini_new", std::ptr::null_mut(), || {
        if host.is_null() {
            write_c_buffer(err, err_len, "no host callbacks");
            return std::ptr::null_mut();
        }
        // A frontend with no address must report the error explicitly rather than run on some other address.
        let address = match config::load() {
            Ok(address) => address,
            Err(message) => {
                write_c_buffer(err, err_len, &message);
                return std::ptr::null_mut();
            }
        };
        let connection = match Connection::new(&address) {
            Ok(connection) => connection,
            Err(message) => {
                write_c_buffer(err, err_len, &message);
                return std::ptr::null_mut();
            }
        };
        // SAFETY: the caller guarantees host is valid; the callback table is copied by value.
        let ops = unsafe { *host };
        Box::into_raw(Box::new(PinshuoMini {
            shared: PluginShared::new(ops),
            client: Rc::new(Client::new(connection, DEFAULT_CALL_TIMEOUT, FRONTEND_ID)),
        }))
    })
}

/// # Safety
/// `mini` comes from `pinshuo_mini_new`; `out` is NULL or points to `out_len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_mini_capabilities(
    mini: *mut PinshuoMini,
    out: *mut c_char,
    out_len: usize,
) -> c_int {
    guarded("pinshuo_mini_capabilities", 0, || {
        // SAFETY: the caller guarantees the pointers are valid.
        let Some(mini) = (unsafe { mini.as_ref() }) else {
            return 0;
        };
        match mini.client.get_capabilities() {
            Ok(capabilities) => {
                let state = if capabilities.pinyin_usable { "usable" } else { "unusable" };
                let mut text = format!("pinyin={state} protocol={}", capabilities.protocol_version);
                if !capabilities.pinyin_detail.is_empty() {
                    text.push_str(&format!(" ({})", capabilities.pinyin_detail));
                }
                write_c_buffer(out, out_len, &text);
                1
            }
            Err(failure) => {
                write_c_buffer(out, out_len, &failure.detail);
                0
            }
        }
    })
}

/// # Safety
/// `mini` comes from `pinshuo_mini_new`.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_mini_close(mini: *mut PinshuoMini) {
    guarded("pinshuo_mini_close", (), || {
        // SAFETY: the caller guarantees the pointers are valid.
        let Some(mini) = (unsafe { mini.as_ref() }) else {
            return;
        };
        if !mini.shared.gate.close() {
            stderr_line("pinshuo-mini: plugin close timed out waiting for a main-thread post");
        }
    })
}

/// # Safety
/// `mini` comes from `pinshuo_mini_new` and is released only once.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_mini_free(mini: *mut PinshuoMini) {
    guarded("pinshuo_mini_free", (), || {
        if !mini.is_null() {
            // SAFETY: from Box::into_raw.
            drop(unsafe { Box::from_raw(mini) });
        }
    })
}

// ---------------------------------------------------------------------------
// Pinyin
// ---------------------------------------------------------------------------

/// `PinshuoIc` in the header: the pinyin controller for one input context, plus its shell adapter.
pub struct PinshuoIc {
    // Field order is destruction order: the controller is destroyed before the adapter it uses.
    controller: PinyinController,
    host: Rc<ShellHost>,
}

/// # Safety
/// `mini` is valid.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_new(mini: *mut PinshuoMini, ic_user: *mut c_void) -> *mut PinshuoIc {
    guarded("pinshuo_ic_new", std::ptr::null_mut(), || {
        // SAFETY: the caller guarantees mini is valid.
        let Some(mini) = (unsafe { mini.as_ref() }) else {
            return std::ptr::null_mut();
        };
        let host = ShellHost::new(mini.shared.clone(), ic_user);
        let controller = PinyinController::new(mini.client.clone(), host.clone());
        Box::into_raw(Box::new(PinshuoIc { controller, host }))
    })
}

/// # Safety
/// `ic` comes from `pinshuo_ic_new` and is released only once.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_free(ic: *mut PinshuoIc) {
    guarded("pinshuo_ic_free", (), || {
        if ic.is_null() {
            return;
        }
        // SAFETY: from Box::into_raw.
        let ic = unsafe { Box::from_raw(ic) };
        // Destroying the controller releases the session (PinyinReset first if a composition is still open), but does not refresh the input context that is already half torn down.
        ic.host.detach();
        drop(ic);
    })
}

/// # Safety
/// `ic` comes from `pinshuo_ic_new`.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_key(
    ic: *mut PinshuoIc,
    sym: u32,
    raw_states: u32,
    is_release: c_int,
) -> c_int {
    guarded("pinshuo_ic_key", 0, || {
        // SAFETY: the caller guarantees the pointers are valid.
        let Some(ic) = (unsafe { ic.as_ref() }) else {
            return 0;
        };
        if keys::blocks_pinyin(raw_states, is_release != 0) {
            return 0;
        }
        ic.controller.key(sym) as c_int
    })
}

/// # Safety
/// `ic` comes from `pinshuo_ic_new`.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_pick(ic: *mut PinshuoIc, row: c_int) {
    guarded("pinshuo_ic_pick", (), || {
        // SAFETY: the caller guarantees the pointers are valid.
        if let (Some(ic), Ok(row)) = (unsafe { ic.as_ref() }, u32::try_from(row)) {
            ic.controller.pick_row(row);
        }
    })
}

/// # Safety
/// `ic` comes from `pinshuo_ic_new`.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_reset(ic: *mut PinshuoIc) {
    guarded("pinshuo_ic_reset", (), || {
        // SAFETY: the caller guarantees the pointers are valid.
        if let Some(ic) = unsafe { ic.as_ref() } {
            ic.controller.reset_by_application();
        }
    })
}

/// # Safety
/// `ic` comes from `pinshuo_ic_new`.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_release(ic: *mut PinshuoIc) {
    guarded("pinshuo_ic_release", (), || {
        // SAFETY: the caller guarantees the pointers are valid.
        if let Some(ic) = unsafe { ic.as_ref() } {
            ic.controller.release();
        }
    })
}

// ---------------------------------------------------------------------------
// Task
// ---------------------------------------------------------------------------

/// # Safety
/// `task` is a task the core handed to the shell, and it has not been released yet.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_task_run(task: *mut PinshuoTask) {
    guarded("pinshuo_task_run", (), || {
        // SAFETY: the caller guarantees the pointers are valid.
        if let Some(task) = unsafe { task.as_mut() } {
            if let Some(run) = task.run.take() {
                run();
            }
        }
    })
}

/// # Safety
/// `task` is a task the core handed to the shell; it is released only once.
#[no_mangle]
pub unsafe extern "C" fn pinshuo_task_free(task: *mut PinshuoTask) {
    guarded("pinshuo_task_free", (), || {
        if !task.is_null() {
            // SAFETY: from Box::into_raw.
            drop(unsafe { Box::from_raw(task) });
        }
    })
}

/// Test hook: creates a task that calls `run(arg)` when it runs, and calls `dropped(arg)` exactly once when the task is destroyed (whether or not it ran).
/// Exported only under the `test-hooks` feature; the released library does not include it.
#[cfg(feature = "test-hooks")]
#[no_mangle]
pub extern "C" fn pinshuo_test_task_new(
    run: extern "C" fn(*mut c_void),
    dropped: extern "C" fn(*mut c_void),
    arg: *mut c_void,
) -> *mut PinshuoTask {
    struct Guard(extern "C" fn(*mut c_void), *mut c_void);
    impl Drop for Guard {
        fn drop(&mut self) {
            (self.0)(self.1);
        }
    }
    let guard = Guard(dropped, arg);
    PinshuoTask::new(Box::new(move || {
        run(guard.1);
        drop(guard);
    }))
}
