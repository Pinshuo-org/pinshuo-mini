//! Connects to the Gateway's ClientService and turns each RPC's business error into a [`CliError`].
//!
//! Only wraps transport and protocol; it keeps no input state: candidates and the composition live in the Gateway.
//! Error messages do not include the input pinyin: business errors carry only the Gateway's error code and short description.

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

/// Frontend identifier, sent in `OpenSession`; used only for the Gateway's logs and status display.
const FRONTEND_ID: &str = "pinshuo-cli";
/// Connection timeout. Fails quickly when the Gateway is not running, so scripts do not wait for long.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Timeout for a single request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// A client connected to the Gateway.
pub struct Client {
    grpc: ClientServiceClient<Channel>,
}

impl Client {
    /// Connects by address. On failure the error message gives the cause (for example, the socket does not exist) and contains no input.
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
        .map_err(|err| CliError::Failed(format!("failed to connect to Gateway: {}", error_chain(&err))))?;
        Ok(Self {
            grpc: ClientServiceClient::new(channel),
        })
    }

    /// `GetCapabilities`: current snapshot of capabilities and backends.
    pub async fn capabilities(&mut self) -> Result<GetCapabilitiesResponse, CliError> {
        let response = self
            .grpc
            .get_capabilities(GetCapabilitiesRequest {})
            .await
            .map_err(rpc_error)?;
        Ok(response.into_inner())
    }

    /// `OpenSession`: returns the session ID assigned by the Gateway. Reports an error when the protocol versions differ.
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
                        "protocol version mismatch: client {CLIENT_PROTOCOL_VERSION}, Gateway {}",
                        result.protocol_version
                    )));
                }
                if result.session_id.is_empty() {
                    return Err(CliError::Failed("Gateway returned an empty session ID".to_string()));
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

    /// `PinyinKey`: sends one virtual key code.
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

    /// `PinyinPage`: pages forward or backward and returns the new candidate page.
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

    /// `PinyinSelect`: picks a candidate by its index on the page. `snapshot` is the snapshot number from the candidate page; 0 means no check.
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

    /// `PinyinReset`: clears the preedit and candidates.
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

/// Business errors: capability unavailable maps to exit code 3, everything else to 1.
pub fn business_error(err: &ClientError) -> CliError {
    let code = format::error_code_name(err.code);
    if err.code == ClientErrorCode::CapabilityUnavailable as i32 {
        CliError::Unavailable(format!("pinyin capability unavailable({code}): {}", err.message))
    } else {
        CliError::Failed(format!("Gateway returned an error({code}): {}", err.message))
    }
}

fn rpc_error(status: tonic::Status) -> CliError {
    CliError::Failed(format!(
        "Gateway request failed({}): {}",
        status.code(),
        status.message()
    ))
}

fn empty_response() -> CliError {
    CliError::Failed("Gateway returned an empty response".to_string())
}

/// Joins an error and its sources into one line, for example `transport error: No such file or directory`.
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

/// Whether pinyin is available in the capability snapshot.
pub fn pinyin_usable(response: &GetCapabilitiesResponse) -> bool {
    response
        .capabilities
        .iter()
        .any(|c| c.capability == pinshuo_proto::client::Capability::Pinyin as i32 && c.usable)
}
