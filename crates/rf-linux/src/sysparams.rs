//! rf-win's `sysparams`: Windows' system parameters the interface follows, as Linux answers them. They are the desktop's own
//! settings there; one the desktop does not have, or was not asked for, has Windows' default.

use std::sync::atomic::{AtomicBool, Ordering};

static ANIMATION: AtomicBool = AtomicBool::new(true);

/// Tells whether the desktop wants things to move.
pub fn set_client_area_animation(on: bool) {
    ANIMATION.store(on, Ordering::Relaxed);
}

/// Windows' "Animation effects": the desktop's animations, on until it says otherwise.
pub fn client_area_animation() -> bool {
    ANIMATION.load(Ordering::Relaxed)
}

/// Windows' "move the pointer to the default button": off, as on Windows unless the user turned it on.
pub fn snap_to_default_button() -> bool {
    false
}

/// Never asked for, as [`snap_to_default_button`] is off; a Wayland program may not move the pointer anyway.
pub fn put_pointer_in(_hwnd: isize, _x: i32, _y: i32) -> bool {
    false
}
