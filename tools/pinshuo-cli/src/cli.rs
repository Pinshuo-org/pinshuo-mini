//! Command-line arguments (clap) and argument checks. Argument checks do not need a Gateway connection: invalid pinyin is reported before any request is sent.

use clap::{Parser, Subcommand};

use crate::error::CliError;
use crate::keys;

/// Environment variable name: used as the Gateway address when `--address` is not given. Same name the frontends use.
pub const ADDRESS_ENV: &str = "PINSHUO_GATEWAY_ADDR";

#[derive(Debug, Parser)]
#[command(
    name = "pinshuo-cli",
    version,
    about = "Pinshuo mini command-line client: for testing and smoke checks only, not a product frontend. Output is key=value lines, suitable for script assertions.",
    after_help = "Exit codes: 0 success; 1 connection or request failed; 2 invalid arguments (no request sent); 3 pinyin capability unavailable."
)]
pub struct Cli {
    /// Gateway address: unix:/absolute/path, or tcp:127.0.0.1:port. When omitted, the PINSHUO_GATEWAY_ADDR environment variable is read.
    #[arg(long, value_name = "ADDR", global = true)]
    pub address: Option<String>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// Query capability and backend status. Exit code is 3 when pinyin is unavailable.
    Status,

    /// Open a session, type pinyin key by key, print the preedit and candidate page at each step, then close the session.
    Type {
        /// Pinyin letters, for example ni
        pinyin: String,
    },

    /// Type pinyin, then pick a candidate to commit. index is the index on the page, starting from 0.
    Pick {
        /// Pinyin letters, for example ni
        pinyin: String,
        /// Index on the page, starting from 0
        #[arg(long, default_value_t = 0)]
        index: u32,
    },

    /// One full input: type → page to the next page → pick → reset. With --interactive, commands are read line by line from standard input.
    Session {
        /// Pinyin letters (scripted mode)
        pinyin: Option<String>,

        /// Index on the page after paging, starting from 0 (scripted mode)
        #[arg(long, default_value_t = 0)]
        index: u32,

        /// Interactive: read type/next/prev/pick/reset/quit line by line from standard input
        #[arg(long)]
        interactive: bool,
    },
}

impl Command {
    /// Check arguments before sending any request. Returns [`CliError::Usage`] when invalid; the error message does not echo the pinyin.
    pub fn validate(&self) -> Result<(), CliError> {
        match self {
            Command::Status => Ok(()),
            Command::Type { pinyin } | Command::Pick { pinyin, .. } => validate_pinyin(pinyin),
            Command::Session {
                pinyin,
                interactive,
                ..
            } => match (pinyin, interactive) {
                (Some(_), true) => Err(CliError::Usage(
                    "--interactive does not accept a pinyin string; type pinyin with the type command".to_string(),
                )),
                (None, false) => Err(CliError::Usage(
                    "a pinyin string is required, or add --interactive to read commands from standard input".to_string(),
                )),
                (Some(pinyin), false) => validate_pinyin(pinyin),
                (None, true) => Ok(()),
            },
        }
    }
}

fn validate_pinyin(pinyin: &str) -> Result<(), CliError> {
    keys::virtual_keys(pinyin)
        .map(|_| ())
        .map_err(|err| CliError::Usage(err.message()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_needs_pinyin_or_interactive_but_not_both() {
        let both = Command::Session {
            pinyin: Some("ni".to_string()),
            index: 0,
            interactive: true,
        };
        assert!(matches!(both.validate(), Err(CliError::Usage(_))));
        let neither = Command::Session {
            pinyin: None,
            index: 0,
            interactive: false,
        };
        assert!(matches!(neither.validate(), Err(CliError::Usage(_))));
        let interactive = Command::Session {
            pinyin: None,
            index: 0,
            interactive: true,
        };
        assert_eq!(interactive.validate(), Ok(()));
    }

    #[test]
    fn invalid_pinyin_is_usage_error_without_echo() {
        let err = Command::Type {
            pinyin: "ni2".to_string(),
        }
        .validate()
        .unwrap_err();
        assert_eq!(err.exit_code(), 2);
        assert_eq!(err.message(), "character 3 is not a letter from a to z");
    }
}
