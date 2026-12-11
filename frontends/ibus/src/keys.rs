//! 哪些按键交给拼音控制器。IBus 的 `state` 位含义见 `ibustypes.h`。
//!
//! 规则与核心的约定一致:抬起事件、带 Ctrl、Alt、Super、Hyper、Meta 或 Shift 的键交还应用。
//! CapsLock(`IBUS_LOCK_MASK`)和 NumLock(`IBUS_MOD2_MASK`)不算修饰键:它们不改变键的含义,照常处理。

use crate::ffi;

/// 带这些修饰键的按下事件交还应用。
const BLOCKING_MODIFIERS: u32 = ffi::IBUS_SHIFT_MASK
    | ffi::IBUS_CONTROL_MASK
    | ffi::IBUS_MOD1_MASK
    | ffi::IBUS_SUPER_MASK
    | ffi::IBUS_HYPER_MASK
    | ffi::IBUS_META_MASK;

/// 这一次按下是否交给拼音控制器。`false` 时键交还应用(包括所有抬起事件)。
pub fn is_pinyin_key_press(state: u32) -> bool {
    state & ffi::IBUS_RELEASE_MASK == 0 && state & BLOCKING_MODIFIERS == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_presses_go_to_pinyin() {
        assert!(is_pinyin_key_press(0));
    }

    #[test]
    fn caps_lock_and_num_lock_do_not_block() {
        assert!(is_pinyin_key_press(ffi::IBUS_LOCK_MASK));
        assert!(is_pinyin_key_press(1 << 4), "NumLock (Mod2)");
    }

    #[test]
    fn releases_are_never_pinyin_keys() {
        assert!(!is_pinyin_key_press(ffi::IBUS_RELEASE_MASK));
        assert!(!is_pinyin_key_press(ffi::IBUS_RELEASE_MASK | ffi::IBUS_LOCK_MASK));
    }

    #[test]
    fn chords_and_shifted_keys_are_handed_back() {
        for modifier in [
            ffi::IBUS_SHIFT_MASK,
            ffi::IBUS_CONTROL_MASK,
            ffi::IBUS_MOD1_MASK,
            ffi::IBUS_SUPER_MASK,
            ffi::IBUS_HYPER_MASK,
            ffi::IBUS_META_MASK,
        ] {
            assert!(!is_pinyin_key_press(modifier), "modifier bit {modifier:#x} must block");
        }
    }
}
