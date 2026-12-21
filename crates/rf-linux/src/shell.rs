//! Opening files, addresses and terminals through the desktop, with rf-win's names. There is no one shell to ask here: a file goes to
//! `xdg-open`, which knows every desktop's own way; "Open with" is the desktop portal's chooser, whose call the app hands in
//! ([`set_open_with`]), as for the clipboard and drags.
//!
//! A file is only ever given to the program that opens its type: a program or a script that is double clicked is not run.

use std::cell::Cell;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// COM's, on Windows. Nothing to prepare here.
pub fn ensure_com() {}

/// Windows' own "insert a disk" boxes. Linux has none.
pub fn suppress_critical_error_dialogs() {}

/// Tells Windows' other programs that a folder changed. Here they watch the folders themselves.
pub fn notify_updated(_dir: &Path) {}

/// Windows' recent items. The programs that open a file write the desktop's list (`recently-used.xbel`) themselves; what the app's own
/// viewer opened is not added to it yet.
pub fn note_recent(_path: &Path) {}

thread_local! {
    static UI_THREAD: Cell<bool> = const { Cell::new(false) };
}

/// Marks the calling thread as the interface's: [`open`] does not wait for an answer there.
pub fn mark_ui_thread() {
    UI_THREAD.with(|c| c.set(true));
}

/// Shows the desktop's chooser for a file and waits until it is closed; cancelling is no error (`gpui_linux::open_with::ask`).
pub type OpenWith = fn(&Path) -> anyhow::Result<()>;

static OPEN_WITH: OnceLock<OpenWith> = OnceLock::new();

/// Hands in the desktop's chooser (once; a second call is ignored).
pub fn set_open_with(ask: OpenWith) {
    let _ = OPEN_WITH.set(ask);
}

/// How long [`open`] waits to hear that nothing could be opened. On a desktop it has no helper for, `xdg-open` runs the program itself
/// and stays until that is closed: one that is still there after this has opened the file.
const OPEN_ANSWER: Duration = Duration::from_secs(5);
/// The same for a terminal, whose client says at once when it cannot start.
const TERMINAL_ANSWER: Duration = Duration::from_millis(600);

/// Opens a file, a folder or an address with the program the desktop has for it. A file no program opens gets the chooser, as on
/// Windows. On the interface's thread the work goes to another one, and a failure is only logged.
pub fn open(path: &Path) -> anyhow::Result<()> {
    if UI_THREAD.with(|c| c.get()) {
        let path = path.to_path_buf();
        std::thread::Builder::new().name("rf-open".into()).spawn(move || {
            if let Err(e) = open_here(&path) {
                log::warn!("open: {e:#}");
            }
        })?;
        return Ok(());
    }
    open_here(path)
}

fn open_here(path: &Path) -> anyhow::Result<()> {
    let what = as_argument(path);
    let mut last = None;
    for (program, first) in [("xdg-open", None), ("gio", Some("open"))] {
        let Some(program) = find_program(OsStr::new(program)) else { continue };
        let mut c = Command::new(program);
        c.args(first).arg(&what);
        match start(c, OPEN_ANSWER) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
    }
    let e = last.unwrap_or_else(|| anyhow::anyhow!("neither xdg-open nor gio is installed"));
    if path.is_file() {
        log::info!("no program opened the file ({e:#}); showing Open with");
        return open_with(path);
    }
    Err(e)
}

/// A path as a program's argument: never one that reads as an option. (An address stays as it is.)
fn as_argument(path: &Path) -> OsString {
    if path.as_os_str().as_encoded_bytes().starts_with(b"-") { Path::new(".").join(path).into() } else { path.into() }
}

/// Shows the desktop's "Open with" chooser for `path`; the file opens with the program picked. Waits for the choice: not on the
/// interface's thread.
pub fn open_with(path: &Path) -> anyhow::Result<()> {
    let Some(ask) = OPEN_WITH.get() else { anyhow::bail!("no desktop to ask") };
    crate::sta::aside(|| ask(path))
}

