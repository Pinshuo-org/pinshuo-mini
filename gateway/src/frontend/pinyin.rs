//! Pinyin session: the composition state kept by the Gateway, candidate paging and highlight, and the calls to the pinyin backend and mapping of its results.
//!
//! Conventions shared with `protocol/client/client.proto`:
//! - Each candidate page holds [`PAGE_SIZE`](5) candidates, decided by the Gateway and echoed in `CandidatePage.page_size`. The engine returns the full table; paging is done here.
//! - The candidate state (snapshot, full table, highlight) is kept by the Gateway; the frontend never touches the engine snapshot. Selection uses the in-page index `index_in_page`,
//!   which the Gateway converts to a full-table index and passes to the engine's `PinyinSelect` (together with the snapshot).
//! - Highlight: the Gateway records a full-table index. Up/down movement does not wrap; moving past the end of a page turns to the next page. Paging (PgUp, PgDn or `PinyinPage`)
//!   moves the highlight to the first item of the new page. Space commits the highlighted item.
//! - Digits 1 to 5 commit the corresponding item on the current page. If the page has no such candidate, the digit is swallowed: the composition is unchanged and COMPOSING is returned.
//!   Digits 0 and 6 to 9 return UNHANDLED during a composition and are handed back to the application.
//! - Space, digit keys, PgUp, PgDn, Up and Down are handled by the Gateway only during a composition and are not sent to the engine (the engine does not accept space, digit or paging keys).
//!   Without a composition they return UNHANDLED and do not call the backend.
//! - If any of Shift, Ctrl, Alt or Meta is pressed: returns UNHANDLED and the composition is unchanged (the application handles it).
//! - A letter starts a composition when there is none and is forwarded to the engine. Backspace, Esc and other keys are forwarded to the engine during a composition; without one they return UNHANDLED.
//!
//! Failures and status:
//! - Backend unavailable, timed out or disconnected: returns CAPABILITY_UNAVAILABLE and the session's composition is discarded. The frontend should clear the preedit and hand the key back.
//!   After pinyin returns CAPABILITY_UNAVAILABLE, the session's composition on the Gateway is always empty.
//! - A composition belongs to one backend connection (`Link`: registration index, supervision generation and backend generation). When the connection drops, changes generation, the transport is rebuilt,
//!   the backend is observed as unavailable, or the capability is unavailable, the composition is already lost because it no longer matches the current connection. It is checked on entering the session (`enter`), after obtaining the backend handle
//!   (`prepare`) and after the engine replies (`still_linked`). When a loss is found, the original composition is not continued; instead it returns
//!   CAPABILITY_UNAVAILABLE (the composition is discarded), and the key is handed back to the application.
//! - If the backend restarts between two frontend calls, faster than the health-check period, the Gateway records no disconnect; only the transport connection is transparently rebuilt by tonic,
//!   and the backend generation increments. So when a composition exists and pinyin is available, `enter` first does one `GetHealth` probe: if the connection the probe goes through has been rebuilt,
//!   the comparison detects that the composition has been lost.
//! - Each time a composition is discarded, a "pending notice" (`lost_notice`) is recorded and delivered via `composition_lost` in the next successful key or selection result,
//!   and only once. The frontend clears the preedit on receiving it.
//! - Error text returned by the engine is not forwarded; only the fixed descriptions here are used, so content does not leak into logs or the frontend.

use crate::gateway::Link;
use crate::{BackendHandle, CallError, Capability};
use pinshuo_proto::client::{self as pb, PageDirection, PinyinOutcome};
use pinshuo_proto::engine::{
    self as eng, pinyin_key_response, pinyin_reset_response, pinyin_select_response, ErrorCode,
    SelectKey,
};
use tokio::sync::MutexGuard;

use super::error::Failure;
use super::session::{Core, Session, SessionState};

/// Candidate page size. A Gateway constant, passed to the engine with every key request and echoed in `CandidatePage.page_size`.
pub(crate) const PAGE_SIZE: usize = 5;

