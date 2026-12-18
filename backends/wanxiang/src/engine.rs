//! Protocol-layer session state: the mapping from `session_id` to input method sessions, candidate snapshots, and translation of input method state into protocol result codes.
//!
//! Differences from the other backends (declared here, and covered by tests):
//! - Not mutually exclusive (the exclusive capability is not declared): input method sessions are independent, and several `session_id`s can compose at the same time.
//! - Partial selections are committed on the spot, per the protocol. librime itself keeps the selected candidates in the composition (the pre-edit becomes "selected text plus remaining pinyin", and backspace can undo it),
//!   so here the selected text is extracted as `commit_text`, and the remaining pinyin is replayed into a clean composition. `PinyinSelect` therefore returns
//!   COMMITTED plus the remaining pre-edit and new candidates, consistent with the protocol and the other backends (the multi-pinyin backends' Gateway also depends on this, see decision 0009).
//!   Cost: candidates for the remaining pinyin no longer carry the context of the selected text (librime's sentence-level association stops working after a partial selection), and backspace cannot undo a selection.
//! - The pre-edit contains only pinyin letters and apostrophes: the spaces librime inserts between syllables are replaced with apostrophes (`ni hao` is written `ni'hao`), consistent with the Doubao backend,
//!   and the Gateway compares only letters and replays only letters and apostrophes. `cursor` is a UTF-8 byte offset.
//! - Candidate snapshot numbers increase globally. Every time candidates are returned a new snapshot is issued, and the old snapshot becomes invalid.
//!
//! Privacy: pinyin, pre-edit text, candidates and committed text are not written to logs, and error descriptions use fixed text only.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use pinshuo_proto::engine::{
    CandidateList, EngineError, ErrorCode, GetCapabilitiesResponse, GetHealthResponse,
    HealthReason, HealthState, KeyEvent, PinyinCode, PinyinResult, SelectKey,
};
use pinshuo_proto::{feature, label, Capability};

use crate::ime::{Ime, ImeContext};
use crate::keymap;

/// Default candidate page size (protocol: 0 means the default of 5).
pub const DEFAULT_PAGE_SIZE: u32 = 5;
/// Upper limit on the number of input method sessions kept at once. When exceeded, sessions that are not composing are evicted first.
const MAX_SESSIONS: usize = 32;

/// A single business rejection: an error code plus fixed descriptive text. The text contains no user input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rejection {
    pub code: ErrorCode,
    pub message: &'static str,
}

impl Rejection {
    const fn new(code: ErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}

impl From<Rejection> for EngineError {
    fn from(r: Rejection) -> Self {
        EngineError {
            code: r.code as i32,
            message: r.message.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Deep candidate paging: how many pages may be read ahead (decision 0018). 0 means the deep paging capability is not declared, and key presses return all candidates.
    /// When greater than 0, key presses and selections return only the first page, and deeper candidates are read through `pinyin_candidates` (in-process librime, so reading deeper only fetches a few more items).
    pub candidate_depth_pages: u32,
    /// Engine identifier, written into the capability declaration, e.g. `wanxiang`.
    pub engine_id: String,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            candidate_depth_pages: 0,
            engine_id: "wanxiang".to_string(),
        }
    }
}

/// Health status of the backend. `detail` is a fixed explanation for humans and contains no user input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Health {
    /// Starting (initializing, deploying the scheme).
    Starting,
    Ready,
    /// Startup failed.
    Failed(String),
    /// Missing dependency: no librime, or the Wanxiang scheme files cannot be found.
    DependencyMissing(String),
}

struct Sess {
    ime_id: u64,
    /// Snapshot number of the most recent candidate snapshot returned to the caller. 0 means there is no valid snapshot.
    snapshot: u64,
    /// Number of candidates in that snapshot.
    candidates: usize,
    composing: bool,
    /// The pre-edit (as is), candidates and page size most recently returned to the caller. When deep paging, it checks that "the same table, only appended to".
    /// `candidates` is still the total count of the full table in the engine; selection indexes are computed against the full table.
    preedit: String,
    sent: Vec<String>,
    page_size: u32,
}

struct State {
    sessions: HashMap<String, Sess>,
}

