//! The pinyin input state machine; it depends on no input framework. Corresponds to `pinyin-controller.*` in the full version (streaming segmentation, speech, candidate cards, symbol conversion and the event stream are removed).
//!
//! It handles: how keys are routed (with no composition only letters start one; while composing, space, digits 1 to 9 pick, PgUp/PgDn page, and other keys with a virtual key go to the Gateway),
//! the composition state (preedit, cursor, candidate page), discarding the composition when a call fails, the composition being lost on the Gateway, and opening and closing the session.
//! It does not handle: modifier keys and release events (the adapter filters them first), how the preedit and candidates are drawn, or how text is committed. These go to the adapter through [`PinyinHost`].
//!
//! Division of work with the Gateway (see `protocol/client/client.proto`):
//! - The result of a key while composing is decided by the Gateway: `UNHANDLED` hands the key back to the application, `COMPOSING` updates the preedit and candidates, `COMMITTED` commits, `CANCELLED` clears.
//! - Digit keys pick by index on the page, and the snapshot number is sent back so the Gateway can tell whether the candidates have expired. When the page has no n-th candidate, the digit key is swallowed and the composition is unchanged.
//!
//! Rules on failure (consistent with the conventions in `client.proto`):
//! - Transport failure (cannot connect, timeout, Gateway disconnected): discard the local composition, hand the key back to the application, keep the session.
//! - `UNKNOWN_SESSION` (the Gateway has restarted): forget the session ID. A starting key with no composition reopens the session and retries once; while composing, discard the composition and hand the key back to the application.
//! - `CAPABILITY_UNAVAILABLE` and other business errors: discard the composition, hand the key back to the application, keep the session.
//!
//! Threading: everything is called on the framework's main thread.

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

    /// Handles one key press (the adapter has already excluded release events and keys with Ctrl, Alt, Super or Shift). Returns whether it was consumed; when false the key is handed back to the application.
    ///
    /// - No composition: only letters start one (`PinyinKey`); other keys are handed back to the application without sending a request.
    /// - Composing: space, digits 1 to 9, PgUp and PgDn are handled by the rules above; other keys with a virtual key are sent to the Gateway, whose result decides.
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
                    true // this page has no such candidate: the digit is swallowed, the composition is unchanged, no request is sent
                }
                Some(row) => self.select(row),
                None => self.send_key(virtual_key),
            },
        }
    }

    /// The mouse clicks row `row` of the candidate window (index on the page); same as pressing the digit key. Does nothing when there is no composition or the row is beyond the current page.
    pub fn pick_row(&self, row: u32) {
        if self.composing() && (row as usize) < self.view.borrow().page.texts.len() {
            self.select(row);
        }
    }

    /// Paging (PgUp, PgDn). Only effective while composing. Returns whether it was consumed.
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

    /// The application reset the input box: if composing, have the Gateway clear it (`PinyinReset`) and clear locally too; the session is kept.
    pub fn reset_by_application(&self) {
        if self.composing() {
            self.reset_remote();
            self.drop_composition();
        }
    }

    /// Called when focus leaves, the input method is switched, or the adapter is destroyed: while composing, `PinyinReset` first, then `CloseSession`, and clear locally.
    /// The session is reopened on the next input.
    pub fn release(&self) {
        if self.composing() {
            self.reset_remote();
        }
        if let Err(failure) = self.session.close() {
            self.note_failure(&failure);
        }
        self.drop_composition();
    }

    /// A copy of the current display state.
    pub fn view(&self) -> PinyinView {
        self.view.borrow().clone()
    }

    /// Whether there is a composition.
    pub fn composing(&self) -> bool {
        self.view.borrow().composing
    }

    /// Picks the `index`-th candidate on the current page (while composing). Shared by keys and mouse clicks.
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

    /// A key while composing: requires the session to be open (it is always open while composing; if not, it was lost).
    fn send_key(&self, virtual_key: u32) -> bool {
        match self.with_open_session(|client, id| client.pinyin_key(id, virtual_key)) {
            Ok(reply) => self.apply(reply),
            Err(failure) => {
                self.failed(&failure);
                false
            }
        }
    }

    /// A letter key with no composition: opens the session when needed. When the session ID has expired (`UNKNOWN_SESSION`), forget it and retry once,
    /// so the user's first letter after a Gateway restart is not leaked to the application.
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

    /// Called on an open session. A composition without a session ID means the session was forgotten, which is the same as `UNKNOWN_SESSION`.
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

    /// Applies the Gateway's result. Returns whether the key was consumed.
    fn apply(&self, reply: PinyinReply) -> bool {
        if reply.composition_lost {
            // The composition is lost on the Gateway: clear the local preedit and candidates, then apply this result (it may be the first letter of a new composition).
            self.host.log_info("pinshuo: composition lost on the gateway; preedit cleared");
            self.clear_view();
        }
        if reply.outcome == Outcome::Unhandled {
            if reply.composition_lost {
                self.render();
            }
            return false; // composition unchanged (or lost); the key is handed back to the application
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

    /// Records one failure and discards the composition. The caller then hands the key back to the application.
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

    /// Has the Gateway clear the composition while composing. Failures are only logged; the local clearing is done by the caller.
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
