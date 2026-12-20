//! What a drop will do and what decided it, from the platform's layer of GPUI: our fork on Windows, our vendored copy on Linux.

#[cfg(windows)]
pub(crate) use gpui_windows::dnd_hint::*;
#[cfg(target_os = "linux")]
pub(crate) use gpui_linux::dnd_hint::*;

/// Whether Ctrl, Shift and Alt are held, read while a drop is handled.
#[cfg(windows)]
pub(crate) fn keys() -> (bool, bool, bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    let held = |vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) < 0 };
    (held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU))
}
