//! Output format: each line is a few `key=value` fields; field names and order are fixed, suitable for script assertions with grep.
//!
//! Candidates and committed text appear in standard output (they are the command's result, not logs). Error messages do not echo input.
//! Enum values use the protocol name with its prefix removed and lowercased, for example `SERVICE_STATE_AVAILABLE` is written as `available`.

use pinshuo_proto::client::{
    BackendStatus, CandidatePage, Capability, CapabilityStatus, ClientErrorCode, PinyinOutcome,
    PinyinResult, ServiceState, StatusReason,
};

fn lower(name: &str, prefix: &str) -> String {
    name.strip_prefix(prefix)
        .unwrap_or(name)
        .to_ascii_lowercase()
}

pub fn capability_name(value: i32) -> String {
    Capability::try_from(value)
        .map(|c| lower(c.as_str_name(), "CAPABILITY_"))
        .unwrap_or_else(|_| "unknown".to_string())
}

pub fn service_state_name(value: i32) -> String {
    ServiceState::try_from(value)
        .map(|s| lower(s.as_str_name(), "SERVICE_STATE_"))
        .unwrap_or_else(|_| "unknown".to_string())
}

pub fn status_reason_name(value: i32) -> String {
    StatusReason::try_from(value)
        .map(|r| lower(r.as_str_name(), "STATUS_REASON_"))
        .unwrap_or_else(|_| "unknown".to_string())
}

pub fn outcome_name(value: i32) -> String {
    PinyinOutcome::try_from(value)
        .map(|o| lower(o.as_str_name(), "PINYIN_OUTCOME_"))
        .unwrap_or_else(|_| "unknown".to_string())
}

pub fn error_code_name(value: i32) -> String {
    ClientErrorCode::try_from(value)
        .map(|c| lower(c.as_str_name(), "CLIENT_ERROR_CODE_"))
        .unwrap_or_else(|_| "unknown".to_string())
}

/// `capability=pinyin state=available reason=none usable=true detail=...`
pub fn capability_line(status: &CapabilityStatus) -> String {
    format!(
        "capability={} state={} reason={} usable={} detail={}",
        capability_name(status.capability),
        service_state_name(status.state),
        status_reason_name(status.reason),
        status.usable,
        status.detail
    )
}

/// `backend=wanxiang engine=wanxiang connected=true state=available reason=none detail=...`
pub fn backend_line(status: &BackendStatus) -> String {
    format!(
        "backend={} engine={} connected={} state={} reason={} detail={}",
        status.backend_id,
        status.engine_id,
        status.connected,
        service_state_name(status.state),
        status_reason_name(status.reason),
        status.detail
    )
}

/// `page=2/3 total=14 highlight=0 candidates=腻,逆`; with no candidates it is `page=none`.
pub fn page_fields(page: Option<&CandidatePage>) -> String {
    match page {
        None => "page=none".to_string(),
        Some(page) => format!(
            "page={}/{} total={} highlight={} candidates={}",
            page.page_index + 1,
            page.page_count,
            page.total,
            page.highlight_in_page,
            page.texts.join(",")
        ),
    }
}

/// Fields of one pinyin result (without the prefix): `outcome=... preedit=... cursor=... commit=... composition_lost=... page...`
pub fn result_fields(result: &PinyinResult) -> String {
    format!(
        "outcome={} preedit={} cursor={} commit={} composition_lost={} {}",
        outcome_name(result.code),
        result.preedit,
        result.cursor,
        result.commit_text,
        result.composition_lost,
        page_fields(result.page.as_ref())
    )
}

/// One step of key-by-key input: `step=1 key=n outcome=composing ...`
pub fn step_line(step: usize, key: char, result: &PinyinResult) -> String {
    format!("step={step} key={key} {}", result_fields(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinshuo_proto::client::{CandidatePage, PinyinResult};

    fn page(index: u32, count: u32, total: u32, texts: &[&str]) -> CandidatePage {
        CandidatePage {
            snapshot: 1,
            page_index: index,
            page_count: count,
            page_size: 5,
            total,
            texts: texts.iter().map(|t| t.to_string()).collect(),
            highlight_in_page: 0,
        }
    }

    #[test]
    fn step_line_has_fixed_field_order_and_values() {
        let result = PinyinResult {
            code: PinyinOutcome::Composing as i32,
            commit_text: String::new(),
            preedit: "ni".to_string(),
            cursor: 2,
            page: Some(page(0, 2, 7, &["你", "尼", "泥", "拟", "呢"])),
            composition_lost: false,
        };
        assert_eq!(
            step_line(2, 'i', &result),
            "step=2 key=i outcome=composing preedit=ni cursor=2 commit= composition_lost=false page=1/2 total=7 highlight=0 candidates=你,尼,泥,拟,呢"
        );
    }

    #[test]
    fn enum_names_are_lowercase_without_prefix() {
        assert_eq!(
            service_state_name(ServiceState::Unavailable as i32),
            "unavailable"
        );
        assert_eq!(status_reason_name(StatusReason::None as i32), "none");
        assert_eq!(outcome_name(PinyinOutcome::Committed as i32), "committed");
        assert_eq!(capability_name(Capability::Pinyin as i32), "pinyin");
        assert_eq!(service_state_name(99), "unknown");
    }

    #[test]
    fn missing_page_is_marked_none() {
        assert_eq!(page_fields(None), "page=none");
    }
}