/// Starts a program that lives on without us, and listens `answer` long for a failure. Its own process group: a Ctrl+C in the terminal
/// the app was started from does not reach it.
pub(crate) fn start(mut c: Command, answer: Duration) -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    let name = c.get_program().to_string_lossy().into_owned();
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
    let until = Instant::now() + answer;
    loop {
        match child.try_wait()? {
            Some(s) if s.success() => return Ok(()),
            Some(s) => anyhow::bail!("{name}: {s}"),
            None if Instant::now() >= until => break,
            None => std::thread::sleep(Duration::from_millis(15)),
        }
    }
    reap(child);
    Ok(())
}

/// Waits for a child that is still running, so that it does not stay behind as a zombie for as long as the app runs.
fn reap(mut child: Child) {
    let _ = std::thread::Builder::new().name("rf-reap".into()).stack_size(64 * 1024).spawn(move || child.wait());
}

/// A program by its path, or by its name in `PATH` (only its absolute folders: never one in the folder the app was started in).
pub(crate) fn find_program(name: &OsStr) -> Option<PathBuf> {
    find_in(name, &std::env::var_os("PATH").unwrap_or_default())
}

fn find_in(name: &OsStr, path: &OsStr) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let runs = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if name.is_empty() {
        return None;
    }
    if name.as_encoded_bytes().contains(&b'/') {
        let p = PathBuf::from(name);
        return (p.is_absolute() && runs(&p)).then_some(p);
    }
    std::env::split_paths(path).filter(|d| d.is_absolute()).map(|d| d.join(name)).find(|p| runs(p))
}

/// How a terminal is told the folder to start in. Every one is started in that folder too; the ones that hand the request to a process
/// already running need to be told.
#[derive(Clone, Copy)]
enum Dir {
    Started,
    Joined(&'static str),
    After(&'static [&'static str]),
}

