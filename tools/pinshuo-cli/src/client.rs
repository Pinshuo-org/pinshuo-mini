//! 连接 Gateway 的 ClientService,并把每个 RPC 的业务错误转成 [`CliError`]。
//!
//! 只做传输和协议层的包装,不保存输入状态:候选和组合都在 Gateway 里。
//! 错误信息不含输入的拼音:业务错误只带 Gateway 给的错误码和简短说明。

use std::error::Error;
use std::time::Duration;

use hyper_util::rt::TokioIo;
use pinshuo_proto::client::{
    client_service_client::ClientServiceClient, close_session_response, open_session_response,
    pinyin_key_response, pinyin_page_response, pinyin_reset_response, pinyin_select_response,
    CandidatePage, ClientError, ClientErrorCode, CloseSessionRequest, GetCapabilitiesRequest,
    GetCapabilitiesResponse, KeyEvent, Modifiers, OpenSessionRequest, PageDirection,
    PinyinKeyRequest, PinyinPageRequest, PinyinResetRequest, PinyinResult, PinyinSelectRequest,
};
use pinshuo_proto::CLIENT_PROTOCOL_VERSION;
use tokio::net::{TcpStream, UnixStream};
use tonic::transport::{Channel, Endpoint, Uri};
use tower::service_fn;

use crate::address::Address;
use crate::error::CliError;
use crate::format;

/// 前端标识,写在 `OpenSession` 里,只用于 Gateway 的日志和状态展示。
const FRONTEND_ID: &str = "pinshuo-cli";
/// 建立连接的超时。Gateway 没起时尽快失败,脚本不用一直等。
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// 单次请求的超时。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// 已连上 Gateway 的客户端。
pub struct Client {
    grpc: ClientServiceClient<Channel>,
}

impl Client {
    /// 按地址连接。连接失败时错误信息说明原因(例如 socket 不存在),不含输入内容。
    pub async fn connect(address: &Address) -> Result<Self, CliError> {
        let channel = match address {
            Address::Tcp(addr) => {
                let target = *addr;
                Endpoint::from_static("http://pinshuo.gateway")
                    .connect_timeout(CONNECT_TIMEOUT)
                    .timeout(REQUEST_TIMEOUT)
                    .connect_with_connector(service_fn(move |_: Uri| async move {
                        let stream = TcpStream::connect(target).await?;
                        Ok::<_, std::io::Error>(TokioIo::new(stream))
                    }))
                    .await
            }
            Address::Unix(path) => {
                let path = path.clone();
                Endpoint::from_static("http://pinshuo.gateway")
                    .connect_timeout(CONNECT_TIMEOUT)
                    .timeout(REQUEST_TIMEOUT)
                    .connect_with_connector(service_fn(move |_: Uri| {
                        let path = path.clone();
                        async move {
                            let stream = UnixStream::connect(path).await?;
                            Ok::<_, std::io::Error>(TokioIo::new(stream))
                        }
                    }))
                    .await
            }
        }
        .map_err(|err| CliError::Failed(format!("连接 Gateway 失败: {}", error_chain(&err))))?;
        Ok(Self {
            grpc: ClientServiceClient::new(channel),
        })
    }

    /// `GetCapabilities`:能力和后端的当前快照。
    pub async fn capabilities(&mut self) -> Result<GetCapabilitiesResponse, CliError> {
        let response = self
            .grpc
            .get_capabilities(GetCapabilitiesRequest {})
            .await
            .map_err(rpc_error)?;
        Ok(response.into_inner())
    }

    /// `OpenSession`:返回 Gateway 分配的会话 ID。协议版本不一致时报错。
    pub async fn open_session(&mut self) -> Result<String, CliError> {
        let response = self
            .grpc
            .open_session(OpenSessionRequest {
                frontend_id: FRONTEND_ID.to_string(),
            })
            .await
            .map_err(rpc_error)?
            .into_inner();
        match response.outcome {
            Some(open_session_response::Outcome::Result(result)) => {
                if result.protocol_version != CLIENT_PROTOCOL_VERSION {
                    return Err(CliError::Failed(format!(
                        "协议版本不一致:客户端 {CLIENT_PROTOCOL_VERSION},Gateway {}",
                        result.protocol_version
                    )));
                }
                if result.session_id.is_empty() {
                    return Err(CliError::Failed("Gateway 返回的会话 ID 为空".to_string()));
                }
                Ok(result.session_id)
            }
            Some(open_session_response::Outcome::Error(err)) => Err(business_error(&err)),
            None => Err(empty_response()),
        }
    }

