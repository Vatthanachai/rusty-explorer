//! Rusty Explorer's addition (see VENDORED.md): what the keys of the number row and the one left of it give with Shift on the
//! keyboard layout in use. A key press arrives as that sign without Shift (Ctrl+Shift+2 as `ctrl-@`), so a shortcut written with the
//! digit has to be bound to it too.

use std::sync::{Mutex, MutexGuard};

use xkbcommon::xkb;

/// X11's codes of the keys: 1 to 9 and 0, and the one left of 1.
const KEYS: [u32; 11] = [10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 49];

static SIGNS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

fn signs() -> MutexGuard<'static, Vec<(u32, String)>> {
    SIGNS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The key a press of `keycode` (X11's code) with Shift arrives as. `None` for a key that is not looked at, and before the display has
/// told its layout.
pub fn shifted(keycode: u32) -> Option<String> {
    signs().iter().find(|(code, _)| *code == keycode).map(|(_, key)| key.clone())
}

/// The layout may have changed: the keys are read again, before the program hears of it.
pub(super) fn update(state: &xkb::State) {
    let layout = state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE);
    *signs() = read(&state.get_keymap(), layout);
}

fn read(keymap: &xkb::Keymap, layout: u32) -> Vec<(u32, String)> {
    // (a state of its own, with Ctrl and Shift held: the presses go through the same function as the real ones)
    let mut held = xkb::State::new(keymap);
    let mask = |name| match keymap.mod_get_index(name) {
        xkb::MOD_INVALID => 0,
        index => 1 << index,
    };
    held.update_mask(mask(xkb::MOD_NAME_SHIFT) | mask(xkb::MOD_NAME_CTRL), 0, 0, 0, 0, layout);
    let modifiers = super::platform::modifiers_from_xkb(&held);
    KEYS.iter()
        .map(|&code| (code, super::platform::keystroke_from_xkb(&held, modifiers, code.into()).key))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keymap(layouts: &str) -> xkb::Keymap {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        xkb::Keymap::new_from_names(&context, "", "", layouts, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .expect("the system has the usual keyboard layouts")
    }

    fn signs(layouts: &str, layout: u32) -> String {
        read(&keymap(layouts), layout).into_iter().map(|(_, key)| key).collect()
    }

    /// The key that `code` arrives as with Ctrl held, or with nothing held.
    fn pressed(layouts: &str, layout: u32, code: u32, ctrl: bool) -> String {
        let keymap = keymap(layouts);
        let mut state = xkb::State::new(&keymap);
        let held = if ctrl { 1 << keymap.mod_get_index(xkb::MOD_NAME_CTRL) } else { 0 };
        state.update_mask(held, 0, 0, 0, 0, layout);
        let modifiers = super::super::platform::modifiers_from_xkb(&state);
        super::super::platform::keystroke_from_xkb(&state, modifiers, code.into()).key
    }

    #[test]
    fn a_layout_without_latin_letters_has_the_us_signs() {
        for (layouts, layout) in [("us", 0), ("us,th", 1), ("th", 0), ("us,ru", 1)] {
            assert_eq!(signs(layouts, layout), "!@#$%^&*()~", "{layouts}");
            assert_eq!(pressed(layouts, layout, 12, true), "3", "{layouts}: Ctrl+3");
            assert_eq!(pressed(layouts, layout, 54, true), "c", "{layouts}: Ctrl+C");
        }
    }

    #[test]
    fn a_latin_layout_keeps_its_own_signs() {
        assert!(signs("us,tr", 1).starts_with("!'^+%&/()="));
        // (AZERTY: the digits are the shifted signs)
        assert!(signs("us,fr", 1).starts_with("1234567890"));
        assert_eq!(pressed("us,fr", 1, 24, true), "a");
    }

    #[test]
    fn typing_keeps_the_sign_of_the_layout() {
        assert_eq!(pressed("us,th", 1, 12, false), "-");
    }
}
