//! rf-win's `keys`: the keyboard and mouse as they are right now, outside the event that is being handled. Wayland does not let a
//! program ask for that (only the events it is sent say which keys and buttons are down), so these answer "up", "not known" and
//! "no point": Shift-for-more menus and the classic menu are not offered on Linux. The layout
//! is known to GPUI's connection to the display, so the app hands that call in ([`set_shifted`], at its start).

use std::sync::OnceLock;

/// Whether the left mouse button is down right now. Not known on Linux: no.
pub fn left_button_down() -> bool {
    false
}

/// Whether Shift is held right now. Not known on Linux: no.
pub fn shift_down() -> bool {
    false
}

/// Where the pointer is on the screen. Not known on Linux: the origin, which only the native menus used, and those are not here.
pub fn cursor_pos() -> (i32, i32) {
    (0, 0)
}

static SHIFTED: OnceLock<fn(u32) -> Option<String>> = OnceLock::new();

/// Hands in the display's layout (`gpui_linux::shifted_keys::shifted`, by X11's key code; once, a second call is ignored).
pub fn set_shifted(f: fn(u32) -> Option<String>) {
    let _ = SHIFTED.set(f);
}

/// Character the keyboard layout gives `vk` with Shift held. Without a display it is not known, and a binding stays as written.
pub fn shifted_char(vk: u16) -> Option<String> {
    SHIFTED.get()?(keycode(vk)?)
}

/// X11's code of a Windows virtual key, for those the app asks about: the digits and the key left of 1.
fn keycode(vk: u16) -> Option<u32> {
    match vk {
        0x30 => Some(19),
        0x31..=0x39 => Some(u32::from(vk - 0x31) + 10),
        0xC0 => Some(49),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_is_held() {
        assert!(!super::left_button_down());
        assert!(!super::shift_down());
        assert_eq!(super::shifted_char(0x32), None);
    }

    #[test]
    fn the_keys_of_the_number_row_have_their_codes() {
        let codes = [0xC0, 0x31, 0x32, 0x39, 0x30, 0x41].map(super::keycode);
        assert_eq!(codes, [Some(49), Some(10), Some(11), Some(18), Some(19), None]);
    }
}
