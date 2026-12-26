//! rf-win's `desktop`: rustyfiles drawing the Windows desktop itself (its icons on a cover window, the wallpaper, Show desktop).
//! Linux desktops draw their own, and the app does not replace them: only what other parts of the app ask of it is here.

pub mod cover;
pub mod regnotify;
