//! Mapping from key symbols to Windows virtual key codes. Corresponds to `map_key_sym` in `pinyin.rs` of the full version.
//!
//! The input is an X11 keysym (fcitx5's `FcitxKey_*` and IBus's `IBUS_KEY_*` have the same values; the Windows TSF adapter converts its virtual keys to keysyms itself or uses them directly).
//! The output is a virtual key code as defined by `KeyEvent.virtual_key` in `client.proto`. Returns 0 when there is no matching virtual key: the key is not sent to the Gateway and is handed back to the application.
//!
//! The adapter filters out key-release events and keys with Ctrl, Alt, Super or Shift (letters with Shift are also handed back to the application); this module does not look at modifiers.

// Windows virtual key codes.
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

// X11 keysyms (same values as fcitx5 and IBus).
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

/// Candidate-selection digit keys 1 to 9: they map to the index on the page, 0 to 8 (`PinyinSelectRequest.index_in_page`).
const FIRST_SELECT_VK: u32 = b'1' as u32;
const LAST_SELECT_VK: u32 = b'9' as u32;

/// Whether it is a letter key (virtual keys A to Z). A letter starts a composition when there is none.
pub fn is_letter(virtual_key: u32) -> bool {
    (b'A' as u32..=b'Z' as u32).contains(&virtual_key)
}

/// Index on the page (0 to 8) for digit keys 1 to 9. Other keys return `None`. The digit 0 is not a selection key; it goes to the Gateway.
pub fn select_row_of(virtual_key: u32) -> Option<u32> {
    (FIRST_SELECT_VK..=LAST_SELECT_VK)
        .contains(&virtual_key)
        .then(|| virtual_key - FIRST_SELECT_VK)
}

/// keysym → virtual key code. See the module comment.
pub fn map_key_sym(sym: u32) -> u32 {
    match sym {
        0x61..=0x7a => sym - 0x61 + 0x41, // lowercase letters: the virtual key is the uppercase letter
        0x41..=0x5a => sym,
        0x30..=0x39 => sym, // digits on the main keyboard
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
        // US keyboard punctuation (unshifted positions); the virtual keys are VK_OEM_*.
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
            0x21,      // ! (shifted symbol, handed back to the application)
            0x7e,      // ~
            0x4e00,    // CJK ideograph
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
