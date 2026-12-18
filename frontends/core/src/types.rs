//! The core's public data types: pinyin results, candidate pages, call failures, and the state shown to the user.
//!
//! The adapter sees only the types here and does not need to depend on `pinshuo-proto` (the generated protocol code).
//! Field meanings match `protocol/client/client.proto`.

use pinshuo_proto::client as pb;

/// Candidate page. `texts` holds only the current page; the number per page is decided by the Gateway (echoed as `page_size`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CandidatePageView {
    /// Candidate snapshot number. Updated when the composition changes; sent back when picking so the Gateway can tell whether the candidates have expired.
    pub snapshot: u64,
    /// Current page, starting from 0.
    pub page_index: u32,
    /// Total number of pages.
    pub page_count: u32,
    /// Number of candidates per page.
    pub page_size: u32,
    /// Total number of candidates.
    pub total: u32,
    /// Candidate texts on the current page. Contains input: only for display, never logged.
    pub texts: Vec<String>,
    /// Index within the current page of the highlighted item. Space commits this one. 0 when the page is empty.
    pub highlight_in_page: u32,
}

/// Result of a pinyin key (`PinyinOutcome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Unhandled: the key is handed back to the application as is.
    Unhandled,
    /// Composing: the preedit and candidates have been updated.
    Composing,
    /// Cancelled: the composition is cleared; nothing is committed.
    Cancelled,
    /// Committed: `commit_text` is the text to commit.
    Committed,
}

/// Business error codes returned by the Gateway (`ClientErrorCode`). All the ones mini uses are listed; unknown codes map to `Unspecified`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Unspecified,
    InvalidRequest,
    /// The session does not exist or has been closed (for example after a Gateway restart).
    UnknownSession,
    /// Pinyin capability unavailable (backend degraded or unavailable). Keys should be handed back to the application; the session remains valid.
    CapabilityUnavailable,
    /// The candidate snapshot has expired.
    StaleCandidates,
    /// `index_in_page` is beyond the current page.
    InvalidCandidate,
    Internal,
}

impl ErrorCode {
    pub(crate) fn from_proto(code: i32) -> Self {
        match pb::ClientErrorCode::try_from(code) {
            Ok(pb::ClientErrorCode::InvalidRequest) => ErrorCode::InvalidRequest,
            Ok(pb::ClientErrorCode::UnknownSession) => ErrorCode::UnknownSession,
            Ok(pb::ClientErrorCode::CapabilityUnavailable) => ErrorCode::CapabilityUnavailable,
            Ok(pb::ClientErrorCode::StaleCandidates) => ErrorCode::StaleCandidates,
            Ok(pb::ClientErrorCode::InvalidCandidate) => ErrorCode::InvalidCandidate,
            Ok(pb::ClientErrorCode::Internal) => ErrorCode::Internal,
            _ => ErrorCode::Unspecified,
        }
    }
}

/// Two kinds of call failure: the transport layer (cannot connect, timeout, gRPC status error, response missing its result), or an explicit refusal by the Gateway (`ClientError`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Transport,
    Refused,
}

/// A failed call. `detail` contains only the method name, gRPC status code or error code, never input, and can be written to the log directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFailure {
    pub kind: FailureKind,
    /// Meaningful only for `Refused`; `Unspecified` for `Transport`.
    pub code: ErrorCode,
    pub detail: String,
}

impl CallFailure {
    pub fn is_unknown_session(&self) -> bool {
        self.kind == FailureKind::Refused && self.code == ErrorCode::UnknownSession
    }
}

/// Result of `PinyinKey` and `PinyinSelect`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinyinReply {
    pub outcome: Outcome,
    /// Valid only for `Committed`: the text to commit. Contains input.
    pub commit_text: String,
    /// Preedit: the pinyin letters not yet committed. After a partial pick, these are the remaining pinyin. Contains input.
    pub preedit: String,
    /// Cursor position within the preedit, given by the Gateway and used as is.
    pub cursor: u32,
    /// Present only while candidates remain.
    pub page: Option<CandidatePageView>,
    /// The composition is lost on the Gateway (backend disconnected, reconnected or unavailable). When true, clear the local preedit first, then apply this result.
    pub composition_lost: bool,
}

/// Capability snapshot (`GetCapabilities`), used only by the adapter to display status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    /// The client protocol version reported by the Gateway.
    pub protocol_version: u32,
    /// Whether pinyin is currently usable (`AVAILABLE` or `DEGRADED`).
    pub pinyin_usable: bool,
    /// A short description for people; contains no input.
    pub pinyin_detail: String,
}

/// Paging direction (`PageDirection`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageDirection {
    /// Previous page (PgUp).
    Previous,
    /// Next page (PgDn).
    Next,
}

/// Pinyin state drawn for the user: the adapter uses it to draw the preedit and candidate window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PinyinView {
    /// Has a composition. When false, the adapter clears the preedit and candidate window.
    pub composing: bool,
    /// Preedit. Contains input.
    pub preedit: String,
    /// Cursor position within the preedit, taken as is from the Gateway.
    pub cursor: u32,
    /// Current page.
    pub page: CandidatePageView,
}
