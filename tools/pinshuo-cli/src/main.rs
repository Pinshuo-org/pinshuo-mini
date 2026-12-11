//! `pinshuo-cli` 命令行入口。参数解析和退出码都在库里,这里只负责接好标准输入输出。
//!
//! 退出码:0 成功;1 连接或请求失败;2 参数无效(未发请求);3 拼音能力不可用。

use std::io::BufReader;
use std::process::ExitCode;

use clap::Parser;
use pinshuo_cli::{run, Cli};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut out = std::io::stdout();
    let input = BufReader::new(std::io::stdin());
    match run(&cli, input, &mut out).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("pinshuo-cli: {}", err.message());
            ExitCode::from(err.exit_code())
        }
    }
}