pub struct Engine {
    config: EngineConfig,
    ime: Mutex<Option<Arc<dyn Ime>>>,
    health: Mutex<Health>,
    state: Mutex<State>,
    next_snapshot: AtomicU64,
}

impl Engine {
    /// Creates a new engine. The input method is not attached yet, so the health status is starting, and pinyin requests return ENGINE_UNAVAILABLE.
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            ime: Mutex::new(None),
            health: Mutex::new(Health::Starting),
            state: Mutex::new(State {
                sessions: HashMap::new(),
            }),
            next_snapshot: AtomicU64::new(1),
        }
    }

    /// Attaches an already started input method; the status becomes ready.
    pub fn attach(&self, ime: Arc<dyn Ime>) {
        *lock(&self.ime) = Some(ime);
        *lock(&self.health) = Health::Ready;
    }

    pub fn set_health(&self, health: Health) {
        *lock(&self.health) = health;
    }

    pub fn health_state(&self) -> Health {
        lock(&self.health).clone()
    }

    pub fn capabilities(&self) -> GetCapabilitiesResponse {
        GetCapabilitiesResponse::new(self.config.engine_id.clone())
            .with_engine_version(env!("CARGO_PKG_VERSION"))
            .with_label(label::KIND, "ime")
            .with_capability(Capability::Pinyin)
            .with_feature_if(self.config.candidate_depth_pages > 0, feature::CANDIDATE_DEPTH)
    }

    pub fn health(&self) -> GetHealthResponse {
        let (state, reason, detail) = match self.health_state() {
            Health::Starting => (
                HealthState::Unavailable,
                HealthReason::Starting,
                "Wanxiang scheme is being deployed".to_string(),
            ),
            Health::Ready => (HealthState::Ready, HealthReason::None, String::new()),
            Health::Failed(detail) => (HealthState::Unavailable, HealthReason::Failed, detail),
            Health::DependencyMissing(detail) => (
                HealthState::Unavailable,
                HealthReason::DependencyMissing,
                detail,
            ),
        };
        GetHealthResponse {
            state: state as i32,
            reason: reason as i32,
            detail,
        }
    }

    /// Returns the input method only when ready; otherwise ENGINE_UNAVAILABLE.
    fn ready(&self) -> Result<Arc<dyn Ime>, Rejection> {
        if self.health_state() != Health::Ready {
            return Err(Rejection::new(
                ErrorCode::EngineUnavailable,
                "Wanxiang engine is not ready",
            ));
        }
        lock(&self.ime)
            .clone()
            .ok_or(Rejection::new(ErrorCode::EngineUnavailable, "Wanxiang engine is not ready"))
    }

    // -----------------------------------------------------------------------
    // Pinyin
    // -----------------------------------------------------------------------

    /// Key press. With no composition, only letters can start one; other keys are handed back to the frontend.
    pub fn pinyin_key(
        &self,
        session_id: &str,
        key: Option<&KeyEvent>,
        page_size: u32,
    ) -> Result<PinyinResult, Rejection> {
        let ime = self.ready()?;
        require_session(session_id)?;
        let key = key.ok_or(Rejection::new(ErrorCode::InvalidRequest, "missing key"))?;
        if !(1..=254).contains(&key.virtual_key) {
            return Err(Rejection::new(
                ErrorCode::InvalidKey,
                "virtual_key is not in 1 to 254",
            ));
        }
        let page_size = effective_page_size(page_size)?;

        let modifiers = key.modifiers.unwrap_or_default();
        if modifiers.control || modifiers.alt || modifiers.meta {
            return Ok(unhandled());
        }
        let Some((code, mask)) = keymap::rime_key(key.virtual_key, modifiers.shift) else {
            return Ok(unhandled());
        };

        let mut st = lock(&self.state);
        let was_composing = st.sessions.get(session_id).is_some_and(|s| s.composing);
        if !was_composing && !keymap::starts_composition(key.virtual_key) {
            return Ok(unhandled());
        }
        let ime_id = self.ensure_session(&mut st, ime.as_ref(), session_id)?;

        let handled = ime.process_key(ime_id, code, mask);
        let commit = ime.take_commit(ime_id);
        let context = ime.context(ime_id).filter(|c| c.composing);
        let sess = st.sessions.get_mut(session_id).expect("session was just confirmed to exist");
        Ok(self.outcome(sess, was_composing, handled, commit, context, page_size))
    }

    /// Selects a candidate. `index` is the index within the snapshot (starting from 0), independent of paging.
    pub fn pinyin_select(
        &self,
        session_id: &str,
        snapshot: u64,
        index: u32,
        select_key: i32,
    ) -> Result<PinyinResult, Rejection> {
        let ime = self.ready()?;
        require_session(session_id)?;
        if select_key != SelectKey::Space as i32 && select_key != SelectKey::Digit as i32 {
            return Err(Rejection::new(
                ErrorCode::InvalidRequest,
                "select_key is not set or has an invalid value",
            ));
        }

        let mut st = lock(&self.state);
        let sess = match st.sessions.get_mut(session_id) {
            Some(s) if s.composing && s.snapshot != 0 => s,
            _ => {
                return Err(Rejection::new(
                    ErrorCode::StaleSnapshot,
                    "snapshot does not belong to this session, or the composition has ended",
                ))
            }
        };
        if sess.snapshot != snapshot {
            return Err(Rejection::new(ErrorCode::StaleSnapshot, "snapshot has been replaced"));
        }
        if index as usize >= sess.candidates {
            return Err(Rejection::new(
                ErrorCode::InvalidCandidate,
                "index is out of the candidate range",
            ));
        }
        if !ime.select(sess.ime_id, index as usize) {
            return Err(Rejection::new(
                ErrorCode::InvalidCandidate,
                "the engine does not accept this candidate",
            ));
        }
        let mut commit = ime.take_commit(sess.ime_id);
        let mut context = ime.context(sess.ime_id).filter(|c| c.composing);
        // librime's partial selection does not commit; the selected text stays at the start of the pre-edit. Extract it and commit it on the spot, and replay the remaining pinyin into a clean composition.
        if commit.is_none() {
            if let Some(ctx) = context.as_ref().filter(|c| c.sel_start > 0) {
                let (confirmed, rest) = split_confirmed(ctx);
                ime.clear(sess.ime_id);
                for ch in rest.chars() {
                    ime.process_key(sess.ime_id, ch as u32, 0);
                }
                // The replay should not produce a commit; if it does, discard it so it is not mistaken for this call's result next time.
                let _ = ime.take_commit(sess.ime_id);
                commit = Some(confirmed);
                context = ime.context(sess.ime_id).filter(|c| c.composing);
            }
        }
        Ok(self.outcome(sess, true, true, commit, context, DEFAULT_PAGE_SIZE))
    }

    pub fn supports_candidate_depth(&self) -> bool {
        self.config.candidate_depth_pages > 0
    }

    /// Deep candidate paging (decision 0018): read-only. The snapshot must be the session's current one, and librime's candidate table must be unchanged (same pre-edit, and what was returned before is its prefix),
    /// only then returns the first `pages` pages (not exceeding `candidate_depth_pages`); otherwise the composition is treated as changed, and STALE_SNAPSHOT is returned.
    pub fn pinyin_candidates(
        &self,
        session_id: &str,
        snapshot: u64,
        pages: u32,
    ) -> Result<CandidateList, Rejection> {
        let ime = self.ready()?;
        require_session(session_id)?;
        let stale = Rejection::new(
            ErrorCode::StaleSnapshot,
            "snapshot does not belong to this session, has been replaced, or the composition has ended",
        );
        let mut st = lock(&self.state);
        let Some(sess) = st
            .sessions
            .get_mut(session_id)
            .filter(|s| s.composing && s.snapshot != 0 && s.snapshot == snapshot)
        else {
            return Err(stale);
        };
        let Some(ctx) = ime.context(sess.ime_id).filter(|c| c.composing) else {
            return Err(stale);
        };
        if ctx.preedit != sess.preedit || !ctx.candidates.starts_with(&sess.sent) {
            return Err(stale);
        }
        let cap = self.config.candidate_depth_pages.max(1);
        let pages = if pages == 0 { cap } else { pages.min(cap) };
        // Not fewer than already returned: the earlier part must match exactly.
        let take = (pages as usize * sess.page_size as usize).max(sess.sent.len());
        let texts: Vec<String> = ctx.candidates.into_iter().take(take).collect();
        sess.sent = texts.clone();
        Ok(CandidateList {
            snapshot,
            texts,
            page_size: sess.page_size,
            consumed_lens: Vec::new(),
        })
    }

    /// Reset: clears this session's composition, and its candidate snapshot becomes invalid. Other sessions are not affected.
    pub fn pinyin_reset(&self, session_id: &str) -> Result<(), Rejection> {
        require_session(session_id)?;
        let mut st = lock(&self.state);
        let Some(sess) = st.sessions.get_mut(session_id) else {
            return Ok(());
        };
        if let Some(ime) = lock(&self.ime).clone() {
            ime.clear(sess.ime_id);
        }
        sess.composing = false;
        sess.snapshot = 0;
        sess.candidates = 0;
        Ok(())
    }

    /// Gets (or creates) the input method session for this `session_id`. When there are too many sessions, sessions that are not composing are evicted first.
    fn ensure_session(
        &self,
        st: &mut MutexGuard<'_, State>,
        ime: &dyn Ime,
        session_id: &str,
    ) -> Result<u64, Rejection> {
        if let Some(s) = st.sessions.get(session_id) {
            return Ok(s.ime_id);
        }
        if st.sessions.len() >= MAX_SESSIONS {
            let idle: Vec<String> = st
                .sessions
                .iter()
                .filter(|(_, s)| !s.composing)
                .map(|(k, _)| k.clone())
                .collect();
            for key in idle {
                if let Some(s) = st.sessions.remove(&key) {
                    ime.destroy_session(s.ime_id);
                }
            }
        }
        let ime_id = ime.create_session().ok_or(Rejection::new(
            ErrorCode::EngineUnavailable,
            "failed to create input method session",
        ))?;
        st.sessions.insert(
            session_id.to_string(),
            Sess {
                ime_id,
                snapshot: 0,
                candidates: 0,
                composing: false,
                preedit: String::new(),
                sent: Vec::new(),
                page_size: DEFAULT_PAGE_SIZE,
            },
        );
        Ok(ime_id)
    }

    /// Translates the input method state after a key press or selection into a protocol result, and updates the session record.
    fn outcome(
        &self,
        sess: &mut Sess,
        was_composing: bool,
        handled: bool,
        commit: Option<String>,
        context: Option<ImeContext>,
        page_size: u32,
    ) -> PinyinResult {
        match (commit, context) {
            // There is committed text. If the composition still exists (something remains after the commit), include the remaining pre-edit and new candidates.
            (Some(text), context) => {
                sess.composing = context.is_some();
                let mut result = match context {
                    Some(ctx) => self.composing_result(sess, ctx, page_size),
                    None => {
                        sess.snapshot = 0;
                        sess.candidates = 0;
                        PinyinResult::default()
                    }
                };
                result.code = PinyinCode::Committed as i32;
                result.commit_text = text;
                result
            }
            // The composition still exists. The engine did not handle this key and the composition was already there: hand it back to the frontend; the composition and snapshot are unchanged.
            (None, Some(ctx)) => {
                if !handled && was_composing {
                    return unhandled();
                }
                sess.composing = true;
                self.composing_result(sess, ctx, page_size)
            }
            // The composition is gone and there is no committed text: cancelled (backspace emptied it, or Esc). If there was no composition to begin with, the key was not handled.
            (None, None) => {
                sess.composing = false;
                sess.snapshot = 0;
                sess.candidates = 0;
                if was_composing {
                    PinyinResult {
                        code: PinyinCode::Cancelled as i32,
                        ..Default::default()
                    }
                } else {
                    unhandled()
                }
            }
        }
    }

    /// Result for an in-progress composition: allocates a new snapshot and records the candidate count.
    fn composing_result(&self, sess: &mut Sess, ctx: ImeContext, page_size: u32) -> PinyinResult {
        let snapshot = self.next_snapshot.fetch_add(1, Ordering::SeqCst);
        sess.snapshot = snapshot;
        sess.candidates = ctx.candidates.len();
        // Deep paging on: include only the first page; deeper ones are read by `pinyin_candidates`. Off: include the full table.
        let texts: Vec<String> = if self.config.candidate_depth_pages > 0 {
            ctx.candidates.iter().take(page_size as usize).cloned().collect()
        } else {
            ctx.candidates
        };
        sess.preedit = ctx.preedit.clone();
        sess.sent = texts.clone();
        sess.page_size = page_size;
        PinyinResult {
            code: PinyinCode::Composing as i32,
            commit_text: String::new(),
            // librime inserts spaces between syllables; the protocol pre-edit contains only letters and apostrophes, so they are replaced with apostrophes (same single byte, cursor unchanged).
            preedit: ctx.preedit.replace(' ', "'"),
            cursor: ctx.cursor,
            candidates: Some(CandidateList {
                snapshot,
                texts,
                page_size,
                // Empty means each candidate consumes the whole pre-edit (protocol convention). On a partial selection, Wanxiang replays the remaining pinyin itself,
                // so the Gateway does not need to align it.
                consumed_lens: Vec::new(),
            }),
        }
    }
}

