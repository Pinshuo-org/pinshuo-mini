//! Sessions: the session IDs assigned by the Gateway, the session table, the relation to frontend connections, and release.
//!
//! - A session ID is 16 random bytes in hex (from `/dev/urandom`), and cannot be guessed. It is also used as the backend's session ID,
//!   which the backend uses to decide which session owns a pinyin composition, so two frontend sessions are always distinct and invisible to each other.
//! - Each session has its own pinyin composition, isolated from the others.
//! - The only entry point for release is [`release`]. CloseSession, a frontend connection disconnecting (via [`connection_closed`]), and service shutdown
//!   all go through it: first the session is removed from the session table (so it can no longer be found), then its pinyin composition is reset on the backend.
//! - If the reset fails (backend unavailable or timed out), the session ID is recorded in orphans; it is retried before any later pinyin call,
//!   so the backend never keeps the composition of a closed session (which would affect other sessions).
//!
//! Connections and sessions: a session records the frontend connection that opened it. When the connection drops, all of its sessions are released.
//! When the service shuts down, the session table enters the "closing" state and accepts no new sessions, so a session opened during shutdown is not missed.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::Gateway;
use tokio::sync::Mutex as AsyncMutex;

use super::error::Failure;
use super::pinyin::{self, Composition};

/// The ID of one frontend connection. Assigned by the transport layer when the connection is accepted, starting from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ConnId(pub u64);

/// Session table: session ID to session, plus a "closing" flag. Both are under the same lock, so no new session is missed during shutdown.
#[derive(Default)]
struct Table {
    closing: bool,
    sessions: HashMap<String, Arc<Session>>,
}

/// Shared service state: the Gateway, the session table, pending resets to retry, and connection IDs.
pub(crate) struct Core {
    pub gateway: Arc<Gateway>,
    table: Mutex<Table>,
    /// Session IDs whose pinyin reset failed at release time; retried before any later pinyin call.
    orphans: Mutex<Vec<String>>,
    next_connection: AtomicU64,
}

impl Core {
    pub fn new(gateway: Arc<Gateway>) -> Arc<Self> {
        Arc::new(Self {
            gateway,
            table: Mutex::new(Table::default()),
            orphans: Mutex::new(Vec::new()),
            next_connection: AtomicU64::new(1),
        })
    }

    pub fn next_connection(&self) -> ConnId {
        ConnId(self.next_connection.fetch_add(1, Ordering::Relaxed))
    }

    /// Puts a session into the session table. Returns false while the service is shutting down; the session is not added.
    pub fn insert(&self, session: Arc<Session>) -> bool {
        let mut table = locked(&self.table);
        if table.closing {
            return false;
        }
        table.sessions.insert(session.id.clone(), session);
        true
    }

    pub fn get(&self, id: &str) -> Option<Arc<Session>> {
        locked(&self.table).sessions.get(id).cloned()
    }

    /// Removes a session from the session table. Any later lookup fails to find it.
    pub fn remove(&self, id: &str) -> Option<Arc<Session>> {
        locked(&self.table).sessions.remove(id)
    }

    /// Enters the closing state and removes all sessions. No new sessions are accepted afterwards.
    pub fn close_all(&self) -> Vec<Arc<Session>> {
        let mut table = locked(&self.table);
        table.closing = true;
        table.sessions.drain().map(|(_, s)| s).collect()
    }

    /// Removes all sessions that belong to one connection.
    fn take_connection(&self, conn: ConnId) -> Vec<Arc<Session>> {
        let mut table = locked(&self.table);
        let ids: Vec<String> = table
            .sessions
            .values()
            .filter(|s| s.connection == conn)
            .map(|s| s.id.clone())
            .collect();
        ids.iter()
            .filter_map(|id| table.sessions.remove(id))
            .collect()
    }

    pub fn push_orphan(&self, id: String) {
        locked(&self.orphans).push(id);
    }

    pub fn take_orphans(&self) -> Vec<String> {
        std::mem::take(&mut *locked(&self.orphans))
    }

    pub fn requeue_orphans(&self, ids: Vec<String>) {
        locked(&self.orphans).extend(ids);
    }
}

/// One frontend session.
pub(crate) struct Session {
    /// The session ID assigned by the Gateway, also the backend's session ID.
    pub id: String,
    /// The connection that opened the session. The session is released when that connection drops.
    pub connection: ConnId,
    /// Session state. Pinyin calls all run under this lock, so requests for the same session are processed in order.
    pub state: AsyncMutex<SessionState>,
}

pub(crate) struct SessionState {
    /// Released. Requests after release return UNKNOWN_SESSION.
    pub closed: bool,
    /// Pinyin composition. None means there is no composition.
    pub composition: Option<Composition>,
    /// The backend may still hold this session's composition (a call failed, timed out, or the composition was discarded); reset it before the next pinyin use.
    pub needs_reset: bool,
    /// True: a composition was discarded and the frontend has not been told yet. It is delivered by the next successful key or selection result (`composition_lost`),
    /// and cleared once delivered, so it is reported only once. Also cleared when the frontend resets on its own.
    pub lost_notice: bool,
}

impl Session {
    pub fn new(id: String, connection: ConnId) -> Arc<Self> {
        Arc::new(Self {
            id,
            connection,
            state: AsyncMutex::new(SessionState {
                closed: false,
                composition: None,
                needs_reset: false,
                lost_notice: false,
            }),
        })
    }
}

/// Generates a session ID: 16 random bytes in hex. If the random source cannot be read, an internal error is returned rather than falling back to a predictable ID.
pub(crate) fn new_session_id() -> Result<String, Failure> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Failure::internal("cannot read the random source; the session was not opened"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Releases a session: resets its pinyin composition on the backend. The caller should already have removed it from the session table.
///
/// Holds the session's state lock, so requests in progress finish first (their backend calls have timeouts, so the wait is bounded).
/// If the backend call fails, the session is recorded in orphans and retried later.
pub(crate) async fn release(core: &Core, session: &Session) {
    let mut st = session.state.lock().await;
    if st.closed {
        return;
    }
    st.closed = true;
    let held = st.composition.take().is_some() || st.needs_reset;
    st.needs_reset = false;
    // The session is already closed, so no one will receive this composition-lost notice.
    st.lost_notice = false;
    if held && pinyin::release_engine(core, &session.id).await.is_err() {
        core.push_orphan(session.id.clone());
    }
}

/// Frontend connection dropped: releases all sessions this connection opened. Release happens in the background and does not block closing the connection.
pub(crate) fn connection_closed(core: &Arc<Core>, conn: ConnId) {
    let sessions = core.take_connection(conn);
    if sessions.is_empty() {
        return;
    }
    // Connection closing happens inside the runtime; without a runtime (the process is exiting) release can only be abandoned, and the backend ends together with the process.
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    for session in sessions {
        let core = core.clone();
        runtime.spawn(async move { release(&core, &session).await });
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Code holding the lock never panics; even if it is poisoned, the table contents are still valid, so take them directly.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
