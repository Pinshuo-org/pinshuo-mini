//! Fake Gateway for e2e (the executable example `ibus-fake-gateway`).
//!
//! Usage: `ibus-fake-gateway <unix-socket path>`. After startup it prints `ready` and keeps running until killed.
//! The implementation and shared test code are both in the core's `tests/common/mod.rs`; this only wraps it in a process and does not duplicate it.
//! Only the pinyin table `ni` and `hao`; there is no fault injection (that is in the core's tests).

#[path = "../../../core/tests/common/mod.rs"]
#[allow(dead_code)]
mod common;

use std::io::Write;
use std::path::Path;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: ibus-fake-gateway <unix-socket path>");
        std::process::exit(2);
    };
    // The server runs on the core's shared runtime; the main thread here only needs to keep the process alive.
    let _gateway = common::FakeGateway::start_unix(Path::new(&path));
    println!("ready");
    let _ = std::io::stdout().flush();
    loop {
        std::thread::park();
    }
}