const VK_SPACE: u32 = 0x20;
const VK_PRIOR: u32 = 0x21; // PgUp
const VK_NEXT: u32 = 0x22; // PgDn
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_DIGIT_0: u32 = 0x30;
const VK_DIGIT_1: u32 = 0x31;
const VK_DIGIT_5: u32 = 0x35;
const VK_DIGIT_6: u32 = 0x36;
const VK_DIGIT_9: u32 = 0x39;
const VK_LETTER_A: u32 = 0x41;
const VK_LETTER_Z: u32 = 0x5A;

/// Pinyin composition: a composition as seen by the Gateway. Corresponds one-to-one with the engine's composition (drift is managed by `needs_reset`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Composition {
    /// The engine's candidate snapshot number. Echoed back on selection.
    pub snapshot: u64,
    /// Preedit: pinyin letters not yet committed.
    pub preedit: String,
    /// Cursor position within the preedit, given by the engine and returned to the frontend unchanged.
    pub cursor: u32,
    /// Full candidate table.
    pub texts: Vec<String>,
    /// Full-table index of the highlighted item. Its page is the current page; 0 for an empty table.
    pub highlight: usize,
    /// The backend connection in use when the composition was created. Once the connection changes, the composition is lost (see `sync_link`).
    pub link: Link,
}

impl Composition {
    fn page_count(&self) -> usize {
        self.texts.len().div_ceil(PAGE_SIZE)
    }

    fn page_index(&self) -> usize {
        self.highlight / PAGE_SIZE
    }

    /// Full-table index = start of the current page + in-page index. Returns None if the in-page index is beyond the current page's candidates.
    fn index_in_page(&self, row: usize) -> Option<usize> {
        let index = self.page_index() * PAGE_SIZE + row;
        (index < self.texts.len()).then_some(index)
    }

    /// Moves the highlight up without wrapping. Moving past the first item turns to the previous page. Returns whether the state changed.
    fn move_up(&mut self) -> bool {
        if self.highlight == 0 {
            return false;
        }
        self.highlight -= 1;
        true
    }

    /// Moves the highlight down without wrapping. Moving past the last item turns to the next page. Returns whether the state changed.
    fn move_down(&mut self) -> bool {
        if self.highlight + 1 >= self.texts.len() {
            return false;
        }
        self.highlight += 1;
        true
    }

    /// Previous page: the highlight moves to the first item of the previous page. Unchanged if already on the first page.
    fn page_up(&mut self) -> bool {
        let page = self.page_index();
        if page == 0 {
            return false;
        }
        self.highlight = (page - 1) * PAGE_SIZE;
        true
    }

    /// Next page: the highlight moves to the first item of the next page. Unchanged if already on the last page.
    fn page_down(&mut self) -> bool {
        let page = self.page_index();
        if page + 1 >= self.page_count() {
            return false;
        }
        self.highlight = (page + 1) * PAGE_SIZE;
        true
    }

    /// The candidate page for the current page, used for `CandidatePage`.
    fn candidate_page(&self) -> pb::CandidatePage {
        let start = (self.page_index() * PAGE_SIZE).min(self.texts.len());
        let end = (start + PAGE_SIZE).min(self.texts.len());
        pb::CandidatePage {
            snapshot: self.snapshot,
            page_index: self.page_index() as u32,
            page_count: self.page_count() as u32,
            page_size: PAGE_SIZE as u32,
            total: self.texts.len() as u32,
            texts: self.texts[start..end].to_vec(),
            highlight_in_page: (self.highlight % PAGE_SIZE) as u32,
        }
    }
}

// ---------------------------------------------------------------------------
// External entry points: one function per RPC. The session's state lock is acquired inside the function and held until it returns.
// ---------------------------------------------------------------------------

