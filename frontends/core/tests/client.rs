//! Direct-call tests of `Client`: business error codes, snapshot checks, protocol version, capability snapshot, connection address. Runs against the in-process fake Gateway.

mod common;

use std::time::Duration;

use common::*;
use pinshuo_frontend_core::{
    FailureKind, GatewayAddress, ErrorCode, PageDirection, DEFAULT_CALL_TIMEOUT,
};

#[test]
fn a_stale_snapshot_on_select_is_refused_as_stale_candidates() {
    let dir = tempfile::tempdir().unwrap();
    let gw = FakeGateway::start_unix(&socket_path(&dir));
    let client = client_for(&gw.address, "test");

    let id = client.open_session().unwrap();
    let typed = client.pinyin_key(&id, 0x4E).unwrap(); // N
    assert_eq!(typed.preedit, "n");
    let typed = client.pinyin_key(&id, 0x49).unwrap(); // I
    assert_eq!(typed.preedit, "ni");
    let snapshot = typed.page.as_ref().expect("candidates").snapshot;
    assert_eq!(snapshot, 2, "two letters, the snapshot number goes from 0 up to 2");

    let failure = client.pinyin_select(&id, 0, snapshot + 7).unwrap_err();
    assert_eq!(failure.kind, FailureKind::Refused);
    assert_eq!(failure.code, ErrorCode::StaleCandidates);
    assert_eq!(failure.detail, "PinyinSelect refused with ClientError code 8");

    // Snapshot 0 means no check; the pick still succeeds.
    let chosen = client.pinyin_select(&id, 0, 0).unwrap();
    assert_eq!(chosen.commit_text, "你");
}

#[test]
fn a_candidate_index_past_the_page_is_refused_as_invalid_candidate() {
    let dir = tempfile::tempdir().unwrap();
    let gw = FakeGateway::start_unix(&socket_path(&dir));
    let client = client_for(&gw.address, "test");
    let id = client.open_session().unwrap();
    client.pinyin_key(&id, 0x48).unwrap(); // H
    client.pinyin_key(&id, 0x41).unwrap(); // A
    client.pinyin_key(&id, 0x4F).unwrap(); // O: "hao" has only 5 candidates

    let failure = client.pinyin_select(&id, 5, 0).unwrap_err();
    assert_eq!(failure.code, ErrorCode::InvalidCandidate);
    assert_eq!(failure.detail, "PinyinSelect refused with ClientError code 9");
}

#[test]
fn paging_reports_the_new_current_page_and_stops_at_the_ends() {
    let dir = tempfile::tempdir().unwrap();
    let gw = FakeGateway::start_unix(&socket_path(&dir));
    let client = client_for(&gw.address, "test");
    let id = client.open_session().unwrap();
    client.pinyin_key(&id, 0x4E).unwrap();
    client.pinyin_key(&id, 0x49).unwrap();

    let first = client.pinyin_page(&id, PageDirection::Previous).unwrap();
    assert_eq!(first.page_index, 0, "paging back from page 1 stays on page 1");
    let second = client.pinyin_page(&id, PageDirection::Next).unwrap();
    assert_eq!(second.page_index, 1);
    assert_eq!(second.texts, vec!["拟", "腻", "逆", "匿", "溺"]);
    let third = client.pinyin_page(&id, PageDirection::Next).unwrap();
    assert_eq!(third.page_index, 2);
    assert_eq!(third.texts, vec!["昵", "呢"], "page 3 holds candidates 11 and 12");
    let past_end = client.pinyin_page(&id, PageDirection::Next).unwrap();
    assert_eq!(past_end.page_index, 2, "paging past the last page stays on the last page");
    assert_eq!(past_end.page_count, 3);
    assert_eq!(past_end.total, 12);
}

#[test]
fn calls_on_a_closed_or_unknown_session_are_refused_as_unknown_session() {
    let dir = tempfile::tempdir().unwrap();
    let gw = FakeGateway::start_unix(&socket_path(&dir));
    let client = client_for(&gw.address, "test");
    let id = client.open_session().unwrap();
    client.close_session(&id).unwrap();

    let failure = client.pinyin_key(&id, 0x4E).unwrap_err();
    assert!(failure.is_unknown_session());
    assert_eq!(failure.detail, "PinyinKey refused with ClientError code 2");

    let failure = client.close_session(&id).unwrap_err();
    assert_eq!(failure.code, ErrorCode::UnknownSession, "closed twice");
    assert!(client.pinyin_reset("never-opened").unwrap_err().is_unknown_session());
    assert!(client.pinyin_page("never-opened", PageDirection::Next).unwrap_err().is_unknown_session());
}

#[test]
fn a_gateway_speaking_another_protocol_version_is_refused_at_open() {
    let dir = tempfile::tempdir().unwrap();
    let gw = FakeGateway::start_unix(&socket_path(&dir));
    gw.state.lock().unwrap().protocol_version = 2;
    let client = client_for(&gw.address, "test");

    let failure = client.open_session().unwrap_err();
    assert_eq!(failure.kind, FailureKind::Transport, "a protocol mismatch is not a business refusal from the Gateway");
    assert_eq!(
        failure.detail,
        "OpenSession: Gateway speaks client protocol 2, this frontend speaks 1"
    );
}

#[test]
fn capabilities_report_whether_pinyin_is_usable_right_now() {
    let dir = tempfile::tempdir().unwrap();
    let gw = FakeGateway::start_unix(&socket_path(&dir));
    let client = client_for(&gw.address, "test");

    let caps = client.get_capabilities().unwrap();
    assert_eq!(caps.protocol_version, 1);
    assert!(caps.pinyin_usable);

    gw.set_pinyin_unavailable(true);
    let caps = client.get_capabilities().unwrap();
    assert!(!caps.pinyin_usable);
}

#[test]
fn a_frontend_that_connects_to_nothing_gets_a_transport_failure_not_a_panic() {
    let port = free_port();
    let address = GatewayAddress::Tcp(format!("127.0.0.1:{port}").parse().unwrap());
    let client = client_with_timeout(&address, Duration::from_millis(500), "test");
    let failure = client.get_capabilities().unwrap_err();
    assert_eq!(failure.kind, FailureKind::Transport);
    assert!(failure.detail.starts_with("GetCapabilities failed with gRPC status "), "{}", failure.detail);
}

#[test]
fn the_default_timeouts_are_the_ones_documented() {
    assert_eq!(DEFAULT_CALL_TIMEOUT, Duration::from_millis(700));
    assert_eq!(pinshuo_frontend_core::DEFAULT_SELECT_TIMEOUT, Duration::from_millis(2500));
}
