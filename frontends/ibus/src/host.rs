//! IBus 一侧的适配层:核心的 [`UiHost`] 和 [`PinyinHost`] 在 GLib 上的实现。
//!
//! 预编辑、候选表和上屏都经 `IBusEngine` 的接口走;引擎对象用弱引用持有(引擎拥有状态,状态拥有适配器,强引用会成环)。
//! 日志经 GLib 的日志函数写到 ibus-daemon 的日志里,只含核心给的方法名、状态码和状态变化,不含输入内容。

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
    /// 弱引用:引擎拥有控制器,控制器拥有这个适配器,强引用会成环。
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

/// 核心的光标位置是字节偏移;IBus 要字符下标。预编辑只有拼音字母,两者相同,但仍按字符数换算,不假设。
pub fn char_cursor(text: &str, byte_cursor: u32) -> u32 {
    // 只数整个落在光标之前的字符:光标落在多字节字符中间时,那个字符不算。
    text.char_indices()
        .take_while(|(i, c)| i + c.len_utf8() <= byte_cursor as usize)
        .count() as u32
}

impl UiHost for IbusHost {
    /// 核心的同步控制器不调用定时器。这里给出的是不可取消的一次性定时器;需要取消时再补。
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
        // 多字节字符:"é" 占两个字节,光标在它后面是 1 个字符。
        assert_eq!(char_cursor("aé", 3), 2);
        assert_eq!(char_cursor("aé", 2), 1, "光标落在字符中间时只算完整的字符");
        assert_eq!(char_cursor("ni", 99), 2, "超出长度就是全部字符");
    }
}
