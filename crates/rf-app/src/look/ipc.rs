//! The messages between rustyfiles and DirectLook (over the single-instance pipe, one message per line).

use std::path::PathBuf;

use super::ShowOpts;

/// DirectLook's single-instance name (the pipe and the lock).
pub const APP: &str = "directlook";

/// The single-instance name. `RUSTY_EXPLORER_LOOK_INSTANCE=<x>` gives a test copy its own
/// ("directlook-<x>"), so it never talks to the user's running DirectLook.
pub fn app_name() -> String {
    match std::env::var("RUSTY_EXPLORER_LOOK_INSTANCE") {
        Ok(x) if !x.is_empty() => format!("{APP}-{x}"),
        _ => APP.to_string(),
    }
}
const PREFIX: &str = "\u{1}dl:";
const TO_APP_PREFIX: &str = "\u{1}directlook:";
/// Between the two paths of [`Msg::Compare`].
const PAIR: char = '\u{1F}';

/// DirectLook'a giden ileti.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// Show (the command line's `--look`).
    Show(PathBuf, ShowOpts),
    /// Close if open, else show (Space in rustyfiles).
    Toggle(PathBuf),
    /// The selection changed: if open, go to this file, else do nothing.
    Follow(PathBuf),
    /// Two files side by side (Space on two selected files): left, right.
    Compare(PathBuf, PathBuf),
    Close,
    /// The settings file changed.
    Reload,
    Quit,
    /// Only run (a start in the background).
    Wake,
    /// The icon in the notification area is to be looked at again (rustyfiles' own came or went; see `app::sync_tray`).
    TrayAgain,
}

impl Msg {
    pub fn encode(&self) -> String {
        let opts = |o: &ShowOpts| [(o.topmost, "top"), (o.pin, "pin")].iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect::<Vec<_>>().join(",");
        match self {
            Msg::Show(p, o) => format!("{PREFIX}show|{}|{}", opts(o), p.display()),
            Msg::Toggle(p) => format!("{PREFIX}toggle|{}", p.display()),
            Msg::Follow(p) => format!("{PREFIX}follow|{}", p.display()),
            // (U+001F, which no Windows path holds, parts the two)
            Msg::Compare(a, b) => format!("{PREFIX}compare|{}{PAIR}{}", a.display(), b.display()),
            Msg::Close => format!("{PREFIX}close"),
            Msg::Reload => format!("{PREFIX}reload"),
            Msg::Quit => format!("{PREFIX}quit"),
            Msg::Wake => String::new(),
            Msg::TrayAgain => format!("{PREFIX}tray"),
        }
    }

    pub fn decode(s: &str) -> Option<Msg> {
        if s.trim().is_empty() {
            return Some(Msg::Wake);
        }
        let rest = s.strip_prefix(PREFIX)?;
        let (verb, arg) = rest.split_once('|').unwrap_or((rest, ""));
        Some(match verb {
            "show" => {
                let (opts, path) = arg.split_once('|')?;
                let mut o = ShowOpts::default();
                for w in opts.split(',') {
                    match w {
                        "top" => o.topmost = true,
                        "pin" => o.pin = true,
                        _ => {}
                    }
                }
                Msg::Show(PathBuf::from(path), o)
            }
            "toggle" => Msg::Toggle(PathBuf::from(arg)),
            "follow" => Msg::Follow(PathBuf::from(arg)),
            "compare" => {
                let (a, b) = arg.split_once(PAIR)?;
                Msg::Compare(PathBuf::from(a), PathBuf::from(b))
            }
            "close" => Msg::Close,
            "reload" => Msg::Reload,
            "quit" => Msg::Quit,
            "tray" => Msg::TrayAgain,
            _ => return None,
        })
    }
}

/// DirectLook'tan rustyfiles'a giden ileti.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToApp {
    /// The preview window closed (rustyfiles drops its "open" state).
    LookClosed,
    /// Open the Settings → DirectLook page.
    OpenSettings,
    /// An arrow key in DirectLook: the list's selection moves to the next (true) or the previous item, and DirectLook shows that.
    Step(bool),
}

