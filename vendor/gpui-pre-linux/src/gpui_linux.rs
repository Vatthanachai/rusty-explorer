#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

#[cfg(any(feature = "wayland", feature = "x11"))]
pub use linux::{dnd_hint, raw_clipboard, raw_drag};
pub use linux::{current_platform, linux_platform};
