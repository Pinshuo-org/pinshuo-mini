//! Connects Qingjian's `Engine` to Pinshuo's [`Ime`] interface.
//!
//! - One `Engine` per process (the dictionary and learned data exist once); each Pinshuo session is one `EngineSession`;
//!   each operation first swaps it in with `swap_session`, and swaps it out when done. `Engine` is `Send` but not `Sync`, so the whole thing sits under one lock.
//! - Selection turns off `hold_selections`: when the candidate is shorter than the input (`kaifazhe` with 开发 selected), Qingjian returns the selected text immediately,
//!   and the remaining pinyin stays in its buffer. This is exactly what the Pinshuo protocol wants: partial selection commits on the spot, and the remaining pinyin stays in the composition.
//!   So `ImeContext::sel_start` is always 0, and the protocol layer does not need the "extract the selected text and replay" path.
//! - Privacy: pre-edit, candidates and committed text are not written to logs.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use pinshuo_backend_wanxiang::keymap::{XK_BACKSPACE, XK_ESCAPE, XK_RETURN};
use pinshuo_backend_wanxiang::{Ime, ImeContext};
use qingjian_core::{Backspace, Engine, EngineSession};

/// Maximum number of candidates handed to the protocol layer at once. Qingjian's own query returns at most 500, and Pinshuo's page size is 5, so one hundred is more than enough.
const MAX_CANDIDATES: usize = 100;
/// The page size in Qingjian is decided by the frontend; it is reported here as the default value of the Pinshuo protocol.
const PAGE_SIZE: u32 = 5;

struct Slot {
    session: EngineSession,
    /// Text that has been committed but not yet taken by `take_commit`.
    commit: Option<String>,
}

struct Inner {
    engine: Engine,
    next_id: u64,
    sessions: HashMap<u64, Slot>,
}

pub struct QingjianIme {
    inner: Mutex<Inner>,
}

impl QingjianIme {
    pub fn new(mut engine: Engine) -> Self {
        // See the module notes: after a selection the remaining pinyin stays in the buffer, and the selected text is returned at once.
        engine.set_hold_selections(false);
        Self {
            inner: Mutex::new(Inner {
                engine,
                next_id: 1,
                sessions: HashMap::new(),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Inner {
    /// Swaps session `id` into the engine, runs `f`, and swaps it back out. Returns `None` if the session does not exist.
    fn with_session<R>(&mut self, id: u64, f: impl FnOnce(&mut Engine, &mut Option<String>) -> R) -> Option<R> {
        let slot = self.sessions.get_mut(&id)?;
        self.engine.swap_session(&mut slot.session);
        let out = f(&mut self.engine, &mut slot.commit);
        self.engine.swap_session(&mut slot.session);
        Some(out)
    }
}

impl Ime for QingjianIme {
    fn create_session(&self) -> Option<u64> {
        let mut inner = self.lock();
        let id = inner.next_id;
        inner.next_id += 1;
        inner.sessions.insert(
            id,
            Slot {
                session: EngineSession::default(),
                commit: None,
            },
        );
        Some(id)
    }

    fn destroy_session(&self, id: u64) {
        self.lock().sessions.remove(&id);
    }

    fn process_key(&self, id: u64, keycode: u32, _mask: u32) -> bool {
        self.lock()
            .with_session(id, |engine, commit| match keycode {
                // Lowercase letters go into the composition. Uppercase and other printable characters follow Qingjian's own rules (direct English input, punctuation); the Pinshuo backend protocol sends only letters.
                0x61..=0x7a => {
                    engine.push(keycode as u8 as char);
                    true
                }
                XK_BACKSPACE if !engine.composition().is_empty() => {
                    matches!(engine.backspace(false), Backspace::Deleted | Backspace::Held)
                }
                XK_ESCAPE if !engine.composition().is_empty() => {
                    engine.clear();
                    true
                }
                // Enter commits the pinyin as-is (consistent with librime's behavior).
                XK_RETURN if !engine.composition().is_empty() => {
                    *commit = Some(engine.take_raw());
                    true
                }
                _ => false,
            })
            .unwrap_or(false)
    }

    fn take_commit(&self, id: u64) -> Option<String> {
        self.lock().sessions.get_mut(&id)?.commit.take().filter(|t| !t.is_empty())
    }

    fn context(&self, id: u64) -> Option<ImeContext> {
        self.lock().with_session(id, |engine, _| {
            let composition = engine.composition();
            if composition.is_empty() {
                return ImeContext::default();
            }
            let preedit = composition.text().to_string();
            let cursor = composition.cursor() as u32;
            let candidates = match engine.query() {
                Ok(query) => query
                    .candidates
                    .items
                    .into_iter()
                    .take(MAX_CANDIDATES)
                    .map(|c| c.text)
                    .collect(),
                // Parse failure (for example, all unrecognized letters): no candidates, but the composition still exists, so the user can backspace.
                Err(_) => Vec::new(),
            };
            ImeContext {
                preedit,
                cursor,
                sel_start: 0,
                page_size: PAGE_SIZE,
                composing: true,
                candidates,
            }
        })
    }

    fn select(&self, id: u64, index: usize) -> bool {
        self.lock()
            .with_session(id, |engine, commit| {
                let Ok(query) = engine.query() else {
                    return false;
                };
                let Some(candidate) = query.candidates.items.into_iter().take(MAX_CANDIDATES).nth(index) else {
                    return false;
                };
                let text = engine.commit(&candidate);
                if !text.is_empty() {
                    // For a partial selection this is the text selected this time; for a whole-segment selection it is that together with what was held earlier (hold is off, so it is just this time's).
                    commit.get_or_insert_with(String::new).push_str(&text);
                }
                true
            })
            .unwrap_or(false)
    }

    fn clear(&self, id: u64) {
        let _ = self.lock().with_session(id, |engine, commit| {
            engine.clear();
            *commit = None;
        });
    }
}