/// Pinyin key.
pub(crate) async fn key(
    core: &Core,
    session: &Session,
    key: Option<pb::KeyEvent>,
) -> Result<pb::PinyinResult, Failure> {
    // A missing key is a request error; it is checked before the state check, without taking the session's state lock.
    let key = key.ok_or_else(|| Failure::invalid_request("missing key"))?;
    if !(1..=254).contains(&key.virtual_key) {
        return Err(Failure::invalid_request("the key's virtual key code is outside 1 to 254"));
    }
    let (mut st, lost) = enter(core, session).await?;
    if lost {
        return Err(Failure::composition_lost());
    }
    let mut result = key_locked(core, session, &mut st, key).await?;
    // The composition-lost notice is delivered with the first successful key result (only once).
    result.composition_lost = take_notice(&mut st);
    Ok(result)
}

/// The body of key handling, run under the session's state lock.
async fn key_locked(
    core: &Core,
    session: &Session,
    st: &mut SessionState,
    key: pb::KeyEvent,
) -> Result<pb::PinyinResult, Failure> {
    let vk = key.virtual_key;
    let m = key.modifiers.unwrap_or_default();
    if m.shift || m.control || m.alt || m.meta {
        return Ok(unhandled(st));
    }

    if st.composition.is_none() {
        // No composition: only a letter starts one and is passed to the engine; other keys do not need the backend.
        if (VK_LETTER_A..=VK_LETTER_Z).contains(&vk) {
            return engine_key(core, session, st, vk).await;
        }
        return Ok(unhandled(st));
    }

    match vk {
        VK_SPACE => {
            let handle = prepare(core, session, st).await?;
            let index = composition(st)?.highlight;
            select_on_engine(core, handle, session, st, index).await
        }
        VK_DIGIT_1..=VK_DIGIT_5 => {
            let handle = prepare(core, session, st).await?;
            let row = (vk - VK_DIGIT_1) as usize;
            let index = composition(st)?.index_in_page(row);
            match index {
                Some(index) => select_on_engine(core, handle, session, st, index).await,
                // This page has no such candidate: the digit is swallowed and the composition is unchanged.
                None => composing(st),
            }
        }
        // Digits 0 and 6 to 9 are not sent to the engine; they are handed back to the application.
        VK_DIGIT_0 | VK_DIGIT_6..=VK_DIGIT_9 => Ok(unhandled(st)),
        VK_UP => navigate(core, session, st, Composition::move_up).await,
        VK_DOWN => navigate(core, session, st, Composition::move_down).await,
        VK_PRIOR => navigate(core, session, st, Composition::page_up).await,
        VK_NEXT => navigate(core, session, st, Composition::page_down).await,
        _ => engine_key(core, session, st, vk).await,
    }
}

/// Paging. Returns STALE_CANDIDATES when there is no composition.
pub(crate) async fn page(
    core: &Core,
    session: &Session,
    direction: PageDirection,
) -> Result<pb::CandidatePage, Failure> {
    let (mut st, lost) = enter(core, session).await?;
    if lost {
        return Err(Failure::composition_lost());
    }
    if direction == PageDirection::Unspecified {
        return Err(Failure::invalid_request("paging direction not specified"));
    }
    if st.composition.is_none() {
        return Err(Failure::stale_candidates());
    }
    prepare(core, session, &mut st).await?;
    let comp = composition_mut(&mut st)?;
    match direction {
        PageDirection::Previous => comp.page_up(),
        _ => comp.page_down(),
    };
    Ok(comp.candidate_page())
}

