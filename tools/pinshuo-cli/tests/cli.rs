//! End-to-end tests of the command line: starts the real `pinshuo-cli` binary, runs it against a fake ClientService server, and asserts standard output,
//! standard error and the exit code. Assertions use exact values; changing any output or exit code makes them fail.

mod support;

use std::process::Command;

use support::{run_cli, run_cli_with_stdin, spawn_tcp, spawn_unix, stderr_text, stdout_text};

const STEP_N: &str =
    "step=1 key=n outcome=composing preedit=n cursor=1 commit= composition_lost=false page=none\n";
const STEP_NI: &str = "step=2 key=i outcome=composing preedit=ni cursor=2 commit= composition_lost=false page=1/2 total=7 highlight=0 candidates=你,尼,泥,拟,呢\n";

#[test]
fn status_prints_capabilities_and_backend_and_exits_0() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = run_cli(Some(&server.address), &["status"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert_eq!(
        stdout_text(&output),
        "protocol_version=1\n\
         capability=pinyin state=available reason=none usable=true detail=\n\
         backend=wanxiang engine=wanxiang connected=true state=available reason=none detail=\n"
    );
}

#[test]
fn status_exits_3_when_pinyin_backend_is_down() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    server.set_usable(false);
    let output = run_cli(Some(&server.address), &["status"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(
        stdout_text(&output),
        "protocol_version=1\n\
         capability=pinyin state=unavailable reason=unreachable usable=false detail=\n\
         backend=wanxiang engine=wanxiang connected=false state=unavailable reason=unreachable detail=\n"
    );
    assert_eq!(stderr_text(&output), "pinshuo-cli: pinyin capability is currently unavailable\n");
}

#[test]
fn type_prints_preedit_and_candidate_page_for_each_key() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = run_cli(Some(&server.address), &["type", "ni"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert_eq!(stdout_text(&output), format!("{STEP_N}{STEP_NI}"));
}

#[test]
fn type_exits_3_and_prints_nothing_when_backend_is_down() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    server.set_usable(false);
    let output = run_cli(Some(&server.address), &["type", "ni"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout_text(&output), "");
    assert_eq!(
        stderr_text(&output),
        "pinshuo-cli: pinyin capability unavailable(capability_unavailable): pinyin backend unavailable\n"
    );
}

#[test]
fn pick_commits_the_chosen_candidate_on_the_first_page() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = run_cli(Some(&server.address), &["pick", "ni", "--index", "1"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert_eq!(
        stdout_text(&output),
        format!(
            "{STEP_N}{STEP_NI}\
             action=pick index=1 outcome=committed preedit= cursor=0 commit=尼 composition_lost=false page=none\n"
        )
    );
}

#[test]
fn pick_index_outside_the_page_exits_1_with_gateway_code() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = run_cli(Some(&server.address), &["pick", "ni", "--index", "9"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr_text(&output),
        "pinshuo-cli: Gateway returned an error(invalid_candidate): no such candidate on this page\n"
    );
    // The error message does not echo the pinyin.
    assert!(!stderr_text(&output).contains("ni"));
}

#[test]
fn session_pages_then_picks_on_the_second_page_then_resets() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = run_cli(Some(&server.address), &["session", "ni", "--index", "0"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert_eq!(
        stdout_text(&output),
        format!(
            "{STEP_N}{STEP_NI}\
             action=page direction=next page=2/2 total=7 highlight=0 candidates=腻,逆\n\
             action=pick index=0 outcome=committed preedit= cursor=0 commit=腻 composition_lost=false page=none\n\
             action=reset\n"
        )
    );
}

#[test]
fn session_skips_paging_when_there_is_only_one_page() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = run_cli(Some(&server.address), &["session", "hao", "--index", "2"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert_eq!(
        stdout_text(&output),
        "step=1 key=h outcome=composing preedit=h cursor=1 commit= composition_lost=false page=none\n\
         step=2 key=a outcome=composing preedit=ha cursor=2 commit= composition_lost=false page=none\n\
         step=3 key=o outcome=composing preedit=hao cursor=3 commit= composition_lost=false page=1/1 total=3 highlight=0 candidates=好,号,毫\n\
         action=page skipped=single_page page=1/1 total=3 highlight=0 candidates=好,号,毫\n\
         action=pick index=2 outcome=committed preedit= cursor=0 commit=毫 composition_lost=false page=none\n\
         action=reset\n"
    );
}

#[test]
fn session_interactive_reads_commands_from_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = run_cli_with_stdin(
        Some(&server.address),
        &["session", "--interactive"],
        "type ni\nnext\npick 0\nquit\n",
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert_eq!(
        stdout_text(&output),
        format!(
            "{STEP_N}{STEP_NI}\
             action=page direction=next page=2/2 total=7 highlight=0 candidates=腻,逆\n\
             action=pick index=0 outcome=committed preedit= cursor=0 commit=腻 composition_lost=false page=none\n"
        )
    );
}

#[test]
fn session_interactive_unknown_command_is_reported_and_sets_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = run_cli_with_stdin(
        Some(&server.address),
        &["session", "--interactive"],
        "bogus\ntype ni\nquit\n",
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr_text(&output).contains("unknown command"),
        "stderr: {}",
        stderr_text(&output)
    );
    // The type command after an unknown command still runs.
    assert_eq!(stdout_text(&output), format!("{STEP_N}{STEP_NI}"));
}

#[test]
fn invalid_pinyin_is_rejected_before_connecting() {
    // Pinyin errors are reported even without an address: argument checks run before connecting.
    let output = run_cli(None, &["type", "ni2"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout_text(&output), "");
    assert_eq!(
        stderr_text(&output),
        "pinshuo-cli: character 3 is not a letter from a to z\n"
    );
}

#[test]
fn missing_address_exits_2() {
    let output = run_cli(None, &["status"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        stderr_text(&output),
        "pinshuo-cli: missing Gateway address: use --address or the environment variable PINSHUO_GATEWAY_ADDR\n"
    );
}

#[test]
fn address_can_come_from_environment() {
    let dir = tempfile::tempdir().unwrap();
    let server = spawn_unix(dir.path());
    let output = Command::new(env!("CARGO_BIN_EXE_pinshuo-cli"))
        .arg("status")
        .env("PINSHUO_GATEWAY_ADDR", &server.address)
        .output()
        .expect("start pinshuo-cli");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert!(stdout_text(&output).starts_with("protocol_version=1\n"));
}

#[test]
fn tcp_loopback_address_works() {
    let server = spawn_tcp();
    let output = run_cli(Some(&server.address), &["type", "ni"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        stderr_text(&output)
    );
    assert_eq!(stdout_text(&output), format!("{STEP_N}{STEP_NI}"));
}

#[test]
fn connection_failure_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let missing = format!("unix:{}", dir.path().join("absent.sock").display());
    let output = run_cli(Some(&missing), &["status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_text(&output).starts_with("pinshuo-cli: failed to connect to Gateway:"));
}

#[test]
fn invalid_address_exits_2() {
    let output = run_cli(Some("tcp:0.0.0.0:7001"), &["status"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_text(&output).contains("tcp address must be a loopback address"));
}
