//! rf-win's `keys`: the keyboard and mouse as they are right now, outside the event that is being handled. Wayland does not let a
//! program ask for that (only the events it is sent say which keys and buttons are down), so these answer "up", "not known" and
//! "no point": Shift-for-more menus, the classic menu and binding by the layout's shifted character are not offered on Linux.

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

/// Character the keyboard layout gives `vk` with Shift held. Linux's layouts are not read yet: none, so a binding stays as written.
pub fn shifted_char(_vk: u16) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_is_held() {
        assert!(!super::left_button_down());
        assert!(!super::shift_down());
        assert_eq!(super::shifted_char(0x32), None);
    }
}
