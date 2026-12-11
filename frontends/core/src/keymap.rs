//! 键符号到 Windows 虚拟键码的映射。对应完整版的 `pinyin.rs` 里的 `map_key_sym`。
//!
//! 输入是 X11 keysym(fcitx5 的 `FcitxKey_*` 和 IBus 的 `IBUS_KEY_*` 与它同值;Windows TSF 的适配层自己把虚拟键换成 keysym 或直接用)。
//! 输出是 `client.proto` 的 `KeyEvent.virtual_key` 约定的虚拟键码。返回 0 表示没有对应的虚拟键:该键不发给 Gateway,交还应用。
//!
//! 适配层负责过滤抬起事件和带 Ctrl、Alt、Super 或 Shift 的键(字母加 Shift 也交还应用),这里不看修饰键。

// Windows 虚拟键码。
pub const VK_BACKSPACE: u32 = 0x08;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_SPACE: u32 = 0x20;
pub const VK_PAGE_UP: u32 = 0x21;
pub const VK_PAGE_DOWN: u32 = 0x22;
pub const VK_END: u32 = 0x23;
pub const VK_HOME: u32 = 0x24;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_INSERT: u32 = 0x2D;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_NUMPAD0: u32 = 0x60;

// X11 keysym(与 fcitx5 和 IBus 同值)。
const KEY_BACKSPACE: u32 = 0xff08;
const KEY_TAB: u32 = 0xff09;
const KEY_RETURN: u32 = 0xff0d;
const KEY_ESCAPE: u32 = 0xff1b;
const KEY_HOME: u32 = 0xff50;
const KEY_LEFT: u32 = 0xff51;
const KEY_UP: u32 = 0xff52;
const KEY_RIGHT: u32 = 0xff53;
const KEY_DOWN: u32 = 0xff54;
const KEY_PAGE_UP: u32 = 0xff55;
const KEY_PAGE_DOWN: u32 = 0xff56;
const KEY_END: u32 = 0xff57;
const KEY_INSERT: u32 = 0xff63;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_KP_0: u32 = 0xffb0;
const KEY_KP_9: u32 = 0xffb9;
const KEY_DELETE: u32 = 0xffff;

/// 选词数字键 1 到 9:对应页内下标 0 到 8(`PinyinSelectRequest.index_in_page`)。
const FIRST_SELECT_VK: u32 = b'1' as u32;
const LAST_SELECT_VK: u32 = b'9' as u32;

/// 是不是字母键(虚拟键 A 到 Z)。字母在没有组合时开始组合。
pub fn is_letter(virtual_key: u32) -> bool {
    (b'A' as u32..=b'Z' as u32).contains(&virtual_key)
}

/// 数字键 1 到 9 的页内下标(0 到 8)。其他键返回 `None`。数字 0 不是选词键,交给 Gateway。
pub fn select_row_of(virtual_key: u32) -> Option<u32> {
    (FIRST_SELECT_VK..=LAST_SELECT_VK)
        .contains(&virtual_key)
        .then(|| virtual_key - FIRST_SELECT_VK)
}

