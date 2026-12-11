//! 一条管道连接的状态和协议处理。每条连接(一个应用里的一个文本服务)一个拼音控制器,即一个 Gateway 会话。
//!
//! 所有方法都只在主循环的线程上调用(读线程只负责把帧投递过去)。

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
    /// Hello 之后才有。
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
                r.u64(); // 实例号和进程号:只给排查用,日志里不记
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
                // 焦点进来什么也不用做(第一个字母才开始组合);出去:放手会话。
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
            // 代理方向的消息类型从 DLL 一侧发来:协议错误
            Msg::HelloAck | Msg::Render | Msg::Commit | Msg::KeyReply => {
                log::warn("unknown message type");
                self.close_now();
            }
        }
    }

    /// 先放手拼音一侧(组合中先 PinyinReset,再 CloseSession),再关管道。可重复调用。
    pub fn close_now(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.pinyin = None; // PinyinController 的 Drop:Reset(若在组合)然后 CloseSession
        self.writer.shutdown();
    }

    /// 这个键(没有任何修饰键)会不会被吃掉,不改变状态。对应 TSF 的 `OnTestKeyDown`。
    /// 组合中:有虚拟键的键都算吃(由 Gateway 决定结果,`UNHANDLED` 时真正处理那一步会交还应用);没有组合:只有字母。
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
        // 与 IBus 前端一致:抬起事件、带 Ctrl、Alt、Super、Shift 的键一律交还应用。
        if release || mods & (MOD_CTRL | MOD_ALT | MOD_SUPER | MOD_SHIFT) != 0 {
            return false;
        }
        if probe {
            return self.would_eat(keysym);
        }
        self.pinyin.as_ref().is_some_and(|p| p.key(keysym))
    }

    /// 把这个请求产生的效果按顺序发出去。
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
