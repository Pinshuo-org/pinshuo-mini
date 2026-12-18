//! Connects libime's `PinyinContext` to Pinshuo's [`Ime`] interface.
//!
//! - One `PinyinIME` per process (system dictionary, language model, and in-memory input history), and one `PinyinContext` per Pinshuo session.
//!   libime is not thread-safe, so all access is under one lock.
//! - Partial selection: libime keeps the selected text at the start of the pre-edit (as librime does), so `ImeContext::sel_start` reports the byte count of the selected text,
//!   and the protocol layer uses it to "commit the selected text on the spot, clear, and replay the remaining pinyin". When the whole segment is selected, this layer learns, clears, and hands the whole sentence to `take_commit`.
//! - The pre-edit uses the pinyin segmentation form (`ni hao`); the protocol layer replaces the spaces with apostrophes.
//! - Learning happens only in process memory (`learn()`) and is not written to disk: there is no user dictionary persistence (see the known gaps in the README).
//! - Privacy: pre-edit, candidates and committed text are not written to logs.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use pinshuo_backend_wanxiang::keymap::{XK_BACKSPACE, XK_ESCAPE, XK_RETURN};
use pinshuo_backend_wanxiang::{Ime, ImeContext};

use crate::ffi::{Context, Shim};

/// Maximum number of candidates handed to the protocol layer at once.
const MAX_CANDIDATES: usize = 100;
/// libime has no concept of "page size"; it reports the default value of the Pinshuo protocol.
const PAGE_SIZE: u32 = 5;

struct Slot {
    ctx: Context,
    /// Text that has been committed but not yet taken by `take_commit`.
    commit: Option<String>,
}

struct Inner {
    // Field order is the drop order: the session (context) is dropped before `Shim` (PinyinIME).
    sessions: HashMap<u64, Slot>,
    next_id: u64,
    shim: Shim,
}

pub struct LibimeIme {
    inner: Mutex<Inner>,
}

impl LibimeIme {
    /// Loads the system dictionary (`sc.dict`) and language model (`zh_CN.lm`).
    pub fn open(dict_path: &str, lm_path: &str) -> Result<Self, String> {
        Ok(Self {
            inner: Mutex::new(Inner {
                sessions: HashMap::new(),
                next_id: 1,
                shim: Shim::open(dict_path, lm_path)?,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Ime for LibimeIme {
    fn create_session(&self) -> Option<u64> {
        let mut inner = self.lock();
        let ctx = inner.shim.new_context()?;
        let id = inner.next_id;
        inner.next_id += 1;
        inner.sessions.insert(id, Slot { ctx, commit: None });
        Some(id)
    }

    fn destroy_session(&self, id: u64) {
        self.lock().sessions.remove(&id);
    }

    fn process_key(&self, id: u64, keycode: u32, _mask: u32) -> bool {
        let mut inner = self.lock();
        let Some(slot) = inner.sessions.get_mut(&id) else {
            return false;
        };
        match keycode {
            // Lowercase letters and syllable separators (apostrophes) enter the composition; those are the only ones the Pinshuo backend protocol sends.
            0x61..=0x7a | 0x27 => slot.ctx.type_text(&(keycode as u8 as char).to_string()),
            XK_BACKSPACE if !slot.ctx.is_empty() => slot.ctx.backspace(),
            XK_ESCAPE if !slot.ctx.is_empty() => {
                slot.ctx.clear();
                true
            }
            // Enter commits the pinyin as-is (consistent with librime's behavior). Apostrophes and spaces are not kept.
            XK_RETURN if !slot.ctx.is_empty() => {
                let (preedit, _) = slot.ctx.preedit();
                slot.commit = Some(preedit.chars().filter(|c| c.is_ascii_alphabetic()).collect());
                slot.ctx.clear();
                true
            }
            _ => false,
        }
    }

    fn take_commit(&self, id: u64) -> Option<String> {
        self.lock().sessions.get_mut(&id)?.commit.take().filter(|t| !t.is_empty())
    }

    fn context(&self, id: u64) -> Option<ImeContext> {
        let mut inner = self.lock();
        let slot = inner.sessions.get_mut(&id)?;
        if slot.ctx.is_empty() {
            return Some(ImeContext::default());
        }
        let (preedit, cursor) = slot.ctx.preedit();
        Some(ImeContext {
            preedit,
            cursor: cursor as u32,
            sel_start: slot.ctx.selected_len() as u32,
            page_size: PAGE_SIZE,
            composing: true,
            candidates: slot.ctx.candidates(MAX_CANDIDATES),
        })
    }

    fn select(&self, id: u64, index: usize) -> bool {
        let mut inner = self.lock();
        let Some(slot) = inner.sessions.get_mut(&id) else {
            return false;
        };
        match slot.ctx.select(index) {
            None => false,
            Some(None) => true,
            Some(Some(text)) => {
                slot.commit.get_or_insert_with(String::new).push_str(&text);
                true
            }
        }
    }

    fn clear(&self, id: u64) {
        if let Some(slot) = self.lock().sessions.get_mut(&id) {
            slot.ctx.clear();
            slot.commit = None;
        }
    }
}
