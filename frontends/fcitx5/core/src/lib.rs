//! 拼说mini 的 fcitx5 前端核心(Rust cdylib):把 `pinshuo-frontend-core`(框架无关的核心)经手写的 C ABI 交给最薄的 C++ 壳。
//! ABI 见 `include/pinshuo_mini_fcitx5.h`;壳在 `../src`,只做 fcitx5 对象和这些调用之间的翻译,没有业务逻辑。
//!
//! 规矩:
//! - **panic 不越过 ABI**:每个 `extern "C"` 入口都经 [`guarded`] 用 `catch_unwind` 兜住,出错返回默认值并往 stderr 写一行
//!   (只有函数名,不含任何输入内容),同时给 [`panic_count`] 加一。包的 panic 策略必须是 unwind(见 Cargo.toml)。
//! - **主线程**:`PinshuoMini`、`PinshuoIc` 和它们里面的 `Rc` 只在 fcitx5 的主线程上使用(核心的控制器不是 `Send`)。
//! - **卸载安全**:见 `host.rs` 的 `Gate`。库本身带 `-z nodelete`(见 build.rs),线程和线程局部析构不会跑进已卸载的代码。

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

/// `OpenSession` 的 frontend_id(只用于 Gateway 的日志和状态展示)。
pub(crate) const FRONTEND_ID: &str = "fcitx5";

// ---------------------------------------------------------------------------
// panic 兜底
// ---------------------------------------------------------------------------

static PANICS: AtomicUsize = AtomicUsize::new(0);

/// 兜住过的 panic 次数(测试和诊断用)。
pub fn panic_count() -> usize {
    PANICS.load(Ordering::SeqCst)
}

pub(crate) fn stderr_line(text: &str) {
    use std::io::Write;
    // 不用 eprintln!:stderr 关闭时它会 panic。
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// 执行 `f`;panic 时返回 `default`。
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

/// 把 `text` 写进 C 缓冲(NUL 结尾,放不下就在字符边界截断)。
fn write_c_buffer(out: *mut c_char, out_len: usize, text: &str) {
    if out.is_null() || out_len == 0 {
        return;
    }
    let mut end = text.len().min(out_len - 1);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    // SAFETY: 调用方保证 out 可写 out_len 字节;end < out_len。
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), out.cast::<u8>(), end);
        *out.add(end) = 0;
    }
}

// ---------------------------------------------------------------------------
// 插件
// ---------------------------------------------------------------------------

/// 头文件里的 `PinshuoMini`:到 Gateway 的连接(所有输入上下文共用)加壳的回调表。
pub struct PinshuoMini {
    shared: Arc<PluginShared>,
    client: Rc<Client>,
}

/// # Safety
/// `host` 指向一个完整填好的回调表;`err` 为 NULL 或指向 `err_len` 字节可写内存。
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
        // 没有地址的前端要明确报错,不用别的地址凑合运行。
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
        // SAFETY: 调用方保证 host 有效;回调表按值复制。
        let ops = unsafe { *host };
        Box::into_raw(Box::new(PinshuoMini {
            shared: PluginShared::new(ops),
            client: Rc::new(Client::new(connection, DEFAULT_CALL_TIMEOUT, FRONTEND_ID)),
        }))
    })
}

