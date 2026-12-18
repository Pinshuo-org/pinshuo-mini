//! Maps pinyin letters to virtual key codes. The protocol's `KeyEvent` uses Windows virtual key codes: letters A to Z are 0x41 to 0x5A.
//!
//! The command line accepts only ASCII letters (either case). On error it only reports which character is invalid and does not echo the input.

/// The input string is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeysError {
    /// Empty string.
    Empty,
    /// Which character (starting from 1) is not a letter.
    NotLetter(usize),
}

impl KeysError {
    /// Description for people; contains no input.
    pub fn message(&self) -> String {
        match self {
            KeysError::Empty => "pinyin must not be empty".to_string(),
            KeysError::NotLetter(position) => {
                format!("character {position} is not a letter from a to z")
            }
        }
    }
}

/// Converts a pinyin string into a sequence of virtual key codes, one key per letter.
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

/// Converts a virtual key code back to a lowercase letter, for step output (`key=n`). Non-letters return `?`.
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
        assert_eq!(message, "character 3 is not a letter from a to z");
        assert!(!message.contains("ni"));
        assert_eq!(virtual_keys(""), Err(KeysError::Empty));
        assert_eq!(key_label(0x4E), 'n');
    }
}
