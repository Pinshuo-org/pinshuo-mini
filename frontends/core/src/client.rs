//! The `ClientService` calls, with deadlines, returning the core's own types. Corresponds to `pinyin-client.*` in the full version (only pinyin and capabilities are kept).
//!
//! Every call has a deadline: a timeout returns a `Transport` failure. This is what keeps the main thread from hanging.
//! Picking a candidate is the only call that commits text, so its timeout is wider than an ordinary call: once the Gateway has picked and the backend has committed, giving up because of impatience would lose the committed text.
//!
//! The `detail` of the [`CallFailure`] returned on failure contains only the method name and the status or error code, never input.

use std::time::Duration;

use pinshuo_proto::client as pb;
use pinshuo_proto::CLIENT_PROTOCOL_VERSION;
use tonic::{Request, Status};

use crate::connection::{call_with_deadline, Connection};
use crate::types::{
    Capabilities, CallFailure, CandidatePageView, ErrorCode, FailureKind, Outcome, PageDirection,
    PinyinReply,
};

/// Default timeout for ordinary calls.
pub const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_millis(700);
/// Default timeout for the pick call. At least the ordinary-call timeout.
pub const DEFAULT_SELECT_TIMEOUT: Duration = Duration::from_millis(2500);

fn transport(method: &str, status: &Status) -> CallFailure {
    CallFailure {
        kind: FailureKind::Transport,
        code: ErrorCode::Unspecified,
        detail: format!("{method} failed with gRPC status {}", status.code() as i32),
    }
}

fn refused(method: &str, error: &pb::ClientError) -> CallFailure {
    CallFailure {
        kind: FailureKind::Refused,
        code: ErrorCode::from_proto(error.code),
        detail: format!("{method} refused with ClientError code {}", error.code),
    }
}

fn no_outcome(method: &str) -> CallFailure {
    CallFailure {
        kind: FailureKind::Transport,
        code: ErrorCode::Unspecified,
        detail: format!("{method} returned no outcome"),
    }
}

fn outcome_of(code: i32) -> Outcome {
    match pb::PinyinOutcome::try_from(code) {
        Ok(pb::PinyinOutcome::Composing) => Outcome::Composing,
        Ok(pb::PinyinOutcome::Cancelled) => Outcome::Cancelled,
        Ok(pb::PinyinOutcome::Committed) => Outcome::Committed,
        // UNSPECIFIED should not appear (the Gateway must not return it); treating it as unhandled and handing the key back to the application is safer than committing.
        _ => Outcome::Unhandled,
    }
}

fn page_view(page: &pb::CandidatePage) -> CandidatePageView {
    CandidatePageView {
        snapshot: page.snapshot,
        page_index: page.page_index,
        page_count: page.page_count,
        page_size: page.page_size,
        total: page.total,
        texts: page.texts.clone(),
        highlight_in_page: page.highlight_in_page,
    }
}

fn reply_of(result: &pb::PinyinResult) -> PinyinReply {
    PinyinReply {
        outcome: outcome_of(result.code),
        commit_text: result.commit_text.clone(),
        preedit: result.preedit.clone(),
        cursor: result.cursor,
        page: result.page.as_ref().map(page_view),
        composition_lost: result.composition_lost,
    }
}

fn page_direction(direction: PageDirection) -> i32 {
    match direction {
        PageDirection::Previous => pb::PageDirection::Previous as i32,
        PageDirection::Next => pb::PageDirection::Next as i32,
    }
}

/// Client for the Gateway. A frontend process may have several (one per input context).
pub struct Client {
    connection: Connection,
    timeout: Duration,
    select_timeout: Duration,
    /// Written into `OpenSession`; used only for the Gateway's logs and status display, for example `"ibus"`.
    frontend_id: String,
}

impl Client {
    /// `timeout` is used for ordinary calls; the pick timeout is the larger of `DEFAULT_SELECT_TIMEOUT` and this value.
    pub fn new(connection: Connection, timeout: Duration, frontend_id: &str) -> Self {
        Self {
            connection,
            timeout,
            select_timeout: DEFAULT_SELECT_TIMEOUT.max(timeout),
            frontend_id: frontend_id.to_string(),
        }
    }

    fn stub(&self) -> pb::client_service_client::ClientServiceClient<tonic::transport::Channel> {
        pb::client_service_client::ClientServiceClient::new(self.connection.channel())
    }