/// # Safety
/// `mini` 来自 `pinshuo_mini_new`;`out` 为 NULL 或指向 `out_len` 字节可写内存。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_mini_capabilities(
    mini: *mut PinshuoMini,
    out: *mut c_char,
    out_len: usize,
) -> c_int {
    guarded("pinshuo_mini_capabilities", 0, || {
        // SAFETY: 调用方保证指针有效。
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
/// `mini` 来自 `pinshuo_mini_new`。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_mini_close(mini: *mut PinshuoMini) {
    guarded("pinshuo_mini_close", (), || {
        // SAFETY: 调用方保证指针有效。
        let Some(mini) = (unsafe { mini.as_ref() }) else {
            return;
        };
        if !mini.shared.gate.close() {
            stderr_line("pinshuo-mini: plugin close timed out waiting for a main-thread post");
        }
    })
}

/// # Safety
/// `mini` 来自 `pinshuo_mini_new`,只释放一次。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_mini_free(mini: *mut PinshuoMini) {
    guarded("pinshuo_mini_free", (), || {
        if !mini.is_null() {
            // SAFETY: 来自 Box::into_raw。
            drop(unsafe { Box::from_raw(mini) });
        }
    })
}

// ---------------------------------------------------------------------------
// 拼音
// ---------------------------------------------------------------------------

/// 头文件里的 `PinshuoIc`:一个输入上下文里的拼音控制器加它的壳适配。
pub struct PinshuoIc {
    // 字段顺序即销毁顺序:控制器先于它用到的适配器销毁。
    controller: PinyinController,
    host: Rc<ShellHost>,
}

/// # Safety
/// `mini` 有效。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_new(mini: *mut PinshuoMini, ic_user: *mut c_void) -> *mut PinshuoIc {
    guarded("pinshuo_ic_new", std::ptr::null_mut(), || {
        // SAFETY: 调用方保证 mini 有效。
        let Some(mini) = (unsafe { mini.as_ref() }) else {
            return std::ptr::null_mut();
        };
        let host = ShellHost::new(mini.shared.clone(), ic_user);
        let controller = PinyinController::new(mini.client.clone(), host.clone());
        Box::into_raw(Box::new(PinshuoIc { controller, host }))
    })
}

/// # Safety
/// `ic` 来自 `pinshuo_ic_new`,只释放一次。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_free(ic: *mut PinshuoIc) {
    guarded("pinshuo_ic_free", (), || {
        if ic.is_null() {
            return;
        }
        // SAFETY: 来自 Box::into_raw。
        let ic = unsafe { Box::from_raw(ic) };
        // 销毁控制器会放手会话(组合还在就先 PinyinReset),但不再刷新已经半拆的输入上下文。
        ic.host.detach();
        drop(ic);
    })
}

/// # Safety
/// `ic` 来自 `pinshuo_ic_new`。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_key(
    ic: *mut PinshuoIc,
    sym: u32,
    raw_states: u32,
    is_release: c_int,
) -> c_int {
    guarded("pinshuo_ic_key", 0, || {
        // SAFETY: 调用方保证指针有效。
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
/// `ic` 来自 `pinshuo_ic_new`。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_pick(ic: *mut PinshuoIc, row: c_int) {
    guarded("pinshuo_ic_pick", (), || {
        // SAFETY: 调用方保证指针有效。
        if let (Some(ic), Ok(row)) = (unsafe { ic.as_ref() }, u32::try_from(row)) {
            ic.controller.pick_row(row);
        }
    })
}

/// # Safety
/// `ic` 来自 `pinshuo_ic_new`。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_reset(ic: *mut PinshuoIc) {
    guarded("pinshuo_ic_reset", (), || {
        // SAFETY: 调用方保证指针有效。
        if let Some(ic) = unsafe { ic.as_ref() } {
            ic.controller.reset_by_application();
        }
    })
}

/// # Safety
/// `ic` 来自 `pinshuo_ic_new`。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_ic_release(ic: *mut PinshuoIc) {
    guarded("pinshuo_ic_release", (), || {
        // SAFETY: 调用方保证指针有效。
        if let Some(ic) = unsafe { ic.as_ref() } {
            ic.controller.release();
        }
    })
}

// ---------------------------------------------------------------------------
// 任务
// ---------------------------------------------------------------------------

/// # Safety
/// `task` 来自核心交给壳的任务,且还没有被释放。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_task_run(task: *mut PinshuoTask) {
    guarded("pinshuo_task_run", (), || {
        // SAFETY: 调用方保证指针有效。
        if let Some(task) = unsafe { task.as_mut() } {
            if let Some(run) = task.run.take() {
                run();
            }
        }
    })
}

/// # Safety
/// `task` 来自核心交给壳的任务,只释放一次。
#[no_mangle]
pub unsafe extern "C" fn pinshuo_task_free(task: *mut PinshuoTask) {
    guarded("pinshuo_task_free", (), || {
        if !task.is_null() {
            // SAFETY: 来自 Box::into_raw。
            drop(unsafe { Box::from_raw(task) });
        }
    })
}

/// 测试钩子:造一个任务,运行时调 `run(arg)`,任务销毁(运行过或没运行)时恰好调一次 `dropped(arg)`。
/// 只在 `test-hooks` 特性下导出,发行的库不带它。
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