/// Selection by in-page index. When the snapshot is non-zero it must match the current snapshot.
pub(crate) async fn select(
    core: &Core,
    session: &Session,
    index_in_page: u32,
    snapshot: u64,
) -> Result<pb::PinyinResult, Failure> {
    let (mut st, lost) = enter(core, session).await?;
    if lost {
        return Err(Failure::composition_lost());
    }
    let current = composition(&st)?.snapshot;
    if snapshot != 0 && snapshot != current {
        return Err(Failure::stale_candidates());
    }
    if index_in_page as usize >= PAGE_SIZE {
        return Err(Failure::invalid_candidate());
    }
    let index = composition(&st)?
        .index_in_page(index_in_page as usize)
        .ok_or_else(Failure::invalid_candidate)?;
    let handle = prepare(core, session, &mut st).await?;
    let mut result = select_on_engine(core, handle, session, &mut st, index).await?;
    result.composition_lost = take_notice(&mut st);
    Ok(result)
}

/// Reset: clears the composition. When the backend is unavailable, the composition on the Gateway is still cleared, and the backend's reset is deferred to be done before the next use.
/// Also cleared as usual when the composition was lost, with no error returned: the frontend is going to clear the preedit anyway.
pub(crate) async fn reset(core: &Core, session: &Session) -> Result<(), Failure> {
    let (mut st, _lost) = enter(core, session).await?;
    // The frontend initiated the reset: it has already cleared the preedit, so the composition-lost notice is no longer needed.
    st.lost_notice = false;
    if st.composition.is_none() && !st.needs_reset {
        return Ok(());
    }
    st.composition = None;
    st.needs_reset = true;
    if let Ok(handle) = core.gateway.backend_for(Capability::Pinyin) {
        if engine_reset(&handle, &session.id).await.is_ok() {
            st.needs_reset = false;
        }
    }
    Ok(())
}

/// When a session is released, its composition is reset on the backend. Failures are recorded in orphans by the caller.
pub(crate) async fn release_engine(core: &Core, session_id: &str) -> Result<(), Failure> {
    let handle = pinyin_handle(core)?;
    engine_reset(&handle, session_id).await
}

/// Before each backend call, orphans (pinyin resets that did not succeed at release time) are retried first. They are done in recorded order; the first failure stops the loop,
/// and the rest wait until next time, so one offline backend does not make every call queue up.
pub(crate) async fn retry_orphans(core: &Core) {
    let pending = core.take_orphans();
    if pending.is_empty() {
        return;
    }
    let mut kept: Vec<String> = Vec::new();
    let mut stopped = false;
    for id in pending {
        if stopped {
            kept.push(id);
            continue;
        }
        if release_engine(core, &id).await.is_err() {
            stopped = true;
            kept.push(id);
        }
    }
    core.requeue_orphans(kept);
}

// ---------------------------------------------------------------------------
// Backend calls
// ---------------------------------------------------------------------------

/// Obtains the pinyin backend handle. It is obtained again on every call and is not cached across state changes.
fn pinyin_handle(core: &Core) -> Result<BackendHandle, Failure> {
    core.gateway
        .backend_for(Capability::Pinyin)
        .map_err(|err| Failure::unavailable(&err.to_string()))
}

/// Preparation before a call: retry orphans first, confirm pinyin is available, confirm the composition belongs to the current connection, and reset the session's own composition first if needed.
///
/// If any step fails, the composition is discarded (later keys are handed back to the application by the frontend).
async fn prepare(
    core: &Core,
    session: &Session,
    st: &mut SessionState,
) -> Result<BackendHandle, Failure> {
    retry_orphans(core).await;
    let handle = match pinyin_handle(core) {
        Ok(handle) => handle,
        Err(failure) => return Err(fail(st, failure)),
    };
    // Retrying orphans may have waited on the backend, and the connection may have changed generation: the composition does not belong to the new connection, so it is discarded and the frontend is notified.
    if sync_link(st, Some(handle.link())) {
        return Err(Failure::composition_lost());
    }
    if st.needs_reset {
        if let Err(failure) = engine_reset(&handle, &session.id).await {
            return Err(fail(st, failure));
        }
        st.needs_reset = false;
    }
    Ok(handle)
}

