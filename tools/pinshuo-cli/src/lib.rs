//! 拼说mini 命令行客户端(库)。通过 Gateway 的 `ClientService` 查状态、打字、翻页、选词、重置。
//!
//! 只用于测试和冒烟,不是产品前端:没有候选窗,也不接入任何输入法框架。
//! 输出是 `键=值` 行,字段名和顺序固定(见 [`format`]);退出码见 [`error`]。
//! 命令行的标准输出会含候选和上屏文字(那是命令的结果),但不写日志;错误信息不回显输入的拼音。
//!
//! 入口:[`run`] 按参数执行一条命令;子命令的流程在 [`commands`]。

pub mod address;
pub mod cli;
pub mod client;
pub mod commands;
pub mod error;
pub mod format;
pub mod keys;

use std::io::{BufRead, Write};

pub use address::Address;
pub use cli::{Cli, Command, ADDRESS_ENV};
pub use client::Client;
pub use error::CliError;

/// 按参数执行一条命令。`input` 只在 `session --interactive` 时读取;`out` 接收所有结果行。
///
/// 先检查参数(不需要 Gateway),再解析地址、连接,最后执行。
pub async fn run<W: Write, R: BufRead>(cli: &Cli, input: R, out: &mut W) -> Result<(), CliError> {
    cli.command.validate()?;
    let address = resolve_address(cli.address.as_deref())?;
    let mut client = Client::connect(&address).await?;
    match &cli.command {
        Command::Status => commands::status(&mut client, out).await,
        Command::Type { pinyin } => commands::type_pinyin(&mut client, out, pinyin).await,
        Command::Pick { pinyin, index } => commands::pick(&mut client, out, pinyin, *index).await,
        Command::Session {
            pinyin: Some(pinyin),
            index,
            ..
        } => commands::session_scripted(&mut client, out, pinyin, *index).await,
        Command::Session {
            pinyin: None,
            interactive: true,
            ..
        } => commands::session_interactive(&mut client, input, out).await,
        // validate() 已排除这一组合;这里仍给出明确错误而不是 panic。
        Command::Session { .. } => Err(CliError::Usage(
            "需要拼音串,或加 --interactive 从标准输入读取命令".to_string(),
        )),
    }
}

/// `--address` 优先,没有时读环境变量。两者都没有或格式无效时都是参数错误。
pub fn resolve_address(flag: Option<&str>) -> Result<Address, CliError> {
    let text = match flag {
        Some(text) => text.to_string(),
        None => std::env::var(ADDRESS_ENV)
            .ok()
            .filter(|text| !text.is_empty())
            .ok_or_else(|| {
                CliError::Usage(format!(
                    "缺少 Gateway 地址:用 --address 或环境变量 {ADDRESS_ENV}"
                ))
            })?,
    };
    text.parse::<Address>()
        .map_err(|message| CliError::Usage(format!("Gateway 地址无效:{message}")))
}
