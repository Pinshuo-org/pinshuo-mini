//! gRPC implementation of `ClientService`: each RPC maps to a session (session.rs) or pinyin (pinyin.rs) operation.
//!
//! Conventions:
//! - Business errors go in the error branch of the response (`ClientError`); gRPC status is not used for business errors.
//!   Unknown or closed sessions, missing fields and unavailable capabilities are all `ClientError`, not gRPC transport errors.
//! - OpenSession returns CAPABILITY_UNAVAILABLE immediately when pinyin is unavailable, without opening a session; the frontend may retry later.
//! - The connection ID is placed into the request extensions (`ConnId`) by the transport layer and recorded when a session is opened.

use std::sync::Arc;

use pinshuo_proto::client::{
    self as pb, client_service_server::ClientService, close_session_response,
    open_session_response, pinyin_key_response, pinyin_page_response, pinyin_reset_response,
    pinyin_select_response, PageDirection,
};
use pinshuo_proto::CLIENT_PROTOCOL_VERSION;
use tonic::{Request, Response, Status};

use super::error::Failure;
use super::pinyin;
use super::session::{self, ConnId, Core, Session};
use crate::Capability;

pub(crate) struct ClientServiceImpl {
    core: Arc<Core>,
}

impl ClientServiceImpl {
    pub fn new(core: Arc<Core>) -> Self {
        Self { core }
    }

    /// Looks up a session by session id. An empty id is a request error; not found is UNKNOWN_SESSION.
    fn session(&self, session_id: &str) -> Result<Arc<Session>, Failure> {
        if session_id.is_empty() {
            return Err(Failure::invalid_request("session identifier is empty"));
        }
        self.core
            .get(session_id)
            .ok_or_else(Failure::unknown_session)
    }

    /// Opens a session. Fails when pinyin is unavailable. The frontend identifier is only validated (non-empty, at most 64 bytes) and not stored: it does not affect any later behavior.
    fn open(&self, frontend_id: &str, conn: ConnId) -> Result<String, Failure> {
        if frontend_id.is_empty() || frontend_id.len() > 64 {
            return Err(Failure::invalid_request("frontend identifier is empty or longer than 64 bytes"));
        }
        self.core
            .gateway
            .backend_for(Capability::Pinyin)
            .map_err(|err| Failure::unavailable(&err.to_string()))?;
        let id = session::new_session_id()?;
        if !self.core.insert(Session::new(id.clone(), conn)) {
            return Err(Failure::unavailable("frontend service is shutting down; the session was not opened"));
        }
        Ok(id)
    }

    /// Closes a session: first removes it from the session table (so any later lookup fails), then releases its backend resources.
    async fn close(&self, session_id: &str) -> Result<(), Failure> {
        let session = self.session(session_id)?;
        let removed = self
            .core
            .remove(&session.id)
            .ok_or_else(Failure::unknown_session)?;
        session::release(&self.core, &removed).await;
        Ok(())
    }
}

/// Takes the connection ID out of the request extensions. The transport layer always puts it there; if it is missing, an internal error is returned rather than guessing.
fn connection_of<T>(request: &Request<T>) -> Result<ConnId, Failure> {
    request
        .extensions()
        .get::<ConnId>()
        .copied()
        .ok_or_else(|| Failure::internal("connection information is missing; the session was not opened"))
}

#[tonic::async_trait]
impl ClientService for ClientServiceImpl {
    async fn open_session(
        &self,
        request: Request<pb::OpenSessionRequest>,
    ) -> Result<Response<pb::OpenSessionResponse>, Status> {
        let outcome = match connection_of(&request) {
            Ok(conn) => match self.open(&request.into_inner().frontend_id, conn) {
                Ok(session_id) => open_session_response::Outcome::Result(pb::OpenSessionResult {
                    session_id,
                    protocol_version: CLIENT_PROTOCOL_VERSION,
                }),
                Err(failure) => open_session_response::Outcome::Error(failure.to_proto()),
            },
            Err(failure) => open_session_response::Outcome::Error(failure.to_proto()),
        };
        Ok(Response::new(pb::OpenSessionResponse {
            outcome: Some(outcome),
        }))
    }

