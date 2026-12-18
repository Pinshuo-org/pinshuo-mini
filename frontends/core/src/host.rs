//! What the adapter provides to the core: drawing the preedit and candidates, committing text, timers, returning to the main thread, and logging. Corresponds to `ui-host.h` in the full version.
//!
//! The core references no input-framework types. The adapters (IBus, fcitx5, TSF) implement these two traits and wrap the framework objects inside them.
//!
//! Threading model: the controller is used only on the framework's main thread, so the traits do not require `Send`, and `Rc` and `RefCell` are used.
//! The current controller is synchronous (the Pinshuo mini protocol has no event stream; each key is one round trip), so the core itself does not call timers or return to the main thread;
//! they are left for the adapter to use (for example a future event stream or background tasks). Tests that cover all features run without implementing them.

use std::sync::Arc;
use std::time::Duration;

use crate::types::PinyinView;

/// Timer handle: cancelled when destroyed.
pub struct TimerHandle {
    cancel: Option<Box<dyn FnOnce()>>,
}

impl TimerHandle {
    /// `cancel` is called once when the handle is destroyed (it is called even if the timer has already fired; adapters must tolerate this).
    pub fn new(cancel: impl FnOnce() + 'static) -> Self {
        Self { cancel: Some(Box::new(cancel)) }
    }

    /// A handle that cancels nothing (used in tests).
    pub fn inert() -> Self {
        Self { cancel: None }
    }
}

impl Drop for TimerHandle {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

/// The function that "hands a closure over to run on the main thread". It can be called from any thread; when the input context has already been destroyed, the adapter may drop the closure.
pub type MainPoster = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// Framework-independent basic capabilities: timers, returning to the main thread, logging.
pub trait UiHost {
    /// One-shot timer: calls `f` on the main thread after `delay`. The returned handle is cancelled when destroyed.
    fn start_timer(&self, delay: Duration, f: Box<dyn FnOnce()>) -> TimerHandle;
    /// Returns a [`MainPoster`]. Called on the main thread; objects the framework lets you obtain only on the main thread are obtained here.
    fn main_thread_poster(&self) -> MainPoster;
    /// Logging. The core writes only method names, status codes, error codes and state changes, never input (pinyin, preedit, candidates, committed text).
    fn log_info(&self, message: &str);
    fn log_warn(&self, message: &str);
}

/// The pinyin-specific adapter: on top of [`UiHost`], it draws the preedit and candidates and commits text.
pub trait PinyinHost: UiHost {
    /// State changed; redraw. When `view.composing` is false, the adapter clears the preedit and candidate window.
    fn render(&self, view: &PinyinView);
    /// Commits text. Contains input; the adapter must not log it.
    fn commit(&self, text: &str);
}
