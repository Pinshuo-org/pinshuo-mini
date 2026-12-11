//! 命令行的端到端测试:启动真实的 `pinshuo-cli` 二进制,对假 ClientService 服务端执行,断言标准输出、
//! 标准错误和退出码。断言都写具体取值,改坏任一处输出或退出码都会失败。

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
    assert_eq!(stderr_text(&output), "pinshuo-cli: 拼音能力当前不可用\n");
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
        "pinshuo-cli: 拼音能力不可用(capability_unavailable): 拼音后端不可用\n"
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
        "pinshuo-cli: Gateway 返回错误(invalid_candidate): 页内没有这个候选\n"
    );
    // 错误信息不回显拼音。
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
        stderr_text(&output).contains("未知命令"),
        "stderr: {}",
        stderr_text(&output)
    );
    // 未知命令之后的 type 照常执行。
    assert_eq!(stdout_text(&output), format!("{STEP_N}{STEP_NI}"));
}

#[test]
fn invalid_pinyin_is_rejected_before_connecting() {
    // 没有地址也能报告拼音错误:参数检查先于连接。
    let output = run_cli(None, &["type", "ni2"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout_text(&output), "");
    assert_eq!(
        stderr_text(&output),
        "pinshuo-cli: 第 3 个字符不是 a 到 z 的字母\n"
    );
}

#[test]
fn missing_address_exits_2() {
    let output = run_cli(None, &["status"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        stderr_text(&output),
        "pinshuo-cli: 缺少 Gateway 地址:用 --address 或环境变量 PINSHUO_GATEWAY_ADDR\n"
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
        .expect("启动 pinshuo-cli");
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
    assert!(stderr_text(&output).starts_with("pinshuo-cli: 连接 Gateway 失败:"));
}

#[test]
fn invalid_address_exits_2() {
    let output = run_cli(Some("tcp:0.0.0.0:7001"), &["status"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_text(&output).contains("tcp 地址只允许回环地址"));
}
