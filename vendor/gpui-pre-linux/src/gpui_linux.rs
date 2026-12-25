#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

#[cfg(any(feature = "wayland", feature = "x11"))]
pub use linux::{activation, desktop_settings, dnd_hint, file_chooser, kde_shortcut, open_with, raw_clipboard, raw_drag, shifted_keys};
pub use linux::{current_platform, linux_platform};
