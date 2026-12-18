//! Which keys go to the pinyin controller. For the meaning of the IBus `state` bits, see `ibustypes.h`.
//!
//! The rules match the core's convention: key releases and keys with Ctrl, Alt, Super, Hyper, Meta or Shift go back to the application.
//! CapsLock (`IBUS_LOCK_MASK`) and NumLock (`IBUS_MOD2_MASK`) do not count as modifiers: they do not change what a key means, so they are handled as usual.

use crate::ffi;

/// Press events with these modifiers go back to the application.
const BLOCKING_MODIFIERS: u32 = ffi::IBUS_SHIFT_MASK
    | ffi::IBUS_CONTROL_MASK
    | ffi::IBUS_MOD1_MASK
    | ffi::IBUS_SUPER_MASK
    | ffi::IBUS_HYPER_MASK
    | ffi::IBUS_META_MASK;

/// Whether this press goes to the pinyin controller. When `false`, the key goes back to the application (including all release events).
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
