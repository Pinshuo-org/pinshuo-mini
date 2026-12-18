//! Smoke test against a running Wanxiang backend (real librime plus real Wanxiang data). Ignored by default.
//!
//! Run with `backends/wanxiang/tests/smoke-real-wanxiang.sh <Wanxiang data directory>`: the script starts the container, waits for ready, and runs this test.
//! Or run it manually:`PINSHUO_WANXIANG_SOCKET=/run/pinshuo/wanxiang.sock cargo test -p pinshuo-backend-wanxiang
//! --test smoke_live -- --ignored --nocapture`。
//!
//! It verifies what the automatic tests cannot: the real Wanxiang scheme (Lua, grammar model) deploys in the container, accepts key presses, and has latency within the Gateway's timeout.
//! Assertions rely only on Wanxiang's most stable behavior; candidate ordering changes with the Wanxiang version and the user dictionary (which learns from selections), so only presence and rough position are asserted.

use std::time::{Duration, Instant};

use hyper_util::rt::TokioIo;
use pinshuo_proto::engine::engine_service_client::EngineServiceClient;
use pinshuo_proto::engine::{
    pinyin_key_response, pinyin_select_response, GetHealthRequest, HealthState, KeyEvent,
    PinyinCode, PinyinKeyRequest, PinyinResult, PinyinSelectRequest, SelectKey,
};
use tokio::net::UnixStream;
use tonic::transport::{Channel, Endpoint, Uri};
use tower::service_fn;

type Client = EngineServiceClient<Channel>;

/// Reference for the Gateway's per-request timeout ceiling for the pinyin backend (500 ms by default in the full Gateway configuration).
const LATENCY_BUDGET: Duration = Duration::from_millis(500);

async fn connect(path: String) -> Client {
    let channel = Endpoint::try_from("http://[::]:50051")
        .expect("endpoint")
        .connect_with_connector(service_fn(move |_: Uri| {
            let path = path.clone();
            async move { Ok::<_, std::io::Error>(TokioIo::new(UnixStream::connect(path).await?)) }
        }))
        .await
        .expect("connect to the Wanxiang backend socket");
    EngineServiceClient::new(channel)
}

async fn press(client: &mut Client, vk: u32, worst: &mut Duration) -> PinyinResult {
    let started = Instant::now();
    let response = client
        .pinyin_key(PinyinKeyRequest {
            session_id: "smoke".to_string(),
            key: Some(KeyEvent {
                virtual_key: vk,
                modifiers: None,
            }),
            candidate_page_size: 0,
        })
        .await
        .expect("PinyinKey")
        .into_inner();
    *worst = (*worst).max(started.elapsed());
    match response.outcome.expect("outcome") {
        pinyin_key_response::Outcome::Result(r) => r,
        pinyin_key_response::Outcome::Error(e) => panic!("key press rejected: {e:?}"),
    }
}

async fn type_text(client: &mut Client, text: &str, worst: &mut Duration) -> PinyinResult {
    let mut last = None;
    for c in text.chars() {
        last = Some(press(client, c.to_ascii_uppercase() as u32, worst).await);
    }
    last.expect("at least one letter")
}

async fn select(client: &mut Client, result: &PinyinResult, index: usize) -> PinyinResult {
    let list = result.candidates.as_ref().expect("candidates");
    let response = client
        .pinyin_select(PinyinSelectRequest {
            session_id: "smoke".to_string(),
            snapshot: list.snapshot,
            index: index as u32,
            select_key: SelectKey::Space as i32,
        })
        .await
        .expect("PinyinSelect")
        .into_inner();
    match response.outcome.expect("outcome") {
        pinyin_select_response::Outcome::Result(r) => r,
        pinyin_select_response::Outcome::Error(e) => panic!("selection rejected: {e:?}"),
    }
}

fn index_of(result: &PinyinResult, text: &str) -> usize {
    let texts = &result.candidates.as_ref().expect("candidates").texts;
    texts
        .iter()
        .position(|t| t == text)
        .unwrap_or_else(|| panic!("candidates should include {text}: {texts:?}"))
}

