//! rf-win's `look::win`: the preview window's place, on-top state and taskbar button through Win32. Under Wayland a program does not
//! place its windows, keep them on top or know where the pointer is outside an event, so these do nothing; the compositor decides.

/// The work area rf-app sizes a preview to, in logical pixels (x, y, width, height). A program can't ask for its screen here without
/// the toolkit's connection, so this is a size that fits on any screen; the compositor places the window.
const WORK_AREA: [f32; 4] = [0.0, 0.0, 1280.0, 720.0];

pub fn work_area_at_cursor() -> [f32; 4] {
    WORK_AREA
}

pub fn work_area_of(_hwnd: isize) -> [f32; 4] {
    WORK_AREA
}

/// Nothing holds the foreground back on Linux: the desktop's activation token decides.
pub fn allow_any_foreground() {}

pub fn set_topmost(_hwnd: isize, _on: bool) {}

pub fn raise_without_focus(_hwnd: isize) {}

pub fn set_rect(_hwnd: isize, _rect: [f32; 4], _scale: f32) {}

pub fn set_show_in_taskbar(_hwnd: isize, _show: bool) {}

/// Asked for QuickLook.exe, a Windows program: never running here.
pub fn process_running(_exe: &str) -> bool {
    false
}

/// Whether a point of a client area (device px) lies in the area's top `strip` rows. Pure, as in rf-win.
pub fn in_top_strip(p: (i32, i32), width: i32, strip: i32) -> bool {
    p.0 >= 0 && p.0 < width && p.1 >= 0 && p.1 < strip
}

/// The pointer can't be asked outside an event: "not over the strip", so the bar over a picture goes after a moment and the pointer
/// moving into the strip brings it back (on Linux the window gets those movements: the bar is no Win32 caption).
pub fn pointer_in_top_strip(_hwnd: isize, _strip: i32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_area_fits_a_preview() {
        let [_, _, w, h] = work_area_at_cursor();
        assert!(w >= 640.0 && h >= 480.0);
        assert!(in_top_strip((5, 5), 100, 10));
        assert!(!in_top_strip((5, 15), 100, 10));
        assert!(!pointer_in_top_strip(0, 10));
    }
}
