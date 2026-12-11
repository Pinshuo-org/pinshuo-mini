//! 集成测试用的假 Gateway(可执行文件)。
//!
//! 用法:`pinshuo-fcitx5-fake-gateway --listen <unix:/绝对路径|tcp:127.0.0.1:端口> --snapshot <文件>`。
//! 启动后打印 `ready` 并一直运行,直到被杀掉。实现和测试共用件都在核心的 `tests/common/mod.rs`,这里只是把它包成进程。
//! 拼音表只有 `ni`、`hao`(见那个文件);没有故障注入,断开和重连由测试杀掉进程再起一个来做。
//!
//! 测试看到的 Gateway 一侧:`--snapshot` 文件每 20 毫秒原子地重写一次,内容是
//! `sessions=<会话数>`、每个方法的调用次数(`<方法>=<次数>`)和 `keys=<收到的虚拟键,十六进制,空格分隔>`。
//! 这些只有会话数、方法名和虚拟键码,没有拼音和候选文字。

#[path = "../../../core/tests/common/mod.rs"]
#[allow(dead_code)]
mod common;

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use pinshuo_frontend_core::GatewayAddress;

fn usage() -> ! {
    eprintln!("usage: pinshuo-fcitx5-fake-gateway --listen <unix:/path|tcp:127.0.0.1:port> --snapshot <file>");
    std::process::exit(2);
}

fn snapshot_text(gateway: &common::FakeGateway) -> String {
    let state = gateway.state.lock().unwrap();
    let mut calls: Vec<_> = state.calls.iter().collect();
    calls.sort();
    let mut text = format!("sessions={}\n", state.sessions.len());
    for (method, count) in calls {
        text.push_str(&format!("{method}={count}\n"));
    }
    let keys: Vec<String> = state.keys_received.iter().map(|k| format!("{k:x}")).collect();
    text.push_str(&format!("keys={}\n", keys.join(" ")));
    text
}

fn main() {
    let mut listen = None;
    let mut snapshot = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--listen" => listen = args.next(),
            "--snapshot" => snapshot = args.next().map(PathBuf::from),
            _ => usage(),
        }
    }
    let (Some(listen), Some(snapshot)) = (listen, snapshot) else { usage() };
    let address = GatewayAddress::parse(&listen).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    // 服务端跑在核心的共享运行时上;这里的主线程只负责写快照。
    let gateway = match &address {
        GatewayAddress::Unix(path) => common::FakeGateway::start_unix(path),
        GatewayAddress::Tcp(addr) => common::FakeGateway::start_tcp(addr.port()),
    };
    let temporary = snapshot.with_extension("tmp");
    let write_snapshot = || {
        if std::fs::write(&temporary, snapshot_text(&gateway)).is_ok() {
            let _ = std::fs::rename(&temporary, &snapshot);
        }
    };
    write_snapshot(); // 第一份快照先写好再说 ready:测试一看到 ready 就能读
    println!("ready");
    let _ = std::io::stdout().flush();
    loop {
        std::thread::sleep(Duration::from_millis(20));
        write_snapshot();
    }
}
