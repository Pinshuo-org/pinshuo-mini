//! Standalone fake Gateway for desktop tests: listens on a temporary port on 127.0.0.1, writes its address (`tcp:127.0.0.1:port`) to the file named by the first argument, then keeps running until it is stopped.
//! The pinyin table only has `ni` and `hao`: typing n, i gives the candidates 你尼妮泥倪 (first page), and digit 1 picks the first one ("你" is committed).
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
    // Keeps running until it is stopped.
    loop {
        std::thread::park();
    }
}
