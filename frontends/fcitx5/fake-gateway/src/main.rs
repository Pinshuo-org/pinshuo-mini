//! Fake Gateway for the integration tests (an executable).
//!
//! Usage: `pinshuo-fcitx5-fake-gateway --listen <unix:/absolute/path|tcp:127.0.0.1:port> --snapshot <file>`.
//! After startup it prints `ready` and keeps running until killed. The implementation and shared test code are both in the core's `tests/common/mod.rs`; this only wraps it in a process.
//! The pinyin table has only `ni` and `hao` (see that file); there is no fault injection. Disconnects and reconnects are done by the test, which kills the process and starts another one.
//!
//! The Gateway side as the tests see it: the `--snapshot` file is rewritten atomically every 20 milliseconds, with the contents being
//! `seq=<number of this write>`, `sessions=<session count>`, the call count of each method (`<method>=<count>`), and `keys=<received virtual keys, hex, space-separated>`.
//! These contain only the session count, method names and virtual key codes; no pinyin or candidate text.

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

fn snapshot_text(gateway: &common::FakeGateway, seq: u64) -> String {
    let state = gateway.state.lock().unwrap();
    let mut calls: Vec<_> = state.calls.iter().collect();
    calls.sort();
    let mut text = format!("seq={seq}\nsessions={}\n", state.sessions.len());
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
    // The server runs on the core's shared runtime; the main thread here only writes snapshots.
    let gateway = match &address {
        GatewayAddress::Unix(path) => common::FakeGateway::start_unix(path),
        GatewayAddress::Tcp(addr) => common::FakeGateway::start_tcp(addr.port()),
    };
    let temporary = snapshot.with_extension("tmp");
    let mut seq = 0;
    let mut write_snapshot = || {
        seq += 1;
        if std::fs::write(&temporary, snapshot_text(&gateway, seq)).is_ok() {
            let _ = std::fs::rename(&temporary, &snapshot);
        }
    };
    write_snapshot(); // write the first snapshot before printing ready: the test can read as soon as it sees ready
    println!("ready");
    let _ = std::io::stdout().flush();
    loop {
        std::thread::sleep(Duration::from_millis(20));
        write_snapshot();
    }
}
