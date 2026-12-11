//! `ClientService` 的各个调用,带截止时间,返回核心自己的类型。对应完整版的 `pinyin-client.*`(只保留拼音和能力)。
//!
//! 每次调用都有截止时间:超时即返回 `Transport` 失败。这是主线程不会卡死的保证。
//! 选词是唯一会让文字上屏的调用,超时给得比普通调用宽:Gateway 已经选定、后端已经提交时,前端若因等不及而放弃,上屏文字就丢了。
//!
//! 失败时返回的 [`CallFailure`] 的 `detail` 只含方法名与状态码或错误码,不含输入内容。

use std::time::Duration;

use pinshuo_proto::client as pb;
use pinshuo_proto::CLIENT_PROTOCOL_VERSION;
use tonic::{Request, Status};

use crate::connection::{call_with_deadline, Connection};
use crate::types::{
    Capabilities, CallFailure, CandidatePageView, ErrorCode, FailureKind, Outcome, PageDirection,
    PinyinReply,
};

/// 普通调用的默认超时。
pub const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_millis(700);
/// 选词调用的默认超时。至少是普通调用的超时。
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
        // UNSPECIFIED 不应出现(Gateway 不得返回它),按未处理交还应用,比按上屏安全。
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

/// 面向 Gateway 的客户端。一个前端进程可以有多个(每个输入上下文一个)。
pub struct Client {
    connection: Connection,
    timeout: Duration,
    select_timeout: Duration,
    /// 写进 `OpenSession`,只用于 Gateway 的日志和状态展示,例如 `"ibus"`。
    frontend_id: String,
}

impl Client {
    /// `timeout` 用于普通调用;选词的超时取 `DEFAULT_SELECT_TIMEOUT` 与它中较大者。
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

    /// 打开一个会话,返回 Gateway 分配的会话 ID。协议版本不一致时失败。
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

    /// 拼音能力的当前快照。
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

    /// 发送一个虚拟键。组合中或开始组合时都用它。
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

    /// 翻页(PgUp、PgDn)。返回新的当前页。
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

    /// 选词:`index_in_page` 是页内下标。`snapshot` 为 0 时 Gateway 不校验快照。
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

    /// 清空预编辑和候选,让当前快照失效。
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