/// Splits the pre-edit after a partial selection into "selected text" and "remaining pinyin" (keeps only letters and apostrophes; the spaces librime added are dropped).
fn split_confirmed(ctx: &ImeContext) -> (String, String) {
    let mut at = (ctx.sel_start as usize).min(ctx.preedit.len());
    // If the offset falls in the middle of a character, back up to the boundary so that the character is not cut.
    while !ctx.preedit.is_char_boundary(at) {
        at -= 1;
    }
    let (confirmed, rest) = ctx.preedit.split_at(at);
    let rest: String = rest
        .chars()
        .filter(|c| c.is_ascii_alphabetic() || *c == '\'')
        .collect();
    (confirmed.to_string(), rest)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // No panic occurs while the lock is held; even if it is poisoned, the state is still taken, so one panic does not take down the whole backend.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn require_session(session_id: &str) -> Result<(), Rejection> {
    if session_id.is_empty() {
        return Err(Rejection::new(
            ErrorCode::InvalidRequest,
            "session_id must not be empty",
        ));
    }
    Ok(())
}

fn effective_page_size(requested: u32) -> Result<u32, Rejection> {
    match requested {
        0 => Ok(DEFAULT_PAGE_SIZE),
        1..=9 => Ok(requested),
        _ => Err(Rejection::new(
            ErrorCode::InvalidRequest,
            "candidate page size must be between 0 and 9",
        )),
    }
}

