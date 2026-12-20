//! The desktop's file dialogs and the start at sign-in, with rf-win's names. The dialog is the desktop portal's, the same one other
//! programs show; the app hands its call in ([`set_picker`]), as for "Open with". The start at sign-in is a file in the user's
//! `autostart` folder, which every desktop reads (the Desktop Application Autostart specification).

use std::io::{Error, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::sta::HWND;

pub enum Pick<'a> {
    /// Open an existing file; filters are (label, pattern) pairs like ("Ayar dosyası", "*.toml").
    File { filters: &'a [(&'a str, &'a str)] },
    /// Choose a folder.
    Folder,
    /// Save as `default_name`.
    Save { filters: &'a [(&'a str, &'a str)], default_name: &'a str },
}

/// Shows a dialog and waits for the choice: the title, whether a folder is wanted, the name to save as, the filters with their
/// patterns. `None` when it was cancelled (`gpui_linux::file_chooser::pick`).
pub type Picker = fn(&str, bool, Option<&str>, &[(String, Vec<String>)]) -> anyhow::Result<Option<PathBuf>>;

static PICKER: OnceLock<Picker> = OnceLock::new();

/// Hands in the desktop's dialog (once; a second call is ignored).
pub fn set_picker(pick: Picker) {
    let _ = PICKER.set(pick);
}

/// Shows the dialog; `None` when cancelled, or when the desktop has none. Waits for the choice: not on the interface's thread. The
/// shell thread's other jobs go on meanwhile.
pub fn pick(_owner: HWND, title: &str, kind: Pick<'_>) -> Option<PathBuf> {
    let Some(picker) = PICKER.get() else {
        log::warn!("file dialog: no desktop to ask");
        return None;
    };
    let (folder, save_as, filters) = match kind {
        Pick::File { filters } => (false, None, filters),
        Pick::Folder => (true, None, &[][..]),
        Pick::Save { filters, default_name } => (false, Some(default_name), filters),
    };
    let filters = filters_here(filters);
    crate::sta::aside(|| picker(title, folder, save_as, &filters)).unwrap_or_else(|e| {
        log::warn!("file dialog: {e:#}");
        None
    })
}

/// What a program is called on Windows. Programs have no extension here, so a filter of these would hide every one.
const PROGRAMS: [&str; 6] = ["*.exe", "*.dll", "*.cmd", "*.bat", "*.com", "*.lnk"];

/// Windows' filters for the portal: the patterns one by one and in either case, as Windows matches them. A filter for programs only
/// falls away; with none left every file is shown.
fn filters_here(filters: &[(&str, &str)]) -> Vec<(String, Vec<String>)> {
    let globs = |patterns: &str| -> Vec<String> {
        let of_files = |p: &&str| !p.is_empty() && !PROGRAMS.iter().any(|x| x.eq_ignore_ascii_case(p));
        patterns.split(';').map(str::trim).filter(of_files).map(|p| if p == "*.*" { "*".into() } else { in_either_case(p) }).collect()
    };
    filters.iter().map(|(label, patterns)| (label.to_string(), globs(patterns))).filter(|(_, g)| !g.is_empty()).collect()
}

/// `*.png` → `*.[pP][nN][gG]`: the portal's patterns tell the cases apart, and have no other way to say it.
fn in_either_case(pattern: &str) -> String {
    let mut out = String::new();
    for c in pattern.chars() {
        if c.is_ascii_alphabetic() {
            out.extend(['[', c.to_ascii_lowercase(), c.to_ascii_uppercase(), ']']);
        } else {
            out.push(c);
        }
    }
    out
}

/// The app's own entry.
const OWN: &str = "rusty-explorer";

/// Whether the app starts when the user signs in.
pub fn starts_with_windows() -> bool {
    starts_with_windows_as(OWN)
}

/// [`starts_with_windows`] for another program of the bundle.
pub fn starts_with_windows_as(name: &str) -> bool {
    autostart().is_some_and(|dir| is_on(&dir, name))
}

/// The app's own entry starts it with `--background`, as on Windows: no window at sign-in, and the first one opens at once.
pub fn set_start_with_windows(exe: &Path, on: bool) -> std::io::Result<()> {
    set_start_with_windows_as(OWN, exe, &["--background"], on)
}

/// Writes or removes the entry `name`, which starts `exe` with `args`.
pub fn set_start_with_windows_as(name: &str, exe: &Path, args: &[&str], on: bool) -> std::io::Result<()> {
    let dir = autostart().ok_or_else(|| Error::new(ErrorKind::NotFound, "the user has no configuration folder"))?;
    set(&dir, name, exe, args, on)
}

fn autostart() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("autostart"))
}

/// The most of an entry that is read: ours is a few lines, another program may have put anything there.
const MAX_ENTRY: u64 = 64 << 10;

fn is_on(dir: &Path, name: &str) -> bool {
    let path = dir.join(format!("{name}.desktop"));
    // (a pipe under that name would be waited for)
    if !path.is_file() {
        return false;
    }
    let mut text = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(MAX_ENTRY).read_to_end(&mut text)).is_ok() && starts(&String::from_utf8_lossy(&text))
}

