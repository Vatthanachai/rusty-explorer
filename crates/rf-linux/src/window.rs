//! What rf-win does to windows by their handle. A Wayland window has no handle that other code could use, and the compositor alone
//! places, stacks and decorates windows; rf-app's handle is 0 on Linux. So nothing is moved or restyled here, and what is asked is
//! answered "not known", in the way that leaves rf-app at its ordinary behaviour. Only the names rf-app asks for are here, as in
//! rf-win's `window`.

fn unsupported() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Unsupported, "Linux does not let a program do this to a window")
}

pub fn set_topmost(_hwnd: isize, _on: bool) -> std::io::Result<()> {
    Err(unsupported())
}

pub fn is_topmost(_hwnd: isize) -> bool {
    false
}

/// Whether one of our windows has the keyboard. Not known here, and "yes": rf-app stops looking for new drives while it is behind
/// other programs, which must not become "for ever".
pub fn app_in_front() -> bool {
    true
}

pub fn rect(_hwnd: isize) -> Option<([i32; 4], bool)> {
    None
}

pub fn rect_of(_hwnd: isize) -> Option<[i32; 4]> {
    None
}

pub fn place(_hwnd: isize, _r: [i32; 4]) {}

pub fn place_quietly(_hwnd: isize, _r: [i32; 4]) {}

pub fn root_window_at(_own: isize, _x: i32, _y: i32) -> Option<(isize, (i32, i32))> {
    None
}

pub fn is_minimized(_hwnd: isize) -> bool {
    false
}

pub fn maximize(_hwnd: isize) {}

pub fn set_min_size(_hwnd: isize, _size: Option<(u16, u16)>) {}

pub fn set_app_id(_id: &str) {}

pub fn set_rounded_no_border(_hwnd: isize) {}

pub fn set_border_color(_hwnd: isize, _colorref: u32) {}

pub fn set_dark_mode(_hwnd: isize, _dark: bool) {}

pub fn set_cloaked(_hwnd: isize, _cloaked: bool) {}

pub fn set_system_corners(_hwnd: isize) {}

pub fn set_small_corners(_hwnd: isize) {}

pub fn set_round_corners(_hwnd: isize) {}

pub fn set_owner(_hwnd: isize, _owner: isize) {}

pub fn raise_above_owner(_hwnd: isize) {}

pub fn owner_chain_topmost(_hwnd: isize) -> bool {
    false
}

pub fn enable(_hwnd: isize) {}

pub fn hand_foreground(_owner: isize) -> (isize, bool) {
    (0, false)
}

pub fn bring_to_front(_hwnd: isize) {}

pub fn bring_to_front_quietly(_hwnd: isize) {}

pub fn is_foreground(_hwnd: isize) -> bool {
    false
}

pub fn screen_color(_hwnd: isize, _x: i32, _y0: i32, _y1: i32) -> Option<[u8; 3]> {
    None
}

pub fn describe(_hwnd: isize) -> String {
    String::new()
}

pub fn owner_of(_hwnd: isize) -> isize {
    0
}

pub fn is_above(_a: isize, _b: isize) -> Option<bool> {
    None
}

pub fn exists(_hwnd: isize) -> bool {
    false
}

pub fn foreground() -> isize {
    0
}

pub fn set_click_through(_hwnd: isize) {}
