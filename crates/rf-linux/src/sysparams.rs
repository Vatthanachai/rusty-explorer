//! rf-win's `sysparams`: Windows' system parameters the interface follows, as Linux answers them. They are the desktop's own
//! settings there, not read yet, so each has Windows' default.

/// Windows' "Animation effects": on, as on Windows when it cannot be read.
pub fn client_area_animation() -> bool {
    true
}

/// Windows' "move the pointer to the default button": off, as on Windows unless the user turned it on.
pub fn snap_to_default_button() -> bool {
    false
}

/// Never asked for, as [`snap_to_default_button`] is off; a Wayland program may not move the pointer anyway.
pub fn put_pointer_in(_hwnd: isize, _x: i32, _y: i32) -> bool {
    false
}
