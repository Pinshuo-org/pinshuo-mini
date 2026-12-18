//! State and protocol handling for one pipe connection. Each connection (one text service in one application) has one pinyin controller, which is one Gateway session.
//!
//! All methods are called only on the main loop thread (the read thread only posts frames to it).

use std::rc::Rc;

use pinshuo_frontend_core::keymap::{is_letter, map_key_sym};
use pinshuo_frontend_core::{Client, PinyinController};
use pinshuo_mini_tsf_ipc::{encode_render, FromProxy, Msg, Reader, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_SUPER, PROTOCOL_VERSION};

use crate::host::{Effect, EffectHost};
use crate::log;
use crate::transport::FrameWriter;

pub struct Connection {
    writer: Box<dyn FrameWriter>,
    client: Rc<Client>,
    host: Rc<EffectHost>,
    /// Present only after Hello.
    pinyin: Option<PinyinController>,
    closed: bool,
}

impl Connection {
    pub fn new(writer: Box<dyn FrameWriter>, client: Rc<Client>, host: Rc<EffectHost>) -> Self {
        Connection { writer, client, host, pinyin: None, closed: false }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn handle(&mut self, payload: &[u8]) {
        if self.closed {
            return;
        }
        let mut r = Reader::new(payload);
        let Some(msg) = r.msg() else {
            log::warn("unknown message type");
            return self.close_now();
        };
        match msg {
            Msg::Hello => {
                let version = r.u32();
                r.u64(); // instance and process numbers: for troubleshooting only, not logged
                r.u32();
                if !r.ok() || version != PROTOCOL_VERSION {
                    log::warn("hello: protocol mismatch");
                    return self.close_now();
                }
                if self.pinyin.is_none() {
                    self.pinyin = Some(PinyinController::new(self.client.clone(), self.host.clone()));
                }
                self.send(&FromProxy::HelloAck { version: PROTOCOL_VERSION, gateway_ok: true }.encode());
            }
            Msg::Key => {
                let keysym = r.u32();
                let mods = r.u32();
                let release = r.u8() != 0;
                let probe = r.u8() != 0;
                if !r.ok() || self.pinyin.is_none() {
                    return self.reply_and_flush(false);
                }
                let eaten = self.on_key(keysym, mods, release, probe);
                self.reply_and_flush(eaten);
            }
            Msg::Focus => {
                let focus_in = r.u8() != 0;
                // focus arriving needs no action (composition starts with the first letter); focus leaving releases the session.
                if !focus_in {
                    if let Some(p) = self.pinyin.as_ref() {
                        p.release();
                    }
                }
                self.reply_and_flush(false);
            }
            Msg::Reset => {
                if let Some(p) = self.pinyin.as_ref() {
                    p.reset_by_application();
                }
                self.reply_and_flush(false);
            }
            Msg::PickRow => {
                let row = r.u32();
                if let (Some(p), true) = (self.pinyin.as_ref(), r.ok()) {
                    p.pick_row(row);
                }
                self.reply_and_flush(true);
            }
            Msg::Bye => self.close_now(),
            // a message type meant for the proxy direction arrived from the DLL side: protocol error
            Msg::HelloAck | Msg::Render | Msg::Commit | Msg::KeyReply => {
                log::warn("unknown message type");
                self.close_now();
            }
        }
    }

    /// Release the pinyin side first (PinyinReset if composing, then CloseSession), then close the pipe. Safe to call more than once.
    pub fn close_now(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.pinyin = None; // PinyinController's Drop: Reset (if composing), then CloseSession
        self.writer.shutdown();
    }

    /// Whether this key (with no modifier keys) would be eaten; does not change state. Corresponds to TSF's `OnTestKeyDown`.
    /// While composing: every key that has a virtual key counts as eaten (the Gateway decides the result; if it returns `UNHANDLED`, the key is handed back to the application when that step is actually processed). Not composing: only letters.
    fn would_eat(&self, keysym: u32) -> bool {
        let virtual_key = map_key_sym(keysym);
        if virtual_key == 0 {
            return false;
        }
        if self.pinyin.as_ref().is_some_and(|p| p.composing()) {
            return true;
        }
        is_letter(virtual_key)
    }

    fn on_key(&mut self, keysym: u32, mods: u32, release: bool, probe: bool) -> bool {
        // Same as the IBus frontend: key-release events and keys with Ctrl, Alt, Super or Shift are always handed back to the application.
        if release || mods & (MOD_CTRL | MOD_ALT | MOD_SUPER | MOD_SHIFT) != 0 {
            return false;
        }
        if probe {
            return self.would_eat(keysym);
        }
        self.pinyin.as_ref().is_some_and(|p| p.key(keysym))
    }

    /// Sends the effects produced by this request, in order.
    fn flush_effects(&mut self) {
        for effect in self.host.take() {
            let frame = match effect {
                Effect::Render(state) => encode_render(&state),
                Effect::Commit(text) => FromProxy::Commit(text).encode(),
            };
            self.send(&frame);
        }
    }

    fn reply_and_flush(&mut self, eaten: bool) {
        self.flush_effects();
        self.send(&FromProxy::KeyReply { eaten }.encode());
    }

    fn send(&mut self, frame: &[u8]) {
        if self.closed {
            return;
        }
        if self.writer.write_frame(frame).is_err() {
            self.close_now();
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close_now();
    }
}
