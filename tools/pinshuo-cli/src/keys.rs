//! 拼音字母到虚拟键码的映射。协议的 `KeyEvent` 用 Windows 虚拟键码:字母 A 到 Z 为 0x41 到 0x5A。
//!
//! 命令行只接受 ASCII 字母(大小写都行)。出错时只报告第几个字符不合法,不回显输入内容。

/// 输入串不合法。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeysError {
    /// 空串。
    Empty,
    /// 第几个字符(从 1 开始)不是字母。
    NotLetter(usize),
}

impl KeysError {
    /// 给人看的说明,不含输入内容。
    pub fn message(&self) -> String {
        match self {
            KeysError::Empty => "拼音不能为空".to_string(),
            KeysError::NotLetter(position) => {
                format!("第 {position} 个字符不是 a 到 z 的字母")
            }
        }
    }
}

/// 把拼音串转成虚拟键码序列,每个字母一个键。
pub fn virtual_keys(pinyin: &str) -> Result<Vec<u32>, KeysError> {
    if pinyin.is_empty() {
        return Err(KeysError::Empty);
    }
    pinyin
        .chars()
        .enumerate()
        .map(|(index, c)| {
            if c.is_ascii_alphabetic() {
                Ok(c.to_ascii_uppercase() as u32)
            } else {
                Err(KeysError::NotLetter(index + 1))
            }
        })
        .collect()
}

/// 虚拟键码转回小写字母,用于步骤输出(`key=n`)。非字母返回 `?`。
pub fn key_label(virtual_key: u32) -> char {
    match char::from_u32(virtual_key) {
        Some(c) if c.is_ascii_uppercase() => c.to_ascii_lowercase(),
        _ => '?',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_map_to_uppercase_virtual_keys() {
        assert_eq!(virtual_keys("ni").unwrap(), vec![0x4E, 0x49]);
        assert_eq!(virtual_keys("NI").unwrap(), vec![0x4E, 0x49]);
        assert_eq!(virtual_keys("a").unwrap(), vec![0x41]);
        assert_eq!(virtual_keys("z").unwrap(), vec![0x5A]);
    }

    #[test]
    fn reports_position_of_first_non_letter_without_echoing_input() {
        let err = virtual_keys("ni2").unwrap_err();
        assert_eq!(err, KeysError::NotLetter(3));
        let message = err.message();
        assert_eq!(message, "第 3 个字符不是 a 到 z 的字母");
        assert!(!message.contains("ni"));
        assert_eq!(virtual_keys(""), Err(KeysError::Empty));
        assert_eq!(key_label(0x4E), 'n');
    }
}
