//! 哪些按键交给拼音控制器。修饰键位与 fcitx5 的 `KeyState`、头文件的说明一致。
//!
//! 规则与 IBus 前端一致:抬起事件、带 Shift、Ctrl、Alt、Super、Hyper 或 Meta 的键交还应用。
//! 原始修饰键(`rawKey().states()`)才有 Shift:`key()` 归一化时会去掉字母键上的 Shift。
//! CapsLock 和 NumLock 不算修饰键:它们不改变键的含义,照常处理。

pub const MOD_SHIFT: u32 = 1 << 0;
pub const MOD_CAPS_LOCK: u32 = 1 << 1;
pub const MOD_CTRL: u32 = 1 << 2;
pub const MOD_ALT: u32 = 1 << 3;
pub const MOD_NUM_LOCK: u32 = 1 << 4;
pub const MOD_HYPER: u32 = 1 << 5;
pub const MOD_SUPER: u32 = 1 << 6;
/// Gtk 的虚拟 Super 和 Hyper(`KeyState::Super2`、`Hyper2`)和 `KeyState::Meta`。
/// 数值见 fcitx-utils/keysym.h;壳里有 static_assert 核对它们。
pub const MOD_SUPER2: u32 = 1 << 26;
pub const MOD_HYPER2: u32 = 1 << 27;
pub const MOD_META: u32 = 1 << 28;

/// 带这些修饰键的按下事件交还应用。
const BLOCKING_MODIFIERS: u32 =
    MOD_SHIFT | MOD_CTRL | MOD_ALT | MOD_HYPER | MOD_SUPER | MOD_SUPER2 | MOD_HYPER2 | MOD_META;

/// 这个键事件交还应用,不交给拼音控制器。
pub fn blocks_pinyin(raw_states: u32, is_release: bool) -> bool {
    is_release || raw_states & BLOCKING_MODIFIERS != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_presses_go_to_pinyin() {
        assert!(!blocks_pinyin(0, false));
    }

    #[test]
    fn caps_lock_and_num_lock_do_not_block() {
        assert!(!blocks_pinyin(MOD_CAPS_LOCK, false));
        assert!(!blocks_pinyin(MOD_NUM_LOCK, false));
        assert!(!blocks_pinyin(MOD_CAPS_LOCK | MOD_NUM_LOCK, false));
    }

    #[test]
    fn releases_are_never_pinyin_keys() {
        assert!(blocks_pinyin(0, true));
        assert!(blocks_pinyin(MOD_CAPS_LOCK, true));
    }

    #[test]
    fn chords_and_shifted_keys_are_handed_back() {
        for modifier in [MOD_SHIFT, MOD_CTRL, MOD_ALT, MOD_HYPER, MOD_SUPER, MOD_SUPER2, MOD_HYPER2, MOD_META] {
            assert!(blocks_pinyin(modifier, false), "modifier bit {modifier:#x} must block");
            assert!(blocks_pinyin(modifier | MOD_CAPS_LOCK, false), "{modifier:#x} with CapsLock");
        }
    }
}