    async fn close_session(
        &self,
        request: Request<pb::CloseSessionRequest>,
    ) -> Result<Response<pb::CloseSessionResponse>, Status> {
        let outcome = match self.close(&request.into_inner().session_id).await {
            Ok(()) => close_session_response::Outcome::Result(()),
            Err(failure) => close_session_response::Outcome::Error(failure.to_proto()),
        };
        Ok(Response::new(pb::CloseSessionResponse {
            outcome: Some(outcome),
        }))
    }

    async fn get_capabilities(
        &self,
        _request: Request<pb::GetCapabilitiesRequest>,
    ) -> Result<Response<pb::GetCapabilitiesResponse>, Status> {
        Ok(Response::new(self.core.gateway.snapshot().to_overview()))
    }

    async fn pinyin_key(
        &self,
        request: Request<pb::PinyinKeyRequest>,
    ) -> Result<Response<pb::PinyinKeyResponse>, Status> {
        let req = request.into_inner();
        let outcome = match self.session(&req.session_id) {
            Ok(session) => pinyin::key(&self.core, &session, req.key).await,
            Err(failure) => Err(failure),
        };
        let outcome = match outcome {
            Ok(result) => pinyin_key_response::Outcome::Result(result),
            Err(failure) => pinyin_key_response::Outcome::Error(failure.to_proto()),
        };
        Ok(Response::new(pb::PinyinKeyResponse {
            outcome: Some(outcome),
        }))
    }

    async fn pinyin_page(
        &self,
        request: Request<pb::PinyinPageRequest>,
    ) -> Result<Response<pb::PinyinPageResponse>, Status> {
        let req = request.into_inner();
        let direction =
            PageDirection::try_from(req.direction).unwrap_or(PageDirection::Unspecified);
        let outcome = match self.session(&req.session_id) {
            Ok(session) => pinyin::page(&self.core, &session, direction).await,
            Err(failure) => Err(failure),
        };
        let outcome = match outcome {
            Ok(page) => pinyin_page_response::Outcome::Page(page),
            Err(failure) => pinyin_page_response::Outcome::Error(failure.to_proto()),
        };
        Ok(Response::new(pb::PinyinPageResponse {
            outcome: Some(outcome),
        }))
    }

    async fn pinyin_select(
        &self,
        request: Request<pb::PinyinSelectRequest>,
    ) -> Result<Response<pb::PinyinSelectResponse>, Status> {
        let req = request.into_inner();
        let outcome = match self.session(&req.session_id) {
            Ok(session) => {
                pinyin::select(&self.core, &session, req.index_in_page, req.snapshot).await
            }
            Err(failure) => Err(failure),
        };
        let outcome = match outcome {
            Ok(result) => pinyin_select_response::Outcome::Result(result),
            Err(failure) => pinyin_select_response::Outcome::Error(failure.to_proto()),
        };
        Ok(Response::new(pb::PinyinSelectResponse {
            outcome: Some(outcome),
        }))
    }

    async fn pinyin_reset(
        &self,
        request: Request<pb::PinyinResetRequest>,
    ) -> Result<Response<pb::PinyinResetResponse>, Status> {
        let req = request.into_inner();
        let outcome = match self.session(&req.session_id) {
            Ok(session) => pinyin::reset(&self.core, &session).await,
            Err(failure) => Err(failure),
        };
        let outcome = match outcome {
            Ok(()) => pinyin_reset_response::Outcome::Result(()),
            Err(failure) => pinyin_reset_response::Outcome::Error(failure.to_proto()),
        };
        Ok(Response::new(pb::PinyinResetResponse {
            outcome: Some(outcome),
        }))
    }
}