/// keysym → 虚拟键码。见模块注释。
pub fn map_key_sym(sym: u32) -> u32 {
    match sym {
        0x61..=0x7a => sym - 0x61 + 0x41, // 小写字母:虚拟键是大写字母
        0x41..=0x5a => sym,
        0x30..=0x39 => sym, // 主键盘数字
        KEY_KP_0..=KEY_KP_9 => VK_NUMPAD0 + (sym - KEY_KP_0),
        0x20 => VK_SPACE,
        KEY_BACKSPACE => VK_BACKSPACE,
        KEY_TAB => VK_TAB,
        KEY_RETURN | KEY_KP_ENTER => VK_RETURN,
        KEY_ESCAPE => VK_ESCAPE,
        KEY_PAGE_UP => VK_PAGE_UP,
        KEY_PAGE_DOWN => VK_PAGE_DOWN,
        KEY_END => VK_END,
        KEY_HOME => VK_HOME,
        KEY_LEFT => VK_LEFT,
        KEY_UP => VK_UP,
        KEY_RIGHT => VK_RIGHT,
        KEY_DOWN => VK_DOWN,
        KEY_INSERT => VK_INSERT,
        KEY_DELETE => VK_DELETE,
        // 美式键盘的标点(不带 Shift 的位置),虚拟键是 VK_OEM_*。
        0x3b => 0xBA, // ';'  VK_OEM_1
        0x3d => 0xBB, // '='  VK_OEM_PLUS
        0x2c => 0xBC, // ','  VK_OEM_COMMA
        0x2d => 0xBD, // '-'  VK_OEM_MINUS
        0x2e => 0xBE, // '.'  VK_OEM_PERIOD
        0x2f => 0xBF, // '/'  VK_OEM_2
        0x60 => 0xC0, // '`'  VK_OEM_3
        0x5b => 0xDB, // '['  VK_OEM_4
        0x5c => 0xDC, // '\'  VK_OEM_5
        0x5d => 0xDD, // ']'  VK_OEM_6
        0x27 => 0xDE, // '\'' VK_OEM_7
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_map_to_uppercase_virtual_keys() {
        for (i, lower) in (b'a'..=b'z').enumerate() {
            assert_eq!(map_key_sym(lower as u32), 0x41 + i as u32, "{}", lower as char);
            assert_eq!(map_key_sym((lower - 32) as u32), 0x41 + i as u32, "{}", (lower - 32) as char);
        }
    }

    #[test]
    fn digits_and_the_keypad() {
        for d in b'0'..=b'9' {
            assert_eq!(map_key_sym(d as u32), d as u32);
        }
        for n in 0..=9u32 {
            assert_eq!(map_key_sym(0xffb0 + n), 0x60 + n, "KP_{n}");
        }
        assert_eq!(map_key_sym(0xffaf), 0, "KP_Divide has no virtual key");
        assert_eq!(map_key_sym(0xffba), 0);
    }

    #[test]
    #[rustfmt::skip]
    fn editing_and_navigation_keys() {
        let table = [
            (0x20, 0x20), (0xff08, 0x08), (0xff09, 0x09), (0xff0d, 0x0D), (0xff8d, 0x0D), (0xff1b, 0x1B),
            (0xff55, 0x21), (0xff56, 0x22), (0xff57, 0x23), (0xff50, 0x24), (0xff51, 0x25), (0xff52, 0x26),
            (0xff53, 0x27), (0xff54, 0x28), (0xff63, 0x2D), (0xffff, 0x2E),
        ];
        for (sym, vk) in table {
            assert_eq!(map_key_sym(sym), vk, "keysym {sym:#x}");
        }
    }

    #[test]
    #[rustfmt::skip]
    fn us_layout_punctuation_maps_to_the_oem_keys() {
        let table = [
            (b';', 0xBA), (b'=', 0xBB), (b',', 0xBC), (b'-', 0xBD), (b'.', 0xBE), (b'/', 0xBF),
            (b'`', 0xC0), (b'[', 0xDB), (b'\\', 0xDC), (b']', 0xDD), (b'\'', 0xDE),
        ];
        for (ch, vk) in table {
            assert_eq!(map_key_sym(ch as u32), vk, "{}", ch as char);
        }
    }

    #[test]
    fn keys_without_a_virtual_key_map_to_zero() {
        for sym in [
            0, 0xffbe, // F1
            0xffe5,    // Caps_Lock
            0xffab,    // KP_Add
            0xffe1,    // Shift_L
            0x21,      // !(带 Shift 的符号,交还应用)
            0x7e,      // ~
            0x4e00,    // 汉字
        ] {
            assert_eq!(map_key_sym(sym), 0, "keysym {sym:#x}");
        }
    }

    #[test]
    fn select_digits_are_1_to_9_and_map_to_rows_0_to_8() {
        assert_eq!(select_row_of(b'1' as u32), Some(0));
        assert_eq!(select_row_of(b'5' as u32), Some(4));
        assert_eq!(select_row_of(b'9' as u32), Some(8));
        assert_eq!(select_row_of(b'0' as u32), None, "0 is not a select key");
        assert_eq!(select_row_of(VK_NUMPAD0 + 1), None, "keypad digits are not select keys");
        assert_eq!(select_row_of(VK_SPACE), None);
    }

    #[test]
    fn letters_are_recognised_by_virtual_key() {
        assert!(is_letter(0x41));
        assert!(is_letter(0x5A));
        assert!(!is_letter(0x40));
        assert!(!is_letter(0x5B));
        assert!(!is_letter(b'1' as u32));
    }
}
