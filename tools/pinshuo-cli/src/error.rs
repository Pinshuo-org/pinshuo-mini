//! 命令行错误和退出码。
//!
//! 退出码:0 成功;1 连接或请求失败(传输错误、Gateway 业务错误、输出失败);
//! 2 命令或参数无效(未发请求);3 拼音能力不可用(Gateway 报告不可用,或按键返回 CAPABILITY_UNAVAILABLE)。
//! 错误信息只说明原因,不回显输入的拼音。

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    /// 命令或参数无效,未发请求。退出码 2。
    Usage(String),
    /// 连接或请求失败。退出码 1。
    Failed(String),
    /// 拼音能力不可用。退出码 3。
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
        CliError::Failed(format!("写输出失败: {err}"))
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
