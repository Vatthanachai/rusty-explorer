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
