//! The IBus-side adapter layer: GLib implementations of the core's [`UiHost`] and [`PinyinHost`].
//!
//! Preedit, the candidate table and commit all go through the `IBusEngine` interface. The engine object is held by a weak reference (the engine owns the state and the state owns the adapter, so a strong reference would form a cycle).
//! Logs go through GLib's logging functions into the ibus-daemon log. They contain only the method names, status codes and state changes the core provides, never input content.

use std::sync::Arc;
use std::time::Duration;

use glib::prelude::*;
use pinshuo_frontend_core::host::{MainPoster, PinyinHost, TimerHandle, UiHost};
use pinshuo_frontend_core::PinyinView;

use crate::engine_base::IBusEngine;

pub fn log_info(message: &str) {
    glib::g_message!("pinshuo", "{}", message);
}

pub fn log_warn(message: &str) {
    glib::g_warning!("pinshuo", "{}", message);
}

pub struct IbusHost {
    /// Weak reference: the engine owns the controller and the controller owns this adapter, so a strong reference would form a cycle.
    engine: glib::WeakRef<IBusEngine>,
}

impl IbusHost {
    pub fn new(engine: &IBusEngine) -> Self {
        Self { engine: engine.downgrade() }
    }

    fn engine(&self) -> Option<IBusEngine> {
        self.engine.upgrade()
    }
}

/// The core's cursor position is a byte offset; IBus wants a character index. Preedit holds only pinyin letters, so the two match, but the conversion still counts characters and does not assume they match.
pub fn char_cursor(text: &str, byte_cursor: u32) -> u32 {
    // Count only characters that lie entirely before the cursor: when the cursor falls inside a multi-byte character, that character is not counted.
    text.char_indices()
        .take_while(|(i, c)| i + c.len_utf8() <= byte_cursor as usize)
        .count() as u32
}

impl UiHost for IbusHost {
    /// The core's synchronous controller does not call timers. What is given here is a one-shot timer that cannot be cancelled; add cancellation when it is needed.
    fn start_timer(&self, delay: Duration, f: Box<dyn FnOnce()>) -> TimerHandle {
        let mut f = Some(f);
        glib::timeout_add_local_once(delay, move || {
            if let Some(f) = f.take() {
                f();
            }
        });
        TimerHandle::inert()
    }

    fn main_thread_poster(&self) -> MainPoster {
        Arc::new(|f: Box<dyn FnOnce() + Send>| {
            glib::idle_add_once(move || f());
        })
    }

    fn log_info(&self, message: &str) {
        log_info(message);
    }

    fn log_warn(&self, message: &str) {
        log_warn(message);
    }
}

impl PinyinHost for IbusHost {
    fn render(&self, view: &PinyinView) {
        let Some(engine) = self.engine() else { return };
        if !view.composing {
            engine.hide_preedit();
            engine.hide_lookup();
            return;
        }
        let cursor = char_cursor(&view.preedit, view.cursor);
        engine.update_preedit(&view.preedit, cursor);
        engine.update_lookup(&view.page.texts, view.page.highlight_in_page);
    }

    fn commit(&self, text: &str) {
        if let Some(engine) = self.engine() {
            engine.commit_text(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::char_cursor;

    #[test]
    fn cursor_is_converted_from_bytes_to_characters() {
        assert_eq!(char_cursor("ni", 0), 0);
        assert_eq!(char_cursor("ni", 1), 1);
        assert_eq!(char_cursor("ni", 2), 2);
        // Multi-byte character: "é" takes two bytes, so a cursor after it is 1 character.
        assert_eq!(char_cursor("aé", 3), 2);
        assert_eq!(char_cursor("aé", 2), 1, "a cursor inside a character counts only whole characters");
        assert_eq!(char_cursor("ni", 99), 2, "past the end means all characters");
    }
}
