//! rf-win's desktop cover window (the icons drawn on the desktop). There is none on Linux.

/// Whether `hwnd` is one of the cover windows: never on Linux.
pub fn is_cover(_hwnd: isize) -> bool {
    false
}