impl ToApp {
    pub fn encode(&self) -> String {
        match self {
            ToApp::LookClosed => format!("{TO_APP_PREFIX}closed"),
            ToApp::OpenSettings => format!("{TO_APP_PREFIX}settings"),
            ToApp::Step(true) => format!("{TO_APP_PREFIX}next"),
            ToApp::Step(false) => format!("{TO_APP_PREFIX}prev"),
        }
    }

    pub fn decode(s: &str) -> Option<ToApp> {
        match s.strip_prefix(TO_APP_PREFIX)? {
            "closed" => Some(ToApp::LookClosed),
            "settings" => Some(ToApp::OpenSettings),
            "next" => Some(ToApp::Step(true)),
            "prev" => Some(ToApp::Step(false)),
            _ => None,
        }
    }
}

/// directlook.exe: beside this program.
pub fn exe() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let p = me.with_file_name("directlook.exe");
    p.exists().then_some(p)
}

/// The first argument that makes `rusty-explorer` DirectLook, where it is no program of its own.
#[cfg(not(windows))]
pub const ARG: &str = "--directlook";

#[cfg(windows)]
fn command() -> Option<std::process::Command> {
    exe().map(std::process::Command::new)
}

/// WHY one program on Linux: an AppImage starts one program, and a second one with the same code would double every download. It is a
/// process of its own all the same.
#[cfg(not(windows))]
fn command() -> Option<std::process::Command> {
    let mut cmd = std::process::Command::new(std::env::current_exe().ok()?);
    cmd.arg(ARG);
    Some(cmd)
}

/// Sends the message to DirectLook; if it is not running (and `start` is set), starts it with this message.
/// Never waits: it is done in the background.
pub fn send(msg: Msg, start: bool) {
    std::thread::spawn(move || {
        let text = msg.encode();
        if rf_win::single_instance::send_to(&app_name(), &text) {
            return;
        }
        if !start {
            return;
        }
        let Some(mut cmd) = command() else {
            log::warn!("directlook.exe not found");
            return;
        };
        if text.is_empty() {
            cmd.arg("--background");
        } else {
            cmd.args(["--msg", &text]);
        }
        match cmd.spawn() {
            // (an ended process stays in Linux's list until its parent has asked for its end: this thread waits for it)
            #[cfg(not(windows))]
            Ok(mut child) => drop(child.wait()),
            #[cfg(windows)]
            Ok(_) => {}
            Err(e) => log::warn!("directlook could not be started: {e}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Msg, ToApp};
    use crate::look::ShowOpts;

    #[test]
    fn messages_round_trip() {
        let p = PathBuf::from(r"C:\a b\ş|x.mp4");
        for m in [
            Msg::Show(p.clone(), ShowOpts { topmost: true, pin: false }),
            Msg::Toggle(p.clone()),
            Msg::Follow(p.clone()),
            Msg::Compare(p.clone(), PathBuf::from(r"D:\yedek\ş|x.mp4")),
            Msg::Close,
            Msg::Reload,
            Msg::Quit,
            Msg::Wake,
            Msg::TrayAgain,
        ] {
            assert_eq!(Msg::decode(&m.encode()), Some(m.clone()), "{m:?}");
        }
        assert_eq!(Msg::decode(r"C:\klasör"), None);
        // a pair without its second path is no message
        assert_eq!(Msg::decode("\u{1}dl:compare|C:\\a.txt"), None);
        assert_eq!(Msg::decode(""), Some(Msg::Wake));
    }

    #[test]
    fn messages_to_rustyfiles() {
        for m in [ToApp::LookClosed, ToApp::OpenSettings, ToApp::Step(true), ToApp::Step(false)] {
            assert_eq!(ToApp::decode(&m.encode()), Some(m));
        }
        assert_eq!(ToApp::decode(r"C:\Windows"), None);
    }
}
