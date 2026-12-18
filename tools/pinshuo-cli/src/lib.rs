//! Pinshuo mini command-line client (library). Queries status, types, pages, picks and resets through the Gateway's `ClientService`.
//!
//! For testing and smoke checks only, not a product frontend: no candidate window, and it does not hook into any input method framework.
//! Output is `key=value` lines with fixed field names and order (see [`format`]); exit codes are in [`error`].
//! Standard output contains candidates and committed text (they are the command's result), but no logs are written; error messages do not echo the input pinyin.
//!
//! Entry point: [`run`] executes one command from the arguments; the flow of each subcommand is in [`commands`].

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

/// Executes one command from the arguments. `input` is read only for `session --interactive`; `out` receives all result lines.
///
/// Checks the arguments first (no Gateway needed), then resolves the address, connects, and finally executes.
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
        // validate() already rules this combination out; an explicit error is still returned here instead of panicking.
        Command::Session { .. } => Err(CliError::Usage(
            "a pinyin string is required, or add --interactive to read commands from standard input".to_string(),
        )),
    }
}

/// `--address` takes precedence; otherwise the environment variable is read. Neither given, or an invalid format, is an argument error.
pub fn resolve_address(flag: Option<&str>) -> Result<Address, CliError> {
    let text = match flag {
        Some(text) => text.to_string(),
        None => std::env::var(ADDRESS_ENV)
            .ok()
            .filter(|text| !text.is_empty())
            .ok_or_else(|| {
                CliError::Usage(format!(
                    "missing Gateway address: use --address or the environment variable {ADDRESS_ENV}"
                ))
            })?,
    };
    text.parse::<Address>()
        .map_err(|message| CliError::Usage(format!("invalid Gateway address: {message}")))
}
