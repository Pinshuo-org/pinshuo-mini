//! 核心对外的数据类型:拼音结果、候选页、调用失败、画给用户看的状态。
//!
//! 适配层只看到这里的类型,不需要依赖 `pinshuo-proto`(协议生成代码)。
//! 字段含义与 `protocol/client/client.proto` 一致。

use pinshuo_proto::client as pb;

/// 候选页。`texts` 只有当前页,每页多少个由 Gateway 决定(`page_size` 回显)。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CandidatePageView {
    /// 候选快照号。组合变化时更新;选词时回传,Gateway 据此判断候选是否已过期。
    pub snapshot: u64,
    /// 当前页,从 0 开始。
    pub page_index: u32,
    /// 总页数。
    pub page_count: u32,
    /// 每页候选数。
    pub page_size: u32,
    /// 候选总数。
    pub total: u32,
    /// 当前页的候选文字。含输入内容:只用于显示,不进日志。
    pub texts: Vec<String>,
    /// 高亮项在当前页内的下标。空格上屏的就是它。页为空时为 0。
    pub highlight_in_page: u32,
}

/// 拼音按键的结果(`PinyinOutcome`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// 未处理:按键原样交还应用。
    Unhandled,
    /// 组词中:预编辑和候选已更新。
    Composing,
    /// 取消:组合已清空,不上屏。
    Cancelled,
    /// 已上屏:`commit_text` 是要上屏的文字。
    Committed,
}

/// Gateway 返回的业务错误码(`ClientErrorCode`)。mini 用到的全部列出;未知的编码归为 `Unspecified`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Unspecified,
    InvalidRequest,
    /// 会话不存在或已关闭(例如 Gateway 重启过)。
    UnknownSession,
    /// 拼音能力不可用(后端降级或不可用)。按键应交还应用,会话仍有效。
    CapabilityUnavailable,
    /// 候选快照已过期。
    StaleCandidates,
    /// `index_in_page` 超出当前页。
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

/// 调用失败的两类:传输层(连不上、超时、gRPC 状态错误、响应缺结果),或 Gateway 明确拒绝(`ClientError`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Transport,
    Refused,
}

/// 一次调用的失败。`detail` 只含方法名、gRPC 状态码或错误码,不含输入内容,可以直接写进日志。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFailure {
    pub kind: FailureKind,
    /// 只有 `Refused` 时有意义;`Transport` 时为 `Unspecified`。
    pub code: ErrorCode,
    pub detail: String,
}

impl CallFailure {
    pub fn is_unknown_session(&self) -> bool {
        self.kind == FailureKind::Refused && self.code == ErrorCode::UnknownSession
    }
}

/// `PinyinKey`、`PinyinSelect` 的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinyinReply {
    pub outcome: Outcome,
    /// 仅 `Committed` 时有效:要上屏的文字。含输入内容。
    pub commit_text: String,
    /// 预编辑:尚未上屏的拼音字母。部分选词后即为剩余拼音。含输入内容。
    pub preedit: String,
    /// 预编辑中的光标位置,由 Gateway 给出,原样使用。
    pub cursor: u32,
    /// 仍有候选时才有。
    pub page: Option<CandidatePageView>,
    /// 组合在 Gateway 上已丢失(后端断开、重连或不可用)。为真时,先清空本地预编辑,再应用本次结果。
    pub composition_lost: bool,
}

/// 能力快照(`GetCapabilities`),只给适配层显示状态用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    /// Gateway 报告的客户端协议版本。
    pub protocol_version: u32,
    /// 拼音当前是否可用(`AVAILABLE` 或 `DEGRADED`)。
    pub pinyin_usable: bool,
    /// 给人看的简短说明,不含输入内容。
    pub pinyin_detail: String,
}

/// 翻页方向(`PageDirection`)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageDirection {
    /// 上一页(PgUp)。
    Previous,
    /// 下一页(PgDn)。
    Next,
}

/// 画给用户看的拼音状态:适配层据此画预编辑和候选窗。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PinyinView {
    /// 有组合。为假时适配层清空预编辑和候选窗。
    pub composing: bool,
    /// 预编辑。含输入内容。
    pub preedit: String,
    /// 预编辑中的光标位置,原样来自 Gateway。
    pub cursor: u32,
    /// 当前页。
    pub page: CandidatePageView,
}
