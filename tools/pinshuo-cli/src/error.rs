//! Command-line errors and exit codes.
//!
//! Exit codes: 0 success; 1 connection or request failed (transport error, Gateway business error, output failure);
//! 2 command or arguments invalid (no request sent); 3 pinyin capability unavailable (Gateway reports it unavailable, or a key returns CAPABILITY_UNAVAILABLE).
//! Error messages only state the cause and do not echo the input pinyin.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    /// Command or arguments invalid; no request sent. Exit code 2.
    Usage(String),
    /// Connection or request failed. Exit code 1.
    Failed(String),
    /// Pinyin capability unavailable. Exit code 3.
    Unavailable(String),
}

impl CliError {
    pub fn exit_code(&self) -> u8 {
        match self {
            CliError::Failed(_) => 1,
            CliError::Usage(_) => 2,
            CliError::Unavailable(_) => 3,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            CliError::Usage(message)
            | CliError::Failed(message)
            | CliError::Unavailable(message) => message,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for CliError {}

impl From<std::io::Error> for CliError {
    fn from(err: std::io::Error) -> Self {
        CliError::Failed(format!("failed to write output: {err}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_are_fixed() {
        assert_eq!(CliError::Failed(String::new()).exit_code(), 1);
        assert_eq!(CliError::Usage(String::new()).exit_code(), 2);
        assert_eq!(CliError::Unavailable(String::new()).exit_code(), 3);
    }
}
