//! 拼音输入的状态机,不依赖任何输入法框架。对应完整版的 `pinyin-controller.*`(去掉流式分段、语音、候选卡片、符号转换和事件流)。
//!
//! 它管:按键怎么分流(没有组合时只有字母开始组合;组合中空格、数字 1 到 9 选词、PgUp/PgDn 翻页、其余有虚拟键的键交给 Gateway)、
//! 组合状态(预编辑、光标、候选页)、调用失败时丢弃组合、组合在 Gateway 上丢失、会话的打开和关闭。
//! 它不管:修饰键和抬起事件(适配层先过滤)、预编辑和候选怎么画、文字怎么上屏。这些经 [`PinyinHost`] 交给适配层。
//!
//! 与 Gateway 的分工(见 `protocol/client/client.proto`):
//! - 组合中的按键结果由 Gateway 决定:`UNHANDLED` 时交还应用,`COMPOSING` 时更新预编辑和候选,`COMMITTED` 时上屏,`CANCELLED` 时清空。
//! - 数字键选词用页内下标,快照号回传,Gateway 据此判断候选是否已过期。该页没有第 n 个候选时,数字键被吞掉、组合不变。
//!
//! 失败时的规则(与 `client.proto` 的约定一致):
//! - 传输失败(连不上、超时、Gateway 断开):丢弃本地组合,按键交还应用,会话保留。
//! - `UNKNOWN_SESSION`(Gateway 重启过):忘掉会话 ID。没有组合时的开始键会重新打开会话并重试一次;组合中则丢弃组合,按键交还应用。
//! - `CAPABILITY_UNAVAILABLE` 等其他业务错误:丢弃组合,按键交还应用,会话保留。
//!
//! 线程:全部在框架的主线程上调用。

use std::cell::RefCell;
use std::rc::Rc;

use crate::client::Client;
use crate::host::PinyinHost;
use crate::keymap::{is_letter, select_row_of, VK_PAGE_DOWN, VK_PAGE_UP, VK_SPACE};
use crate::session::Session;
use crate::types::{
    CallFailure, CandidatePageView, Outcome, PageDirection, PinyinReply, PinyinView,
};

pub struct PinyinController {
    client: Rc<Client>,
    session: Session,
    host: Rc<dyn PinyinHost>,
    view: RefCell<PinyinView>,
}

impl PinyinController {
    pub fn new(client: Rc<Client>, host: Rc<dyn PinyinHost>) -> Self {
        Self {
            session: Session::new(client.clone()),
            client,
            host,
            view: RefCell::new(PinyinView::default()),
        }
    }

    /// 处理一个按下的键(适配层已排除抬起事件,以及带 Ctrl、Alt、Super、Shift 的键)。返回是否消费;为假时键交还应用。
    ///
    /// - 没有组合:只有字母开始组合(`PinyinKey`),其余键交还应用且不发请求。
    /// - 组合中:空格、数字 1 到 9、PgUp、PgDn 按上面的规则处理;其余有虚拟键的键发给 Gateway,结果由它决定。
    pub fn key(&self, keysym: u32) -> bool {
        let virtual_key = crate::keymap::map_key_sym(keysym);
        if virtual_key == 0 {
            return false;
        }
        if !self.composing() {
            if !is_letter(virtual_key) {
                return false;
            }
            return self.start_composition(virtual_key);
        }
        match virtual_key {
            VK_SPACE => self.send_key(virtual_key),
            VK_PAGE_UP => self.page(PageDirection::Previous),
            VK_PAGE_DOWN => self.page(PageDirection::Next),
            _ => match select_row_of(virtual_key) {
                Some(row) if row as usize >= self.view.borrow().page.texts.len() => {
                    true // 该页没有这个候选:数字被吞掉,组合不变,不发请求
                }
                Some(row) => self.select(row),
                None => self.send_key(virtual_key),
            },
        }
    }

    /// 鼠标点中候选窗的第 `row` 行(页内下标),与按数字键相同。没有组合或超出当前页时什么也不做。
    pub fn pick_row(&self, row: u32) {
        if self.composing() && (row as usize) < self.view.borrow().page.texts.len() {
            self.select(row);
        }
    }

    /// 翻页(PgUp、PgDn)。只在组合中有效。返回是否消费。
    pub fn page(&self, direction: PageDirection) -> bool {
        if !self.composing() {
            return false;
        }
        match self.with_open_session(|client, id| client.pinyin_page(id, direction)) {
            Ok(page) => {
                self.view.borrow_mut().page = page;
                self.render();
                true
            }
            Err(failure) => {
                self.failed(&failure);
                false
            }
        }
    }

    /// 应用重置了输入框:组合中就让 Gateway 清空(`PinyinReset`),本地也清空;会话保留。
    pub fn reset_by_application(&self) {
        if self.composing() {
            self.reset_remote();
            self.drop_composition();
        }
    }

