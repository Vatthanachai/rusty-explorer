//! rf-win's `sound`: the desktop's own sounds for an event, from its sound theme (freedesktop's sound naming), played by
//! `canberra-gtk-play` when it is installed; nothing otherwise, and nothing is waited for.

use std::process::{Command, Stdio};

fn play(id: &str) {
    if std::env::var_os("RUSTY_EXPLORER_MUTE").is_some() {
        return;
    }
    let Some(exe) = crate::shell::find_program(std::ffi::OsStr::new("canberra-gtk-play")) else { return };
    let mut c = Command::new(exe);
    c.args(["--id", id]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Ok(mut child) = c.spawn() {
        // (waited for elsewhere, so it does not stay behind as a zombie)
        let _ = std::thread::Builder::new().name("rf-sound".into()).stack_size(64 * 1024).spawn(move || child.wait());
    }
}

/// The notification sound ("message-new-instant"), asynchronously.
pub fn notify() {
    play("message-new-instant");
}

/// The error sound ("dialog-error"), asynchronously.
pub fn error() {
    play("dialog-error");
}

/// The theme's bell, the volume slider's preview sound.
pub fn default_beep() {
    play("bell");
}