    /// Opens a session and returns the session ID assigned by the Gateway. Fails when the protocol versions differ.
    pub fn open_session(&self) -> Result<String, CallFailure> {
        const METHOD: &str = "OpenSession";
        let request = Request::new(pb::OpenSessionRequest { frontend_id: self.frontend_id.clone() });
        let response = call_with_deadline(self.timeout, self.stub().open_session(request))
            .map_err(|s| transport(METHOD, &s))?;
        match response.outcome {
            Some(pb::open_session_response::Outcome::Result(result)) => {
                if result.protocol_version != CLIENT_PROTOCOL_VERSION {
                    return Err(CallFailure {
                        kind: FailureKind::Transport,
                        code: ErrorCode::Unspecified,
                        detail: format!(
                            "{METHOD}: Gateway speaks client protocol {}, this frontend speaks {CLIENT_PROTOCOL_VERSION}",
                            result.protocol_version
                        ),
                    });
                }
                Ok(result.session_id)
            }
            Some(pb::open_session_response::Outcome::Error(e)) => Err(refused(METHOD, &e)),
            None => Err(no_outcome(METHOD)),
        }
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), CallFailure> {
        const METHOD: &str = "CloseSession";
        let request = Request::new(pb::CloseSessionRequest { session_id: session_id.to_string() });
        let response = call_with_deadline(self.timeout, self.stub().close_session(request))
            .map_err(|s| transport(METHOD, &s))?;
        match response.outcome {
            Some(pb::close_session_response::Outcome::Result(_)) => Ok(()),
            Some(pb::close_session_response::Outcome::Error(e)) => Err(refused(METHOD, &e)),
            None => Err(no_outcome(METHOD)),
        }
    }

    /// Current snapshot of the pinyin capability.
    pub fn get_capabilities(&self) -> Result<Capabilities, CallFailure> {
        const METHOD: &str = "GetCapabilities";
        let request = Request::new(pb::GetCapabilitiesRequest {});
        let response = call_with_deadline(self.timeout, self.stub().get_capabilities(request))
            .map_err(|s| transport(METHOD, &s))?;
        let pinyin = response
            .capabilities
            .iter()
            .find(|c| c.capability == pb::Capability::Pinyin as i32);
        Ok(Capabilities {
            protocol_version: response.protocol_version,
            pinyin_usable: pinyin.is_some_and(|c| c.usable),
            pinyin_detail: pinyin.map(|c| c.detail.clone()).unwrap_or_default(),
        })
    }

    /// Sends one virtual key. Used both while composing and when starting a composition.
    pub fn pinyin_key(&self, session_id: &str, virtual_key: u32) -> Result<PinyinReply, CallFailure> {
        const METHOD: &str = "PinyinKey";
        let request = Request::new(pb::PinyinKeyRequest {
            session_id: session_id.to_string(),
            key: Some(pb::KeyEvent { virtual_key, modifiers: None }),
        });
        let response = call_with_deadline(self.timeout, self.stub().pinyin_key(request))
            .map_err(|s| transport(METHOD, &s))?;
        match response.outcome {
            Some(pb::pinyin_key_response::Outcome::Result(r)) => Ok(reply_of(&r)),
            Some(pb::pinyin_key_response::Outcome::Error(e)) => Err(refused(METHOD, &e)),
            None => Err(no_outcome(METHOD)),
        }
    }

    /// Pages (PgUp, PgDn). Returns the new current page.
    pub fn pinyin_page(
        &self,
        session_id: &str,
        direction: PageDirection,
    ) -> Result<CandidatePageView, CallFailure> {
        const METHOD: &str = "PinyinPage";
        let request = Request::new(pb::PinyinPageRequest {
            session_id: session_id.to_string(),
            direction: page_direction(direction),
        });
        let response = call_with_deadline(self.timeout, self.stub().pinyin_page(request))
            .map_err(|s| transport(METHOD, &s))?;
        match response.outcome {
            Some(pb::pinyin_page_response::Outcome::Page(page)) => Ok(page_view(&page)),
            Some(pb::pinyin_page_response::Outcome::Error(e)) => Err(refused(METHOD, &e)),
            None => Err(no_outcome(METHOD)),
        }
    }

    /// Picks a candidate: `index_in_page` is the index on the page. When `snapshot` is 0 the Gateway does not check the snapshot.
    pub fn pinyin_select(
        &self,
        session_id: &str,
        index_in_page: u32,
        snapshot: u64,
    ) -> Result<PinyinReply, CallFailure> {
        const METHOD: &str = "PinyinSelect";
        let request = Request::new(pb::PinyinSelectRequest {
            session_id: session_id.to_string(),
            index_in_page,
            snapshot,
        });
        let response = call_with_deadline(self.select_timeout, self.stub().pinyin_select(request))
            .map_err(|s| transport(METHOD, &s))?;
        match response.outcome {
            Some(pb::pinyin_select_response::Outcome::Result(r)) => Ok(reply_of(&r)),
            Some(pb::pinyin_select_response::Outcome::Error(e)) => Err(refused(METHOD, &e)),
            None => Err(no_outcome(METHOD)),
        }
    }

    /// Clears the preedit and candidates, invalidating the current snapshot.
    pub fn pinyin_reset(&self, session_id: &str) -> Result<(), CallFailure> {
        const METHOD: &str = "PinyinReset";
        let request = Request::new(pb::PinyinResetRequest { session_id: session_id.to_string() });
        let response = call_with_deadline(self.timeout, self.stub().pinyin_reset(request))
            .map_err(|s| transport(METHOD, &s))?;
        match response.outcome {
            Some(pb::pinyin_reset_response::Outcome::Result(_)) => Ok(()),
            Some(pb::pinyin_reset_response::Outcome::Error(e)) => Err(refused(METHOD, &e)),
            None => Err(no_outcome(METHOD)),
        }
    }
}