async fn engine_key(
    core: &Core,
    session: &Session,
    st: &mut SessionState,
    vk: u32,
) -> Result<pb::PinyinResult, Failure> {
    let handle = prepare(core, session, st).await?;
    let link = handle.link();
    let mut client = handle.client();
    let request = eng::PinyinKeyRequest {
        session_id: session.id.clone(),
        key: Some(eng::KeyEvent {
            virtual_key: vk,
            modifiers: None,
        }),
        candidate_page_size: PAGE_SIZE as u32,
    };
    // Record needs_reset before the await: if the frontend cancels the request before the backend answers (the future is dropped),
    // the backend may already have started a composition; keeping needs_reset=true lets the engine be cleaned up on the next call or when the session is released.
    let prev_needs_reset = st.needs_reset;
    st.needs_reset = true;
    let reply = match handle.call(client.pinyin_key(request)).await {
        Ok(reply) => reply.into_inner(),
        Err(err) => return Err(fail(st, call_failure(&err))),
    };
    if !still_linked(core, link) {
        discard(st);
        return Err(Failure::composition_lost());
    }
    match reply.outcome {
        Some(pinyin_key_response::Outcome::Result(result)) => apply_engine_result(st, result, link),
        Some(pinyin_key_response::Outcome::Error(error)) => Err(fail_business(
            st,
            prev_needs_reset,
            engine_failure(error.code),
        )),
        None => Err(fail(st, Failure::internal("backend returned no result"))),
    }
}

/// Selects a candidate on the engine (space or digit key); `index` is a full-table index.
async fn select_on_engine(
    core: &Core,
    handle: BackendHandle,
    session: &Session,
    st: &mut SessionState,
    index: usize,
) -> Result<pb::PinyinResult, Failure> {
    let snapshot = composition(st)?.snapshot;
    let link = handle.link();
    let mut client = handle.client();
    let request = eng::PinyinSelectRequest {
        session_id: session.id.clone(),
        snapshot,
        index: index as u32,
        select_key: SelectKey::Digit as i32,
    };
    // Same as engine_key: record needs_reset first, so that a client cancelling midway cannot leave a composition on the engine that can never be released.
    let prev_needs_reset = st.needs_reset;
    st.needs_reset = true;
    let reply = match handle.call(client.pinyin_select(request)).await {
        Ok(reply) => reply.into_inner(),
        Err(err) => return Err(fail(st, call_failure(&err))),
    };
    if !still_linked(core, link) {
        discard(st);
        return Err(Failure::composition_lost());
    }
    match reply.outcome {
        Some(pinyin_select_response::Outcome::Result(result)) => {
            apply_engine_result(st, result, link)
        }
        Some(pinyin_select_response::Outcome::Error(error)) => Err(fail_business(
            st,
            prev_needs_reset,
            engine_failure(error.code),
        )),
        None => Err(fail(st, Failure::internal("backend returned no result"))),
    }
}

/// Sends PinyinReset to the engine.
async fn engine_reset(handle: &BackendHandle, session_id: &str) -> Result<(), Failure> {
    let mut client = handle.client();
    let request = eng::PinyinResetRequest {
        session_id: session_id.to_string(),
    };
    let reply = handle
        .call(client.pinyin_reset(request))
        .await
        .map_err(|err| call_failure(&err))?
        .into_inner();
    match reply.outcome {
        Some(pinyin_reset_response::Outcome::Result(_)) => Ok(()),
        Some(pinyin_reset_response::Outcome::Error(error)) => Err(engine_failure(error.code)),
        None => Err(Failure::internal("backend returned no result")),
    }
}

/// Only moves the highlight or pages within the composition; does not call the engine. Still checks that the backend is available, to keep the rule "pinyin is available while a composition exists".
async fn navigate(
    core: &Core,
    session: &Session,
    st: &mut SessionState,
    step: fn(&mut Composition) -> bool,
) -> Result<pb::PinyinResult, Failure> {
    prepare(core, session, st).await?;
    let comp = composition_mut(st)?;
    step(comp);
    composing(st)
}

