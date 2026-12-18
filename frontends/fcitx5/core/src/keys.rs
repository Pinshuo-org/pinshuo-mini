//! Which keys go to the pinyin controller. The modifier bits match fcitx5's `KeyState` and the header's description.
//!
//! The rules match the IBus frontend: key releases and keys with Shift, Ctrl, Alt, Super, Hyper or Meta go back to the application.
//! Only the raw modifier state (`rawKey().states()`) carries Shift: `key()` strips Shift from letter keys when it normalizes.
//! CapsLock and NumLock do not count as modifiers: they do not change what a key means, so they are handled as usual.

pub const MOD_SHIFT: u32 = 1 << 0;
pub const MOD_CAPS_LOCK: u32 = 1 << 1;
pub const MOD_CTRL: u32 = 1 << 2;
pub const MOD_ALT: u32 = 1 << 3;
pub const MOD_NUM_LOCK: u32 = 1 << 4;
pub const MOD_HYPER: u32 = 1 << 5;
pub const MOD_SUPER: u32 = 1 << 6;
/// GTK's virtual Super and Hyper (`KeyState::Super2`, `Hyper2`) and `KeyState::Meta`.
/// The values are in fcitx-utils/keysym.h; the shell checks them with static_assert.
pub const MOD_SUPER2: u32 = 1 << 26;
pub const MOD_HYPER2: u32 = 1 << 27;
pub const MOD_META: u32 = 1 << 28;

/// Press events with these modifiers go back to the application.
const BLOCKING_MODIFIERS: u32 =
    MOD_SHIFT | MOD_CTRL | MOD_ALT | MOD_HYPER | MOD_SUPER | MOD_SUPER2 | MOD_HYPER2 | MOD_META;

/// This key event goes back to the application and is not given to the pinyin controller.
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
