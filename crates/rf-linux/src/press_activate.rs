//! rf-win's `press_activate`: on Windows a press on a file leaves the window behind other programs until it is not a drag (issue
//! 169). Under Wayland the compositor alone decides when a window comes forward, so there is nothing to hold back here.

pub fn install(_hwnd: isize) {}

pub fn press_on_item() {}