/// Whether the desktop starts this entry. Its own settings turn one off by a line in it and leave the file there.
fn starts(entry: &str) -> bool {
    let mut lines = entry.lines().map(str::trim).skip_while(|l| *l != "[Desktop Entry]");
    if lines.next().is_none() {
        return false;
    }
    let mut exec = false;
    for (key, value) in lines.take_while(|l| !l.starts_with('[')).filter_map(|l| l.split_once('=')) {
        match (key.trim_end(), value.trim_start()) {
            ("Hidden", "true") | ("X-GNOME-Autostart-enabled", "false") => return false,
            ("Exec", v) => exec = !v.is_empty(),
            _ => {}
        }
    }
    exec
}

fn set(dir: &Path, name: &str, exe: &Path, args: &[&str], on: bool) -> std::io::Result<()> {
    let path = dir.join(format!("{name}.desktop"));
    if !on {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let text = entry(name, exe, args)?;
    std::fs::create_dir_all(dir)?;
    // (whole or not at all: a half-written entry would start nothing, and the switch would say on. The desktop reads only `.desktop`)
    let part = dir.join(format!(".{name}.{}.part", std::process::id()));
    let written = std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

fn entry(name: &str, exe: &Path, args: &[&str]) -> std::io::Result<String> {
    let bad = || Error::new(ErrorKind::InvalidInput, format!("a desktop entry cannot name {}", exe.display()));
    let exe = exe.to_str().filter(|p| p.starts_with('/') && !p.contains(char::is_control)).ok_or_else(bad)?;
    let exec: Vec<String> = std::iter::once(exe).chain(args.iter().copied()).map(quoted).collect();
    let shown = if name == OWN { "Rusty Explorer" } else { name };
    Ok(format!("[Desktop Entry]\nType=Application\nName={shown}\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n", exec.join(" ")))
}

/// One argument of an `Exec` line. A desktop undoes three things there, one after the other: the file's own backslashes, the quotes,
/// and the `%` codes.
fn quoted(arg: &str) -> String {
    let mut out = String::from('"');
    for c in arg.chars() {
        match c {
            '\\' => out.push_str(r"\\\\"),
            '"' | '`' | '$' => out.extend(['\\', '\\', c]),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_filters_become_the_portals() {
        let got = filters_here(&[("Pictures", "*.png; *.JPG;"), ("All", "*.*")]);
        assert_eq!(got[0], ("Pictures".to_string(), vec!["*.[pP][nN][gG]".to_string(), "*.[jJ][pP][gG]".to_string()]));
        assert_eq!(got[1].1, ["*"]);
        assert_eq!(filters_here(&[("Icon files", "*.ico;*.exe;*.dll")])[0].1, ["*.[iI][cC][oO]"]);
        assert!(filters_here(&[("Programs", "*.exe;*.cmd;*.bat"), ("None", ";")]).is_empty(), "every file is shown");
    }

    #[test]
    fn the_start_at_sign_in_is_written_read_and_removed() {
        let home = std::env::temp_dir().join(format!("rf-autostart-{}", std::process::id()));
        let dir = home.join("autostart");
        let exe = Path::new("/opt/rusty explorer/rusty-explorer");
        assert!(!is_on(&dir, OWN));
        set(&dir, OWN, exe, &[], false).expect("nothing to remove is no error");
        set(&dir, OWN, exe, &["--background"], true).unwrap();
        assert!(is_on(&dir, OWN) && !is_on(&dir, "DirectLook"));
        let text = std::fs::read_to_string(dir.join("rusty-explorer.desktop")).unwrap();
        assert!(text.contains("\nExec=\"/opt/rusty explorer/rusty-explorer\" \"--background\"\n"), "{text}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left beside it");
        set(&dir, OWN, exe, &[], false).unwrap();
        assert!(!is_on(&dir, OWN));
        std::fs::create_dir(dir.join("rusty-explorer.desktop")).unwrap();
        assert!(!is_on(&dir, OWN), "a folder of that name");
        assert!(set(&dir, OWN, exe, &[], true).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left beside it");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn an_entry_the_desktop_turned_off_or_broke_is_off() {
        let ours = entry(OWN, Path::new("/a"), &[]).unwrap();
        assert!(starts(&ours));
        assert!(starts("# made by hand\r\n[Desktop Entry]\r\nExec = /a\r\n[Other]\r\nHidden=true\r\n"));
        assert!(!starts(&format!("{ours}Hidden=true\n")));
        assert!(!starts(&ours.replace("enabled=true", "enabled=false")));
        for broken in ["", "Exec=/a", "[Desktop Entry]", "[Desktop Entry]\nExec=\n", "[Desktop Entry]\n[X]\nExec=/a", "\u{fffd}=\u{0}"] {
            assert!(!starts(broken), "{broken:?}");
        }
    }

    #[test]
    fn a_path_is_quoted_and_one_that_cannot_be_is_refused() {
        assert_eq!(quoted(r#"/a b/$x"`50%\"#), r#""/a b/\\$x\\"\\`50%%\\\\""#);
        for bad in ["/a\nHidden=true", "relative", ""] {
            assert!(entry(OWN, Path::new(bad), &[]).is_err(), "{bad:?}");
        }
        use std::os::unix::ffi::OsStrExt;
        assert!(entry(OWN, Path::new(std::ffi::OsStr::from_bytes(b"/\xff")), &[]).is_err());
    }
}
