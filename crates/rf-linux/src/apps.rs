//! rf-win's `apps`: the installed apps, for the quick search and Start. A Linux desktop lists the `.desktop` files of the
//! `applications` folders under the user's and the system's data folders (freedesktop's Desktop Entry and Base Directory
//! specifications): the user's own folder first, so an entry there hides the system's of the same id. An app is started by the
//! desktop's own launcher for such a file (`gio launch`, else `gtk-launch`), which knows its command line, its folder and its
//! terminal.
//!
//! Blocks (a walk over a few hundred small files): call from a worker thread.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub name: String,
    /// The entry's desktop file id (`org.gnome.Calculator.desktop`; a file in a subfolder joins it with `-`).
    pub id: String,
}

impl App {
    /// What names the app to the icon reader and to the launcher: its id.
    pub fn parsing(&self) -> String {
        self.id.clone()
    }
}

/// A `.desktop` file is a few kilobytes; one far bigger is not read.
const MAX_FILE: u64 = 256 * 1024;
/// How deep and how many: an `applications` folder is flat or one level deep, and holds hundreds.
const MAX_DEPTH: usize = 4;
const MAX_FILES: usize = 20_000;

/// The data folders, the user's first (`$XDG_DATA_HOME`, then `$XDG_DATA_DIRS` or its default).
pub(crate) fn data_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    match std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
        Some(p) => out.push(p),
        None => out.extend(dirs::home_dir().map(|h| h.join(".local/share"))),
    }
    let system = std::env::var_os("XDG_DATA_DIRS").filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    out.extend(std::env::split_paths(&system).filter(|p| p.is_absolute()));
    out
}

/// The desktops the session says it is (`XDG_CURRENT_DESKTOP`, `GNOME:Unity`), for `OnlyShowIn` and `NotShowIn`.
fn current_desktops() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').filter(|s| !s.is_empty()).map(str::to_string).collect()
}

/// The language the names are wanted in, as `Name[..]` keys spell it: `th_TH` and `th` for `th_TH.UTF-8`.
fn locale_keys() -> Vec<String> {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|s| !s.is_empty()).unwrap_or_default();
    let base = lang.split(['.', '@']).next().unwrap_or("").to_string();
    let mut out = Vec::new();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return out;
    }
    out.push(base.clone());
    if let Some((l, _)) = base.split_once('_') {
        out.push(l.to_string());
    }
    out
}

/// What a `.desktop` file's main group says, as far as the app list needs it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub name: String,
    pub exec: String,
    pub try_exec: String,
    pub is_app: bool,
    pub hidden: bool,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
}

/// Reads the `[Desktop Entry]` group of a desktop file's text; `Name` in the first of `locales` it has.
pub(crate) fn parse(text: &str, locales: &[String]) -> Entry {
    let mut e = Entry::default();
    let mut in_main = false;
    let mut best = usize::MAX;
    let list = |v: &str| v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "Type" => e.is_app = v == "Application",
            "Exec" => e.exec = v.to_string(),
            "TryExec" => e.try_exec = v.to_string(),
            "NoDisplay" | "Hidden" if v == "true" => e.hidden = true,
            "OnlyShowIn" => e.only_show_in = list(v),
            "NotShowIn" => e.not_show_in = list(v),
            "Name" if best == usize::MAX && e.name.is_empty() => e.name = v.to_string(),
            _ => {
                if let Some(loc) = k.strip_prefix("Name[").and_then(|r| r.strip_suffix(']'))
                    && let Some(rank) = locales.iter().position(|l| l == loc)
                    && rank < best
                {
                    best = rank;
                    e.name = v.to_string();
                }
            }
        }
    }
    e
}

impl Entry {
    /// Whether the app list shows it on this desktop.
    pub(crate) fn shown(&self, desktops: &[String]) -> bool {
        let on = |list: &[String]| desktops.iter().any(|d| list.iter().any(|x| x.eq_ignore_ascii_case(d)));
        self.is_app
            && !self.hidden
            && !self.name.trim().is_empty()
            && (self.only_show_in.is_empty() || on(&self.only_show_in))
            && !on(&self.not_show_in)
            && (self.try_exec.is_empty() || crate::shell::find_program(std::ffi::OsStr::new(&self.try_exec)).is_some())
    }
}

/// Every `.desktop` file under each folder's `applications`, with its desktop file id; a folder earlier in `dirs` wins an id.
pub(crate) fn desktop_files(dirs: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for d in dirs {
        let root = d.join("applications");
        let mut stack = vec![(root.clone(), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                if out.len() >= MAX_FILES {
                    return out;
                }
                let p = e.path();
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() {
                    if depth + 1 < MAX_DEPTH {
                        stack.push((p, depth + 1));
                    }
                    continue;
                }
                if p.extension().is_none_or(|x| x != "desktop") {
                    continue;
                }
                let Ok(rel) = p.strip_prefix(&root) else { continue };
                let id = rel.to_string_lossy().replace('/', "-");
                // (the first folder's entry stands, even one that hides the app)
                if seen.insert(id.clone()) {
                    out.push((id, p));
                }
            }
        }
    }
    out
}

fn read_entry(path: &Path, locales: &[String]) -> Option<Entry> {
    if std::fs::metadata(path).ok()?.len() > MAX_FILE {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(parse(&String::from_utf8_lossy(&bytes), locales))
}

/// The apps of these data folders, sorted by name, one row per name.
pub(crate) fn list_in(dirs: &[PathBuf], desktops: &[String], locales: &[String]) -> Vec<App> {
    let mut apps: Vec<App> = desktop_files(dirs)
        .into_iter()
        .filter_map(|(id, p)| read_entry(&p, locales).filter(|e| e.shown(desktops)).map(|e| App { name: e.name, id }))
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name.to_lowercase() == b.name.to_lowercase());
    apps
}

