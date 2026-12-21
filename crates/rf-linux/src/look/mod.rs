//! Quick Look's platform parts. The picture decoder and the key gate are rf-win's own files. The key hook for the whole desktop and
//! the other programs' windows it reads (`hook`, `target`) are not on Linux: under Wayland a program sees neither other programs'
//! keys nor their windows, so DirectLook (Space on a file in another file manager) is not offered. `win` keeps the preview window
//! that rf-app opens itself working without the Win32 calls; `pdf` has no engine yet (docs/linux-plan.th.md).

#[path = "../../../rf-win/src/look/decode.rs"]
pub mod decode;
pub mod hook;
#[path = "../../../rf-win/src/look/keys.rs"]
pub mod keys;
pub mod pdf;
pub mod target;
pub mod win;
