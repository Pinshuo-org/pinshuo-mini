//! `pinshuo-cli` command-line entry point. Argument parsing and exit codes live in the library; this file only wires up standard input and output.
//!
//! Exit codes: 0 success; 1 connection or request failed; 2 invalid arguments (no request sent); 3 pinyin capability unavailable.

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
