//! Integration tests against real librime (requires librime-devel; without it, the whole file is not compiled).
//!
//! Uses the minimal scheme `mini` in `tests/data/`, with no dependency on Wanxiang data. Verifies how the backend uses librime:
//! deployment, key presses, the full candidate table, partial selection committing on the spot, Enter committing the raw pinyin, Esc, and session independence.
//!
//! librime can only be started once per process, so all scenarios run in order inside one test function.
//! Run in a container: `backends/wanxiang/tests/run-in-container.sh`.
#![cfg(pinshuo_rime)]

use std::path::Path;
use std::sync::Arc;

use pinshuo_backend_wanxiang::engine::{Engine, EngineConfig, Health};
use pinshuo_backend_wanxiang::rime::{RimeIme, RimeOptions};
use pinshuo_proto::engine::{PinyinCode, PinyinResult, SelectKey};

const VK_BACKSPACE: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: u32 = 0x20;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create directory");
    for entry in std::fs::read_dir(from).expect("read directory") {
        let entry = entry.expect("directory entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

fn key(engine: &Engine, session: &str, vk: u32) -> PinyinResult {
    engine
        .pinyin_key(
            session,
            Some(&pinshuo_proto::engine::KeyEvent {
                virtual_key: vk,
                modifiers: None,
            }),
            0,
        )
        .expect("key press must not be rejected")
}

fn type_text(engine: &Engine, session: &str, text: &str) -> PinyinResult {
    let mut last = None;
    for c in text.chars() {
        last = Some(key(engine, session, c.to_ascii_uppercase() as u32));
    }
    last.expect("at least one letter")
}

fn code(result: &PinyinResult) -> PinyinCode {
    PinyinCode::try_from(result.code).expect("known result code")
}

fn texts(result: &PinyinResult) -> Vec<String> {
    result.candidates.as_ref().expect("should carry candidates").texts.clone()
}

fn position(result: &PinyinResult, text: &str) -> u32 {
    texts(result)
        .iter()
        .position(|t| t == text)
        .unwrap_or_else(|| panic!("candidates should include {text}, got {:?}", texts(result))) as u32
}

fn snapshot(result: &PinyinResult) -> u64 {
    result.candidates.as_ref().expect("should carry candidates").snapshot
}

/// librime puts spaces between syllables in the pre-edit ("ni hao"); they are removed for comparison.
/// Removes syllable separators (apostrophes; librime used spaces, and the backend has replaced them with apostrophes).
fn bare(preedit: &str) -> String {
    preedit.replace(['\'', ' '], "")
}

#[test]
fn real_librime_follows_the_protocol() {
    let user = tempfile::tempdir().expect("temporary directory");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data"),
        user.path(),
    );
    let ime = RimeIme::start(&RimeOptions {
        shared_data_dir: user.path().to_path_buf(),
        user_data_dir: user.path().to_path_buf(),
        schema: "mini".to_string(),
        max_candidates: 100,
        log_level: 2,
        full_check: true,
    })
    .expect("librime should start and select the mini scheme");

    let engine = Engine::new(EngineConfig::default());
    engine.attach(Arc::new(ime));
    assert_eq!(engine.health_state(), Health::Ready);

    // 1. Letter combination; the first candidate is the phrase.
    let result = type_text(&engine, "s1", "nihao");
    assert_eq!(code(&result), PinyinCode::Composing);
    assert_eq!(bare(&result.preedit), "nihao");
    assert!(!result.preedit.contains(' '), "syllables are separated by apostrophes, not spaces: {:?}", result.preedit);
    assert_eq!(texts(&result)[0], "你好", "the phrase has the highest weight, so it ranks first");
    assert!(texts(&result).contains(&"你".to_string()), "single-character candidates are also present");

    // 2. Select the top candidate: commit the whole segment.
    let index = position(&result, "你好");
    let committed = engine
        .pinyin_select("s1", snapshot(&result), index, SelectKey::Space as i32)
        .expect("selection");
    assert_eq!(code(&committed), PinyinCode::Committed);
    assert_eq!(committed.commit_text, "你好");
    assert!(committed.candidates.is_none());

    // 3. Partial selection: select "你好" (consumes ni hao), leaving ma. librime itself keeps the selected text in the composition,
    //    the backend extracts it and commits it on the spot, and replays the remaining pinyin into a clean composition: COMMITTED plus a pre-edit with only pinyin.
    let result = type_text(&engine, "s1", "nihaoma");
    let index = position(&result, "你好");
    let partial = engine
        .pinyin_select("s1", snapshot(&result), index, SelectKey::Digit as i32)
        .expect("partial selection");
    assert_eq!(code(&partial), PinyinCode::Committed, "partial selection commits on the spot, per the protocol");
    assert_eq!(partial.commit_text, "你好");
    assert_eq!(bare(&partial.preedit), "ma", "pre-edit has only the remaining pinyin");
    assert!(
        partial.preedit.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\''),
        "pre-edit has only letters and apostrophes: {:?}",
        partial.preedit
    );
    assert!(texts(&partial).contains(&"吗".to_string()));
    assert_ne!(snapshot(&partial), snapshot(&result), "a partial selection issues a new snapshot");

    // 4. Backspace only changes the remaining pinyin; it does not undo a selection already committed.
    let shorter = key(&engine, "s1", VK_BACKSPACE);
    assert_eq!(code(&shorter), PinyinCode::Composing);
    assert_eq!(bare(&shorter.preedit), "m");
    assert_eq!(code(&key(&engine, "s1", VK_BACKSPACE)), PinyinCode::Cancelled);

    // 5. Do it again: select the last segment; commit the rest, and the composition ends.
    let result = type_text(&engine, "s1", "nihaoma");
    let partial = engine
        .pinyin_select("s1", snapshot(&result), position(&result, "你好"), SelectKey::Space as i32)
        .expect("second partial selection");
    let done = engine
        .pinyin_select("s1", snapshot(&partial), position(&partial, "吗"), SelectKey::Space as i32)
        .expect("last segment selection");
    assert_eq!(code(&done), PinyinCode::Committed);
    assert_eq!(done.commit_text, "吗");
    assert!(done.candidates.is_none());

    // 6. Enter commits the raw pinyin.
    type_text(&engine, "s1", "nihao");
    let raw = key(&engine, "s1", VK_RETURN);
    assert_eq!(code(&raw), PinyinCode::Committed);
    assert_eq!(raw.commit_text, "nihao");

    // 7. Esc cancels; with no composition, Esc and space are not handled.
    type_text(&engine, "s1", "ni");
    assert_eq!(code(&key(&engine, "s1", VK_ESCAPE)), PinyinCode::Cancelled);
    assert_eq!(code(&key(&engine, "s1", VK_ESCAPE)), PinyinCode::Unhandled);
    assert_eq!(code(&key(&engine, "s1", VK_SPACE)), PinyinCode::Unhandled);

    // 8. Backspace down to empty: cancelled.
    type_text(&engine, "s1", "n");
    assert_eq!(code(&key(&engine, "s1", VK_BACKSPACE)), PinyinCode::Cancelled);

    // 9. Two sessions compose at the same time, independent of each other.
    let a = type_text(&engine, "A", "ni");
    let b = type_text(&engine, "B", "hao");
    assert_eq!(bare(&a.preedit), "ni");
    assert_eq!(bare(&b.preedit), "hao");
    let done_a = engine
        .pinyin_select("A", snapshot(&a), position(&a, "你"), SelectKey::Space as i32)
        .expect("A selection");
    assert_eq!(done_a.commit_text, "你");
    let done_b = engine
        .pinyin_select("B", snapshot(&b), position(&b, "好"), SelectKey::Space as i32)
        .expect("B selection");
    assert_eq!(done_b.commit_text, "好");

    // 10. Reset: the snapshot is invalidated, and composition can start again.
    let typed = type_text(&engine, "s1", "ni");
    engine.pinyin_reset("s1").expect("reset");
    let stale = engine
        .pinyin_select("s1", snapshot(&typed), 0, SelectKey::Space as i32)
        .expect_err("snapshot invalidated after reset");
    assert_eq!(stale.code, pinshuo_proto::engine::ErrorCode::StaleSnapshot);
    assert_eq!(bare(&type_text(&engine, "s1", "hao").preedit), "hao");
}