    pub async fn close_session(&mut self, session_id: &str) -> Result<(), CliError> {
        let response = self
            .grpc
            .close_session(CloseSessionRequest {
                session_id: session_id.to_string(),
            })
            .await
            .map_err(rpc_error)?
            .into_inner();
        match response.outcome {
            Some(close_session_response::Outcome::Result(_)) => Ok(()),
            Some(close_session_response::Outcome::Error(err)) => Err(business_error(&err)),
            None => Err(empty_response()),
        }
    }

    /// `PinyinKey`:发一个虚拟键码。
    pub async fn key(
        &mut self,
        session_id: &str,
        virtual_key: u32,
    ) -> Result<PinyinResult, CliError> {
        let response = self
            .grpc
            .pinyin_key(PinyinKeyRequest {
                session_id: session_id.to_string(),
                key: Some(KeyEvent {
                    virtual_key,
                    modifiers: Some(Modifiers::default()),
                }),
            })
            .await
            .map_err(rpc_error)?
            .into_inner();
        match response.outcome {
            Some(pinyin_key_response::Outcome::Result(result)) => Ok(result),
            Some(pinyin_key_response::Outcome::Error(err)) => Err(business_error(&err)),
            None => Err(empty_response()),
        }
    }

    /// `PinyinPage`:向前或向后翻页,返回新的候选页。
    pub async fn page(
        &mut self,
        session_id: &str,
        direction: PageDirection,
    ) -> Result<CandidatePage, CliError> {
        let response = self
            .grpc
            .pinyin_page(PinyinPageRequest {
                session_id: session_id.to_string(),
                direction: direction as i32,
            })
            .await
            .map_err(rpc_error)?
            .into_inner();
        match response.outcome {
            Some(pinyin_page_response::Outcome::Page(page)) => Ok(page),
            Some(pinyin_page_response::Outcome::Error(err)) => Err(business_error(&err)),
            None => Err(empty_response()),
        }
    }

    /// `PinyinSelect`:按页内下标选词。`snapshot` 是候选页给的快照号,0 表示不校验。
    pub async fn select(
        &mut self,
        session_id: &str,
        index_in_page: u32,
        snapshot: u64,
    ) -> Result<PinyinResult, CliError> {
        let response = self
            .grpc
            .pinyin_select(PinyinSelectRequest {
                session_id: session_id.to_string(),
                index_in_page,
                snapshot,
            })
            .await
            .map_err(rpc_error)?
            .into_inner();
        match response.outcome {
            Some(pinyin_select_response::Outcome::Result(result)) => Ok(result),
            Some(pinyin_select_response::Outcome::Error(err)) => Err(business_error(&err)),
            None => Err(empty_response()),
        }
    }

    /// `PinyinReset`:清空预编辑和候选。
    pub async fn reset(&mut self, session_id: &str) -> Result<(), CliError> {
        let response = self
            .grpc
            .pinyin_reset(PinyinResetRequest {
                session_id: session_id.to_string(),
            })
            .await
            .map_err(rpc_error)?
            .into_inner();
        match response.outcome {
            Some(pinyin_reset_response::Outcome::Result(_)) => Ok(()),
            Some(pinyin_reset_response::Outcome::Error(err)) => Err(business_error(&err)),
            None => Err(empty_response()),
        }
    }
}

/// 业务错误:能力不可用归为退出码 3,其余归为 1。
pub fn business_error(err: &ClientError) -> CliError {
    let code = format::error_code_name(err.code);
    if err.code == ClientErrorCode::CapabilityUnavailable as i32 {
        CliError::Unavailable(format!("拼音能力不可用({code}): {}", err.message))
    } else {
        CliError::Failed(format!("Gateway 返回错误({code}): {}", err.message))
    }
}

fn rpc_error(status: tonic::Status) -> CliError {
    CliError::Failed(format!(
        "Gateway 请求失败({}): {}",
        status.code(),
        status.message()
    ))
}

fn empty_response() -> CliError {
    CliError::Failed("Gateway 返回了空响应".to_string())
}

/// 把错误和它的来源连成一行,例如 `transport error: No such file or directory`。
fn error_chain(err: &dyn Error) -> String {
    let mut text = err.to_string();
    let mut source = err.source();
    while let Some(inner) = source {
        text.push_str(": ");
        text.push_str(&inner.to_string());
        source = inner.source();
    }
    text
}

/// 能力快照里拼音是否可用。
pub fn pinyin_usable(response: &GetCapabilitiesResponse) -> bool {
    response
        .capabilities
        .iter()
        .any(|c| c.capability == pinshuo_proto::client::Capability::Pinyin as i32 && c.usable)
}
