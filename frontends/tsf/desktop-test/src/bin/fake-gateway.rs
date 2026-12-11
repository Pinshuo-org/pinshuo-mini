//! 独立的假 Gateway,给桌面测试用:监听 127.0.0.1 的临时端口,把地址(`tcp:127.0.0.1:端口`)写进第一个参数指定的文件,然后一直运行到被结束。
//! 拼音表只有 `ni` 和 `hao`:输入 n、i 得到候选 你尼妮泥倪(第一页),数字 1 选第一个("你"上屏)。
use pinshuo_mini_tsf_desktop_test::fake_gateway::FakeGateway;

fn main() {
    let gateway = FakeGateway::start(0);
    let text = gateway.address_text();
    if let Some(path) = std::env::args().nth(1) {
        if let Err(e) = std::fs::write(&path, &text) {
            eprintln!("cannot write {path}: {e}");
            std::process::exit(1);
        }
    }
    println!("listening {text}");
    // 一直运行到被结束。
    loop {
        std::thread::park();
    }
}
