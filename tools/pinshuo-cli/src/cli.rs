//! 命令行参数(clap)和参数检查。参数检查不需要连接 Gateway:无效的拼音在发请求之前就报错。

use clap::{Parser, Subcommand};

use crate::error::CliError;
use crate::keys;

/// 环境变量名:没有写 `--address` 时用它作为 Gateway 地址。与前端用的变量名一致。
pub const ADDRESS_ENV: &str = "PINSHUO_GATEWAY_ADDR";

#[derive(Debug, Parser)]
#[command(
    name = "pinshuo-cli",
    version,
    about = "拼说mini 命令行客户端:只用于测试和冒烟,不是产品前端。输出是 键=值 行,适合脚本断言。",
    after_help = "退出码:0 成功;1 连接或请求失败;2 参数无效(未发请求);3 拼音能力不可用。"
)]
pub struct Cli {
    /// Gateway 地址:unix:/绝对路径,或 tcp:127.0.0.1:端口。不写时读环境变量 PINSHUO_GATEWAY_ADDR
    #[arg(long, value_name = "ADDR", global = true)]
    pub address: Option<String>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// 查询能力和后端状态。拼音不可用时退出码为 3
    Status,

    /// 开一个会话,逐键输入拼音,每步打印预编辑和候选页,然后关闭会话
    Type {
        /// 拼音字母串,例如 ni
        pinyin: String,
    },

    /// 输入拼音后选词上屏。index 是页内下标,从 0 开始
    Pick {
        /// 拼音字母串,例如 ni
        pinyin: String,
        /// 页内下标,从 0 开始
        #[arg(long, default_value_t = 0)]
        index: u32,
    },

    /// 一次完整输入:输入 → 翻到下一页 → 选词 → 重置。加 --interactive 时从标准输入逐行读命令
    Session {
        /// 拼音字母串(脚本化模式)
        pinyin: Option<String>,

        /// 翻页后页内的下标,从 0 开始(脚本化模式)
        #[arg(long, default_value_t = 0)]
        index: u32,

        /// 交互式:从标准输入逐行读取 type/next/prev/pick/reset/quit
        #[arg(long)]
        interactive: bool,
    },
}

impl Command {
    /// 发请求之前检查参数。无效时返回 [`CliError::Usage`],错误信息不回显拼音内容。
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
                    "--interactive 不接受拼音串,拼音用 type 命令输入".to_string(),
                )),
                (None, false) => Err(CliError::Usage(
                    "需要拼音串,或加 --interactive 从标准输入读取命令".to_string(),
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
        assert_eq!(err.message(), "第 3 个字符不是 a 到 z 的字母");
    }
}