fn unhandled() -> PinyinResult {
    PinyinResult {
        code: PinyinCode::Unhandled as i32,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(preedit: &str, sel_start: u32) -> ImeContext {
        ImeContext {
            preedit: preedit.to_string(),
            cursor: preedit.len() as u32,
            sel_start,
            page_size: 5,
            composing: true,
            candidates: vec!["x".to_string()],
        }
    }

    #[test]
    fn split_confirmed_separates_chosen_text_from_remaining_pinyin() {
        let (done, rest) = split_confirmed(&ctx("拟好ma", 6));
        assert_eq!(done, "拟好");
        assert_eq!(rest, "ma");
    }

    #[test]
    fn split_confirmed_drops_the_spaces_librime_adds() {
        let (done, rest) = split_confirmed(&ctx("你hao ma", 3));
        assert_eq!(done, "你");
        assert_eq!(rest, "haoma");
    }

    #[test]
    fn split_confirmed_keeps_typed_apostrophes() {
        let (_, rest) = split_confirmed(&ctx("你xi'an", 3));
        assert_eq!(rest, "xi'an");
    }

    #[test]
    fn split_confirmed_never_cuts_inside_a_character() {
        // Offset 4 falls in the middle of the second character (3 bytes each): back up to the boundary.
        let (done, rest) = split_confirmed(&ctx("你好ma", 4));
        assert_eq!(done, "你");
        assert_eq!(rest, "ma", "the part that falls inside a Chinese character is dropped, leaving only the pinyin");
    }

    #[test]
    fn composing_result_writes_syllable_separators_as_apostrophes() {
        let engine = Engine::new(EngineConfig::default());
        let mut sess = Sess {
            ime_id: 1,
            snapshot: 0,
            candidates: 0,
            composing: false,
            preedit: String::new(),
            sent: Vec::new(),
            page_size: DEFAULT_PAGE_SIZE,
        };
        let result = engine.composing_result(&mut sess, ctx("ni hao ma", 0), 5);
        assert_eq!(result.preedit, "ni'hao'ma");
        assert_eq!(result.cursor, 9, "byte count is unchanged before and after the replacement, so the cursor does not move");
    }
}
