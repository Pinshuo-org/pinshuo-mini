//! e2e 用的假 Gateway(可执行的 example `ibus-fake-gateway`)。
//!
//! 用法:`ibus-fake-gateway <unix-socket 路径>`。启动后打印 `ready` 并一直运行,直到被杀掉。
//! 实现和测试共用件都在核心的 `tests/common/mod.rs`,这里只是把它包成进程,不另写一份。
//! 只有拼音表 `ni`、`hao`;没有故障注入(那些在核心的测试里)。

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
    // 服务端跑在核心的共享运行时上;这里的主线程只需要保持进程存活。
    let _gateway = common::FakeGateway::start_unix(Path::new(&path));
    println!("ready");
    let _ = std::io::stdout().flush();
    loop {
        std::thread::park();
    }
}