/// How a terminal is told a command to run.
#[derive(Clone, Copy)]
enum Run {
    /// The command's words after this option (empty: after nothing).
    Words(&'static str),
    /// One text after this option.
    Text(&'static str),
}

const WORKING: Dir = Dir::Joined("--working-directory=");

/// The terminals known by name, the desktops' own ones first.
const TERMINALS: &[(&str, Dir, Run)] = &[
    ("ptyxis", Dir::After(&["--new-window", "-d"]), Run::Words("--")),
    ("kgx", WORKING, Run::Words("--")),
    ("gnome-terminal", WORKING, Run::Words("--")),
    ("konsole", Dir::After(&["--workdir"]), Run::Words("-e")),
    ("xfce4-terminal", WORKING, Run::Words("-x")),
    ("mate-terminal", WORKING, Run::Words("-x")),
    ("qterminal", Dir::After(&["--workdir"]), Run::Text("-e")),
    ("lxterminal", WORKING, Run::Text("-e")),
    ("tilix", WORKING, Run::Text("-e")),
    ("terminator", WORKING, Run::Words("-x")),
    ("ghostty", WORKING, Run::Words("-e")),
    ("kitty", Dir::After(&["--directory"]), Run::Words("")),
    ("alacritty", Dir::After(&["--working-directory"]), Run::Words("-e")),
    ("wezterm", Dir::After(&["start", "--cwd"]), Run::Words("--")),
    ("foot", WORKING, Run::Words("")),
    ("xterm", Dir::Started, Run::Words("-e")),
];

/// The arguments that open the terminal `program` in `dir`, running `command` when there is one. A terminal not in the list is started
/// in the folder, and given a command the way xterm takes it, which most others copied.
fn terminal_args(program: &OsStr, dir: &Path, command: &[&str]) -> Vec<OsString> {
    let name = Path::new(program).file_name().unwrap_or_default();
    let (told, run) = match TERMINALS.iter().find(|t| name == t.0) {
        Some(t) => (t.1, t.2),
        None if name == "xdg-terminal-exec" => (Dir::Started, Run::Words("")),
        None => (Dir::Started, Run::Words("-e")),
    };
    let mut args: Vec<OsString> = match told {
        Dir::Started => Vec::new(),
        Dir::Joined(option) => {
            let mut a = OsString::from(option);
            a.push(dir);
            vec![a]
        }
        Dir::After(options) => options.iter().map(OsString::from).chain([dir.into()]).collect(),
    };
    if !command.is_empty() {
        match run {
            Run::Words(option) => args.extend([option].iter().filter(|o| !o.is_empty()).chain(command).map(OsString::from)),
            Run::Text(option) => args.extend([option.into(), command.join(" ").into()]),
        }
    }
    args
}

/// The terminals to try, in order: the user's own choice (`TERMINAL`, the desktops' common `xdg-terminal-exec`), the desktop's own,
/// Debian's choice, then any that is known.
fn automatic(desktop: &str, own: Option<OsString>) -> Vec<OsString> {
    let of_desktop: &[&str] = match desktop.split(':').map(str::to_ascii_lowercase).find_map(|d| match d.as_str() {
        "gnome" | "unity" => Some(&["ptyxis", "kgx", "gnome-terminal"][..]),
        "kde" => Some(&["konsole"][..]),
        "xfce" => Some(&["xfce4-terminal"][..]),
        "mate" => Some(&["mate-terminal"][..]),
        "x-cinnamon" | "cinnamon" => Some(&["gnome-terminal"][..]),
        "lxqt" => Some(&["qterminal"][..]),
        "lxde" => Some(&["lxterminal"][..]),
        "cosmic" => Some(&["cosmic-term"][..]),
        _ => None,
    }) {
        Some(t) => t,
        None => &[],
    };
    let mut all: Vec<OsString> = Vec::new();
    let names = ["xdg-terminal-exec"].into_iter().chain(of_desktop.iter().copied()).chain(["x-terminal-emulator"]).chain(TERMINALS.iter().map(|t| t.0));
    for t in own.into_iter().filter(|t| !t.is_empty()).chain(names.map(OsString::from)) {
        if !all.contains(&t) {
            all.push(t);
        }
    }
    all
}

/// The terminal chosen in Settings, empty for the automatic one.
static TERMINAL: Mutex<String> = Mutex::new(String::new());

/// Sets the terminal [`open_terminal`] starts: a program's path or name, or empty for the automatic one. Profiles are Windows
/// Terminal's.
pub fn set_terminal(program: &str, _profile: &str) {
    *TERMINAL.lock().unwrap_or_else(|e| e.into_inner()) = program.trim().to_string();
}

/// Windows Terminal is not on Linux.
pub fn is_windows_terminal(_program: &str) -> bool {
    false
}

/// The terminals installed here, by name: what Settings offers.
pub fn terminals() -> Vec<&'static str> {
    TERMINALS.iter().map(|t| t.0).filter(|t| find_program(OsStr::new(t)).is_some()).collect()
}

/// Opens a terminal in `dir`: the one chosen in Settings, else the automatic one.
pub fn open_terminal(dir: &Path) -> anyhow::Result<()> {
    terminal(dir, &[])
}

/// Opens a terminal in `dir` with a root shell: `sudo` asks for the password there, and saying no leaves nothing behind.
pub fn open_terminal_admin(dir: &Path) -> anyhow::Result<()> {
    terminal(dir, &["sudo", "-s"])
}

fn terminal(dir: &Path, command: &[&str]) -> anyhow::Result<()> {
    // (a folder that is gone would be told as "the terminal is not there")
    anyhow::ensure!(dir.is_dir(), "{} is not a folder", dir.display());
    let chosen = TERMINAL.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mut last = None;
    for t in Some(OsString::from(chosen)).into_iter().chain(automatic(&desktop, std::env::var_os("TERMINAL"))) {
        let Some(program) = find_program(&t) else { continue };
        let mut c = Command::new(&program);
        c.args(terminal_args(&t, dir, command)).current_dir(dir).env("PWD", dir);
        match start(c, TERMINAL_ANSWER) {
            Ok(()) => return Ok(()),
            Err(e) => {
                log::warn!("terminal: {e:#}");
                last = Some(e);
            }
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("no terminal was found")))
}

/// The folder behind a `shell:` name typed in the address bar, for the names that mean something here; `None` for the others.
pub fn resolve_shell_path(s: &str) -> Option<PathBuf> {
    let name = s.trim();
    let name = name.get(..6).filter(|p| p.eq_ignore_ascii_case("shell:")).map(|_| name[6..].trim().to_lowercase())?;
    match name.as_str() {
        "desktop" => dirs::desktop_dir(),
        "downloads" => dirs::download_dir(),
        "personal" | "documents" => dirs::document_dir(),
        "my pictures" | "pictures" => dirs::picture_dir(),
        "my music" | "music" => dirs::audio_dir(),
        "my video" | "videos" => dirs::video_dir(),
        "profile" | "home" => dirs::home_dir(),
        "public" => dirs::public_dir(),
        "templates" => dirs::template_dir(),
        "fonts" => dirs::font_dir(),
        "appdata" => dirs::config_dir(),
        "local appdata" => dirs::data_local_dir(),
        "startup" => dirs::config_dir().map(|d| d.join("autostart")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(program: &str, command: &[&str]) -> Vec<String> {
        terminal_args(OsStr::new(program), Path::new("/a b"), command).into_iter().map(|a| a.into_string().unwrap()).collect()
    }

    #[test]
    fn each_terminal_is_told_the_folder_and_the_command_in_its_own_way() {
        assert_eq!(args("gnome-terminal", &[]), ["--working-directory=/a b"]);
        assert_eq!(args("/usr/bin/konsole", &["sudo", "-s"]), ["--workdir", "/a b", "-e", "sudo", "-s"]);
        assert_eq!(args("tilix", &["sudo", "-s"]), ["--working-directory=/a b", "-e", "sudo -s"]);
        assert_eq!(args("kitty", &["sudo", "-s"]), ["--directory", "/a b", "sudo", "-s"]);
        assert_eq!(args("xdg-terminal-exec", &["sudo", "-s"]), ["sudo", "-s"]);
        assert_eq!(args("some-other", &["sudo", "-s"]), ["-e", "sudo", "-s"]);
        assert!(args("some-other", &[]).is_empty());
    }

    #[test]
    fn the_users_terminal_comes_first_then_the_desktops() {
        let a = automatic("ubuntu:GNOME", Some("foot".into()));
        assert_eq!(a[..3], ["foot", "xdg-terminal-exec", "ptyxis"].map(OsString::from));
        assert_eq!(a.iter().filter(|t| *t == "foot").count(), 1);
        assert_eq!(automatic("KDE", None)[1], "konsole");
        assert_eq!(automatic("", Some("".into()))[1], "x-terminal-emulator");
    }

    #[test]
    fn programs_are_found_only_in_absolute_folders_and_only_if_they_run() {
        let sh = OsStr::new("sh");
        assert_eq!(find_in(sh, OsStr::new("/nowhere:/bin")), Some("/bin/sh".into()));
        assert_eq!(find_in(sh, OsStr::new("bin:.:")), None);
        assert_eq!(find_in(OsStr::new("/bin/sh"), OsStr::new("")), Some("/bin/sh".into()));
        assert_eq!(find_in(OsStr::new("./sh"), OsStr::new("/bin")), None);
        assert_eq!(find_in(OsStr::new("passwd"), OsStr::new("/etc")), None, "a file that does not run");
        assert_eq!(find_in(OsStr::new(""), OsStr::new("/bin")), None);
    }

    #[test]
    fn a_program_that_fails_is_told_and_one_that_stays_is_not_waited_for() {
        let sh = |s: &str| {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", s]);
            c
        };
        assert!(start(sh("exit 3"), Duration::from_secs(20)).is_err());
        assert!(start(sh("exit 0"), Duration::from_secs(20)).is_ok());
        let t = Instant::now();
        assert!(start(sh("sleep 20"), Duration::from_millis(50)).is_ok());
        assert!(t.elapsed() < Duration::from_secs(10));
        assert!(start(Command::new("/nowhere/x"), Duration::ZERO).is_err());
    }

    #[test]
    fn shell_names_and_what_is_not_one() {
        assert_eq!(resolve_shell_path(" Shell:Profile "), dirs::home_dir());
        for s in ["", "shell:", "shell:RecycleBinFolder", "ไทย", "shel"] {
            assert_eq!(resolve_shell_path(s), None, "{s}");
        }
        assert_eq!(as_argument(Path::new("-x")), "./-x");
        assert_eq!(as_argument(Path::new("https://a/b?c")), "https://a/b?c");
    }
}