// ---------------------------------------------------------------------------
// Engine result to client result
// ---------------------------------------------------------------------------

/// Writes the engine's result into the session state and returns the result for the frontend.
fn apply_engine_result(
    st: &mut SessionState,
    result: eng::PinyinResult,
    link: Link,
) -> Result<pb::PinyinResult, Failure> {
    let code = eng::PinyinCode::try_from(result.code).unwrap_or(eng::PinyinCode::Unspecified);
    let mut commit_text = String::new();
    match code {
        eng::PinyinCode::Composing | eng::PinyinCode::Committed => {
            if code == eng::PinyinCode::Committed {
                commit_text = result.commit_text.clone();
            }
            if result.preedit.is_empty() {
                st.composition = None;
            } else {
                let Some(list) = result.candidates else {
                    return Err(fail(st, Failure::internal("backend has a preedit but no candidates")));
                };
                if list.page_size as usize != PAGE_SIZE {
                    return Err(fail(
                        st,
                        Failure::internal("backend candidate page size does not match the Gateway"),
                    ));
                }
                st.composition = Some(Composition {
                    snapshot: list.snapshot,
                    preedit: result.preedit,
                    cursor: result.cursor,
                    texts: list.texts,
                    highlight: 0,
                    link,
                });
            }
        }
        eng::PinyinCode::Cancelled => st.composition = None,
        eng::PinyinCode::Unhandled => {}
        eng::PinyinCode::Unspecified => {
            return Err(fail(st, Failure::internal("backend returned an unspecified pinyin result")));
        }
    }
    st.needs_reset = false;
    let outcome = match code {
        eng::PinyinCode::Composing => PinyinOutcome::Composing,
        eng::PinyinCode::Committed => PinyinOutcome::Committed,
        eng::PinyinCode::Cancelled => PinyinOutcome::Cancelled,
        _ => PinyinOutcome::Unhandled,
    };
    Ok(result_of(outcome, commit_text, st.composition.as_ref()))
}

fn result_of(
    code: PinyinOutcome,
    commit_text: String,
    comp: Option<&Composition>,
) -> pb::PinyinResult {
    match comp {
        Some(comp) => pb::PinyinResult {
            code: code as i32,
            commit_text,
            preedit: comp.preedit.clone(),
            cursor: comp.cursor,
            page: Some(comp.candidate_page()),
            composition_lost: false,
        },
        None => pb::PinyinResult {
            code: code as i32,
            commit_text,
            preedit: String::new(),
            cursor: 0,
            page: None,
            composition_lost: false,
        },
    }
}

fn unhandled(st: &SessionState) -> pb::PinyinResult {
    result_of(
        PinyinOutcome::Unhandled,
        String::new(),
        st.composition.as_ref(),
    )
}

fn composing(st: &SessionState) -> Result<pb::PinyinResult, Failure> {
    Ok(result_of(
        PinyinOutcome::Composing,
        String::new(),
        Some(composition(st)?),
    ))
}

// ---------------------------------------------------------------------------
// Error mapping and session state
// ---------------------------------------------------------------------------

/// Engine business error -> client error. The engine's descriptive text is not forwarded.
fn engine_failure(code: i32) -> Failure {
    match ErrorCode::try_from(code).unwrap_or(ErrorCode::Unspecified) {
        ErrorCode::InvalidRequest | ErrorCode::InvalidKey => {
            Failure::invalid_request("backend rejected the request parameters")
        }
        ErrorCode::EngineUnavailable => Failure::unavailable("backend engine is not ready"),
        ErrorCode::InvalidCandidate => Failure::new(
            pinshuo_proto::client::ClientErrorCode::InvalidCandidate,
            "candidate index does not match the backend",
            true,
        ),
        ErrorCode::StaleSnapshot => Failure::new(
            pinshuo_proto::client::ClientErrorCode::StaleCandidates,
            "candidate snapshot has expired",
            true,
        ),
        _ => Failure::internal("backend returned a result that cannot be interpreted"),
    }
}