#[tokio::test]
#[ignore = "needs a running Wanxiang backend, see the file header"]
async fn real_wanxiang_types_chinese() {
    let path = std::env::var("PINSHUO_WANXIANG_SOCKET")
        .expect("set PINSHUO_WANXIANG_SOCKET to the Wanxiang backend socket path");
    let ready_timeout = Duration::from_secs(
        std::env::var("PINSHUO_WANXIANG_READY_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(240),
    );
    let mut client = connect(path).await;

    // Wait for ready: the first run has to deploy the Wanxiang scheme (compile dictionaries), which can take ten seconds to a few minutes.
    let started = Instant::now();
    loop {
        let health = client.get_health(GetHealthRequest {}).await.expect("GetHealth").into_inner();
        if health.state == HealthState::Ready as i32 {
            println!("ready, waited {:.1} s", started.elapsed().as_secs_f32());
            break;
        }
        assert!(
            started.elapsed() < ready_timeout,
            "still not ready after {:?}: status {} reason {} detail {}",
            ready_timeout,
            health.state,
            health.reason,
            health.detail
        );
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    let mut worst = Duration::ZERO;

    // Full pinyin: nihao -> 你好.
    let result = type_text(&mut client, "nihao", &mut worst).await;
    assert_eq!(PinyinCode::try_from(result.code).unwrap(), PinyinCode::Composing);
    let texts = &result.candidates.as_ref().unwrap().texts;
    println!("nihao has {} candidates; first 5 {:?}", texts.len(), &texts[..texts.len().min(5)]);
    assert!(texts.len() >= 3 && texts.len() <= 100, "candidate count should be between 3 and 100 (cap 100)");
    // Wanxiang learns the user's choices (user dictionary), so the top candidate is not fixed; only assert that 你好 ranks within the first page.
    let index = index_of(&result, "你好");
    assert!(index < 5, "你好 should rank within the top 5, actual position {}", index + 1);
    let done = select(&mut client, &result, index).await;
    assert_eq!(PinyinCode::try_from(done.code).unwrap(), PinyinCode::Committed);
    assert_eq!(done.commit_text, "你好");

    // Phrase: zhongguo → 中国.
    let result = type_text(&mut client, "zhongguo", &mut worst).await;
    let done = select(&mut client, &result, index_of(&result, "中国")).await;
    assert_eq!(done.commit_text, "中国");

    // Partial selection commits the selected text on the spot and leaves only pinyin in the pre-edit; Esc cancels the rest.
    let result = type_text(&mut client, "nihaoma", &mut worst).await;
    let partial = select(&mut client, &result, index_of(&result, "你好")).await;
    assert_eq!(PinyinCode::try_from(partial.code).unwrap(), PinyinCode::Committed);
    assert_eq!(partial.commit_text, "你好");
    assert_eq!(partial.preedit.replace('\'', ""), "ma", "pre-edit keeps only pinyin: {:?}", partial.preedit);
    assert!(
        partial.preedit.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\''),
        "pre-edit may only contain letters and apostrophes (the Gateway replay requires this), got {:?}",
        partial.preedit
    );
    let cancelled = press(&mut client, 0x1B, &mut worst).await;
    assert_eq!(PinyinCode::try_from(cancelled.code).unwrap(), PinyinCode::Cancelled);

    // In the pre-edit, syllables are separated by apostrophes, not spaces.
    let result = type_text(&mut client, "nihao", &mut worst).await;
    assert!(!result.preedit.contains(' '), "pre-edit should not contain spaces: {:?}", result.preedit);
    assert_eq!(result.preedit.replace('\'', ""), "nihao");
    press(&mut client, 0x1B, &mut worst).await;

    // Enter commits the raw pinyin.
    type_text(&mut client, "hello", &mut worst).await;
    let raw = press(&mut client, 0x0D, &mut worst).await;
    assert_eq!(raw.commit_text, "hello");

    println!("slowest single key press {:?} (budget {:?})", worst, LATENCY_BUDGET);
    assert!(worst < LATENCY_BUDGET, "key press latency {worst:?} exceeds budget {LATENCY_BUDGET:?}");
}