    /// 焦点离开、切换输入法、适配层销毁时调用:组合中先 `PinyinReset`,再 `CloseSession`,本地清空。
    /// 下一次输入时重新打开会话。
    pub fn release(&self) {
        if self.composing() {
            self.reset_remote();
        }
        if let Err(failure) = self.session.close() {
            self.note_failure(&failure);
        }
        self.drop_composition();
    }

    /// 当前画面状态的副本。
    pub fn view(&self) -> PinyinView {
        self.view.borrow().clone()
    }

    /// 是否有组合。
    pub fn composing(&self) -> bool {
        self.view.borrow().composing
    }

    /// 选中当前页的第 `index` 个候选(组合中)。键和鼠标点选共用。
    fn select(&self, index: u32) -> bool {
        if !self.composing() {
            return false;
        }
        let snapshot = self.view.borrow().page.snapshot;
        match self.with_open_session(|client, id| client.pinyin_select(id, index, snapshot)) {
            Ok(reply) => self.apply(reply),
            Err(failure) => {
                self.failed(&failure);
                false
            }
        }
    }

    /// 组合中的按键:要求会话已打开(组合中一定是打开的,没有就是丢失了)。
    fn send_key(&self, virtual_key: u32) -> bool {
        match self.with_open_session(|client, id| client.pinyin_key(id, virtual_key)) {
            Ok(reply) => self.apply(reply),
            Err(failure) => {
                self.failed(&failure);
                false
            }
        }
    }

    /// 没有组合时的字母键:需要时打开会话。会话 ID 过期(`UNKNOWN_SESSION`)时忘掉它并重试一次,
    /// 这样 Gateway 重启后用户的第一个字母不会漏给应用。
    fn start_composition(&self, virtual_key: u32) -> bool {
        let mut attempt = self.key_on_fresh_session(virtual_key);
        if attempt.as_ref().err().is_some_and(CallFailure::is_unknown_session) {
            self.session.forget();
            attempt = self.key_on_fresh_session(virtual_key);
        }
        match attempt {
            Ok(reply) => self.apply(reply),
            Err(failure) => {
                self.failed(&failure);
                false
            }
        }
    }

    fn key_on_fresh_session(&self, virtual_key: u32) -> Result<PinyinReply, CallFailure> {
        let id = self.session.ensure_open()?;
        self.client.pinyin_key(&id, virtual_key)
    }

    /// 在已打开的会话上调用。组合中没有会话 ID 说明会话已经被忘掉,等同于 `UNKNOWN_SESSION`。
    fn with_open_session<T>(
        &self,
        call: impl FnOnce(&Client, &str) -> Result<T, CallFailure>,
    ) -> Result<T, CallFailure> {
        match self.session.id() {
            Some(id) => call(&self.client, &id),
            None => Err(CallFailure {
                kind: crate::types::FailureKind::Refused,
                code: crate::types::ErrorCode::UnknownSession,
                detail: "no open session".to_string(),
            }),
        }
    }

    /// 应用 Gateway 的结果。返回是否消费该键。
    fn apply(&self, reply: PinyinReply) -> bool {
        if reply.composition_lost {
            // 组合在 Gateway 上已丢失:清空本地预编辑和候选,然后应用本次结果(它可能是新组合的第一个字母)。
            self.host.log_info("pinshuo: composition lost on the gateway; preedit cleared");
            self.clear_view();
        }
        if reply.outcome == Outcome::Unhandled {
            if reply.composition_lost {
                self.render();
            }
            return false; // 组合不变(或已丢失),按键交还应用
        }
        if reply.outcome == Outcome::Committed && !reply.commit_text.is_empty() {
            self.host.commit(&reply.commit_text);
        }
        let composing = !reply.preedit.is_empty();
        {
            let mut view = self.view.borrow_mut();
            view.composing = composing;
            view.preedit = reply.preedit;
            view.cursor = reply.cursor;
            view.page = match reply.page {
                Some(page) if composing => page,
                _ => CandidatePageView::default(),
            };
        }
        self.render();
        true
    }

    /// 记录一次失败并丢弃组合。调用方随后把按键交还应用。
    fn failed(&self, failure: &CallFailure) {
        self.note_failure(failure);
        self.drop_composition();
    }

    fn note_failure(&self, failure: &CallFailure) {
        self.host.log_warn(&format!("pinshuo: {}", failure.detail));
        if failure.is_unknown_session() {
            self.session.forget();
        }
    }

    /// 组合中让 Gateway 清空。失败只记日志,本地清空由调用方做。
    fn reset_remote(&self) {
        let Some(id) = self.session.id() else {
            return;
        };
        if let Err(failure) = self.client.pinyin_reset(&id) {
            self.note_failure(&failure);
        }
    }

    fn drop_composition(&self) {
        self.clear_view();
        self.render();
    }

    fn clear_view(&self) {
        *self.view.borrow_mut() = PinyinView::default();
    }

    fn render(&self) {
        let view = self.view.borrow().clone();
        self.host.render(&view);
    }
}

impl Drop for PinyinController {
    fn drop(&mut self) {
        self.release();
    }
}