/// Transport-level failure (timeout, disconnect, connection interrupted, or a gRPC error from the backend) -> capability unavailable.
fn call_failure(err: &CallError) -> Failure {
    Failure::unavailable(&err.to_string())
}

/// State handling on failure: failures that invalidate the composition discard it and mark it as needing a reset.
fn fail(st: &mut SessionState, failure: Failure) -> Failure {
    if failure.invalidates {
        discard(st);
    }
    failure
}

/// Business errors: those that invalidate the composition discard it; those that do not (e.g. parameter errors) restore `needs_reset` to its value before the call.
/// `needs_reset` is already set before the call, in case the request is cancelled midway.
fn fail_business(st: &mut SessionState, prev_needs_reset: bool, failure: Failure) -> Failure {
    if failure.invalidates {
        discard(st);
    } else {
        st.needs_reset = prev_needs_reset;
    }
    failure
}

/// Discards the composition. The backend may still hold it, so it is marked as needing a reset; when a composition was actually discarded, the frontend notice is recorded.
fn discard(st: &mut SessionState) {
    if st.composition.take().is_some() {
        st.lost_notice = true;
    }
    st.needs_reset = true;
}

/// Discards the composition when its connection is not `current`: the connection dropped or changed generation, or the capability is unavailable (`current` is `None`).
/// Returns whether a composition was discarded. Does nothing when there is no composition.
fn sync_link(st: &mut SessionState, current: Option<Link>) -> bool {
    let moved = matches!(&st.composition, Some(comp) if Some(comp.link) != current);
    if moved {
        discard(st);
    }
    moved
}

/// Takes and clears the pending composition-lost notice.
fn take_notice(st: &mut SessionState) -> bool {
    std::mem::take(&mut st.lost_notice)
}

/// Entering the session: takes the state lock and confirms the session has not been released. When a composition exists and pinyin is available, a health probe is done first (see the file header);
/// then any composition that no longer belongs to the current connection is discarded. Returns the state lock and whether the composition was lost on entry.
async fn enter<'a>(
    core: &Core,
    session: &'a Session,
) -> Result<(MutexGuard<'a, SessionState>, bool), Failure> {
    let mut st = session.state.lock().await;
    if st.closed {
        return Err(Failure::unknown_session());
    }
    if st.composition.is_some() && core.gateway.link_for(Capability::Pinyin).is_some() {
        confirm_transport(core).await;
    }
    let lost = sync_link(&mut st, core.gateway.link_for(Capability::Pinyin));
    Ok((st, lost))
}

/// Does one health probe (GetHealth) over the current pinyin connection, with a timeout limit. The result is not used: its purpose is to let the transport connection finish rebuilding
/// before the composition is read (if the backend restarted between two calls, tonic reconnects transparently here and the backend generation increments).
/// If the probe fails, the handle's `call` has already marked pinyin as unavailable, and the following `sync_link` discards the composition.
async fn confirm_transport(core: &Core) {
    let Ok(handle) = core.gateway.backend_for(Capability::Pinyin) else {
        return;
    };
    let mut client = handle.client();
    let _ = handle
        .call(client.get_health(eng::GetHealthRequest {}))
        .await;
}

/// After the engine replies: the pinyin connection is still the one obtained before the call. If not, the reply cannot be confirmed to come from the connection that holds the composition,
/// and the caller discards the composition and returns composition-lost.
fn still_linked(core: &Core, link: Link) -> bool {
    core.gateway.link_for(Capability::Pinyin) == Some(link)
}

fn composition(st: &SessionState) -> Result<&Composition, Failure> {
    st.composition
        .as_ref()
        .ok_or_else(Failure::stale_candidates)
}

fn composition_mut(st: &mut SessionState) -> Result<&mut Composition, Failure> {
    st.composition
        .as_mut()
        .ok_or_else(Failure::stale_candidates)
}
