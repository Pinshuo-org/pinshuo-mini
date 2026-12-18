//! gRPC service layer: connects [`Engine`] to `EngineService`.
//!
//! mini's engine protocol has only pinyin-related RPCs, and all of them are implemented.
//! librime calls are synchronous and can take tens of milliseconds (Wanxiang with Lua), so they run inside `spawn_blocking` and do not occupy the async runtime.

use std::sync::Arc;

use pinshuo_proto::engine::engine_service_server::EngineService;
use pinshuo_proto::engine::{
    pinyin_key_response, pinyin_reset_response, pinyin_select_response, GetCapabilitiesRequest,
    GetCapabilitiesResponse, GetHealthRequest, GetHealthResponse, PinyinKeyRequest,
    PinyinKeyResponse, PinyinResetRequest, PinyinResetResponse, PinyinSelectRequest,
    PinyinSelectResponse,
};
use tonic::{Request, Response, Status};

use crate::engine::Engine;

pub struct Service {
    engine: Arc<Engine>,
}

impl Service {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self { engine }
    }
}

/// Runs a piece of synchronous code on a blocking thread. If the thread ends abnormally, that counts as an internal error.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, Status> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| Status::internal("Backend internal error"))
}

#[tonic::async_trait]
impl EngineService for Service {
    async fn get_capabilities(
        &self,
        _request: Request<GetCapabilitiesRequest>,
    ) -> Result<Response<GetCapabilitiesResponse>, Status> {
        Ok(Response::new(self.engine.capabilities()))
    }

    async fn get_health(
        &self,
        _request: Request<GetHealthRequest>,
    ) -> Result<Response<GetHealthResponse>, Status> {
        Ok(Response::new(self.engine.health()))
    }

    async fn pinyin_key(
        &self,
        request: Request<PinyinKeyRequest>,
    ) -> Result<Response<PinyinKeyResponse>, Status> {
        let req = request.into_inner();
        let engine = self.engine.clone();
        let result = blocking(move || {
            engine.pinyin_key(&req.session_id, req.key.as_ref(), req.candidate_page_size)
        })
        .await?;
        let outcome = match result {
            Ok(result) => pinyin_key_response::Outcome::Result(result),
            Err(e) => pinyin_key_response::Outcome::Error(e.into()),
        };
        Ok(Response::new(PinyinKeyResponse {
            outcome: Some(outcome),
        }))
    }

    async fn pinyin_select(
        &self,
        request: Request<PinyinSelectRequest>,
    ) -> Result<Response<PinyinSelectResponse>, Status> {
        let req = request.into_inner();
        let engine = self.engine.clone();
        let result = blocking(move || {
            engine.pinyin_select(&req.session_id, req.snapshot, req.index, req.select_key)
        })
        .await?;
        let outcome = match result {
            Ok(result) => pinyin_select_response::Outcome::Result(result),
            Err(e) => pinyin_select_response::Outcome::Error(e.into()),
        };
        Ok(Response::new(PinyinSelectResponse {
            outcome: Some(outcome),
        }))
    }

    async fn pinyin_reset(
        &self,
        request: Request<PinyinResetRequest>,
    ) -> Result<Response<PinyinResetResponse>, Status> {
        let req = request.into_inner();
        let engine = self.engine.clone();
        let result = blocking(move || engine.pinyin_reset(&req.session_id)).await?;
        let outcome = match result {
            Ok(()) => pinyin_reset_response::Outcome::Result(()),
            Err(e) => pinyin_reset_response::Outcome::Error(e.into()),
        };
        Ok(Response::new(PinyinResetResponse {
            outcome: Some(outcome),
        }))
    }

    async fn pinyin_candidates(
        &self,
        request: Request<pinshuo_proto::engine::PinyinCandidatesRequest>,
    ) -> Result<Response<pinshuo_proto::engine::PinyinCandidatesResponse>, Status> {
        if !self.engine.supports_candidate_depth() {
            return Err(Status::unimplemented("Backend does not declare the deep candidate paging capability"));
        }
        let req = request.into_inner();
        let engine = self.engine.clone();
        let result =
            blocking(move || engine.pinyin_candidates(&req.session_id, req.snapshot, req.pages))
                .await?;
        let outcome = match result {
            Ok(list) => pinshuo_proto::engine::pinyin_candidates_response::Outcome::Candidates(list),
            Err(e) => pinshuo_proto::engine::pinyin_candidates_response::Outcome::Error(e.into()),
        };
        Ok(Response::new(pinshuo_proto::engine::PinyinCandidatesResponse {
            outcome: Some(outcome),
        }))
    }
}