/// Everything the desktop's app list shows, sorted by name.
pub fn list() -> anyhow::Result<Vec<App>> {
    Ok(list_in(&data_dirs(), &current_desktops(), &locale_keys()))
}

/// The file of a desktop file id, where the desktop finds it.
pub(crate) fn find(id: &str) -> Option<PathBuf> {
    desktop_files(&data_dirs()).into_iter().find(|(i, _)| i == id).map(|(_, p)| p)
}

/// How long a launcher is listened to for a failure (one still running after this has started the app).
const ANSWER: Duration = Duration::from_secs(5);

/// Starts `app` through the desktop's launcher.
pub fn launch(app: &App) -> anyhow::Result<()> {
    let file = find(&app.id).ok_or_else(|| anyhow::anyhow!("{}: not installed", app.id))?;
    let mut last = None;
    if let Some(gio) = crate::shell::find_program(std::ffi::OsStr::new("gio")) {
        let mut c = Command::new(gio);
        c.arg("launch").arg(&file);
        match crate::shell::start(c, ANSWER) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
    }
    if let Some(gtk) = crate::shell::find_program(std::ffi::OsStr::new("gtk-launch")) {
        let mut c = Command::new(gtk);
        c.arg(app.id.trim_end_matches(".desktop"));
        match crate::shell::start(c, ANSWER) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("neither gio nor gtk-launch is installed")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_file_says_its_name_in_the_users_language() {
        let text = "[Desktop Entry]\nType=Application\nName=Calculator\nName[th]=เครื่องคิดเลข\nName[de]=Rechner\nExec=calc %U\n\n[Desktop Action new]\nName=New window\nExec=calc --new\n";
        let e = parse(text, &["th_TH".into(), "th".into()]);
        assert_eq!(e.name, "เครื่องคิดเลข");
        assert_eq!(e.exec, "calc %U", "the action's Exec is not the app's");
        assert_eq!(parse(text, &[]).name, "Calculator");
        assert_eq!(parse(text, &["fr".into()]).name, "Calculator");
    }

    #[test]
    fn what_the_desktop_hides_is_not_listed() {
        let shown = |t: &str, d: &[&str]| parse(t, &[]).shown(&d.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(shown("[Desktop Entry]\nType=Application\nName=A\n", &["GNOME"]));
        assert!(!shown("[Desktop Entry]\nType=Link\nName=A\n", &[]));
        assert!(!shown("[Desktop Entry]\nType=Application\nName=A\nNoDisplay=true\n", &[]));
        assert!(!shown("[Desktop Entry]\nType=Application\nName=A\nOnlyShowIn=KDE;\n", &["GNOME"]));
        assert!(shown("[Desktop Entry]\nType=Application\nName=A\nOnlyShowIn=KDE;GNOME;\n", &["ubuntu", "GNOME"]));
        assert!(!shown("[Desktop Entry]\nType=Application\nName=A\nNotShowIn=GNOME;\n", &["GNOME"]));
        assert!(!shown("[Desktop Entry]\nType=Application\nName=A\nTryExec=/nonexistent/rf-no-such\n", &[]));
        assert!(!shown("[Desktop Entry]\nType=Application\nName=\n", &[]));
        assert!(!shown("garbage\0\u{1}=\n[", &[]));
    }

    #[test]
    fn the_users_folder_wins_an_id_and_a_subfolder_joins_it() {
        let root = std::env::temp_dir().join(format!("rf-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (user, system) = (root.join("user"), root.join("system"));
        std::fs::create_dir_all(user.join("applications")).unwrap();
        std::fs::create_dir_all(system.join("applications/kde")).unwrap();
        let app = |name: &str| format!("[Desktop Entry]\nType=Application\nName={name}\nExec=x\n");
        std::fs::write(system.join("applications/editor.desktop"), app("Editor")).unwrap();
        std::fs::write(system.join("applications/kde/dolphin.desktop"), app("Dolphin")).unwrap();
        std::fs::write(system.join("applications/gone.desktop"), app("Gone")).unwrap();
        std::fs::write(system.join("applications/readme.txt"), "x").unwrap();
        // the user's own copy renames one and hides another
        std::fs::write(user.join("applications/editor.desktop"), app("My Editor")).unwrap();
        std::fs::write(user.join("applications/gone.desktop"), "[Desktop Entry]\nType=Application\nName=Gone\nHidden=true\n").unwrap();
        let apps = list_in(&[user, system], &[], &[]);
        let ids: Vec<(&str, &str)> = apps.iter().map(|a| (a.name.as_str(), a.id.as_str())).collect();
        assert_eq!(ids, [("Dolphin", "kde-dolphin.desktop"), ("My Editor", "editor.desktop")]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_app_that_is_not_installed_is_not_started() {
        assert!(launch(&App { name: "x".into(), id: "rf-no-such-app-here.desktop".into() }).is_err());
    }

    #[test]
    fn fuzz_a_changed_desktop_file() {
        let text = "[Desktop Entry]\nType=Application\nName=Files\nName[th]=ไฟล์\nExec=nautilus --new-window %U\nTryExec=sh\nOnlyShowIn=GNOME;Unity;\n[Desktop Action a]\nName=x\n";
        let (locales, desktops) = (["th_TH".to_string(), "th".to_string()], ["GNOME".to_string()]);
        crate::fuzz::changed_text(&[text], 2000, |t| {
            let mut e = parse(t, &locales);
            // (which would be looked for in every folder of PATH)
            e.try_exec.clear();
            e.shown(&desktops);
        });
    }
}
