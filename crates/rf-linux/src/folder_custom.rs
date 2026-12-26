//! rf-win's `folder_custom`: a folder's own icon, which Windows keeps in its `desktop.ini`. The Linux desktops have two places for it:
//! GNOME's Files remembers it beside the file system ([`crate::gvfs_meta`]), KDE's Dolphin writes a `.directory` file into the folder.
//! Both are read, and an icon set here goes where the desktop of the session looks. A folder on another computer has none: every
//! folder of a list would have to be asked over the network.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::gvfs_meta::Meta;

/// A folder's own icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderIcon {
    /// The picture's file, wherever it was named.
    pub file: String,
    pub index: i32,
    pub localized: bool,
}

/// The file KDE keeps a folder's icon in.
const DIRECTORY: &str = ".directory";
/// It is a few lines; one far bigger is not read.
const MAX_DIRECTORY: u64 = 64 << 10;

/// The icons of one folder's folders, for its list: its real place, which is how GNOME knows it, and what GNOME remembers there.
pub struct Icons(Option<(PathBuf, Meta)>);

impl Icons {
    /// `dir` is the folder that is listed.
    pub fn inside(dir: &Path) -> Icons {
        let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let mounts = crate::mounts::mounts();
        let far = crate::mounts::holding(&mounts, &real).is_some_and(|m| crate::mounts::is_network_fs(&m.fs));
        if far {
            return Icons(None);
        }
        let meta = Meta::of(&real);
        Icons(Some((real, meta)))
    }

    /// The icon `folder`, one in the listed folder, was given: a file that is there.
    pub fn of(&self, folder: &Path) -> Option<PathBuf> {
        let (real, meta) = self.0.as_ref()?;
        let gnome = || meta.icon(&real.join(folder.file_name()?));
        let kde = || directory_icon(&read_directory(folder)?);
        let named = if is_kde() { kde().or_else(gnome) } else { gnome().or_else(kde) }?;
        found(&named, folder)
    }
}

pub(crate) fn is_kde() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|d| d.eq_ignore_ascii_case("KDE")))
}

/// The picture an icon's name stands for: an address, a path (from the folder, too) or an icon of the desktop's theme.
fn found(named: &str, folder: &Path) -> Option<PathBuf> {
    let file = if let Some(p) = named.strip_prefix("file://") {
        PathBuf::from(crate::network::unescape(p))
    } else if named.contains("://") {
        return None;
    } else if named.contains(['/', '.']) && folder.join(named).is_file() {
        folder.join(named)
    } else if named.contains('/') {
        return None;
    } else {
        return theme_icon(named);
    };
    file.is_file().then_some(file)
}

/// An icon of the installed themes by its name (`folder-red`), the biggest there is: the desktop's plain themes first, which is where
/// the names people pick come from. Two layouts are in use: `48x48/places/x.png` and `places/48/x.svg`.
fn theme_icon(name: &str) -> Option<PathBuf> {
    const THEMES: [&str; 6] = ["breeze", "Yaru", "Adwaita", "Papirus", "hicolor", "gnome"];
    let sorted = if is_kde() { THEMES } else { ["Yaru", "Adwaita", "breeze", "Papirus", "hicolor", "gnome"] };
    let roots: Vec<PathBuf> = crate::apps::data_dirs().into_iter().map(|d| d.join("icons")).collect();
    sorted.iter().flat_map(|t| roots.iter().map(move |r| r.join(t))).find_map(|theme| in_theme(&theme, name))
}

fn in_theme(theme: &Path, name: &str) -> Option<PathBuf> {
    let folders = |d: &Path| -> Vec<PathBuf> { std::fs::read_dir(d).map(|r| r.flatten().take(256).map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default() };
    // (`scalable` is drawn at any size, `symbolic` has one colour and no shape of a folder in it)
    let size = |p: &Path| -> u32 {
        let of = |s: &str| if s == "scalable" { 1024 } else { s.split(['x', '@']).next().and_then(|n| n.parse().ok()).unwrap_or(0) };
        p.iter().rev().take(2).filter_map(|s| s.to_str()).map(of).max().unwrap_or(0)
    };
    let all = folders(theme).into_iter().flat_map(|a| folders(&a)).filter(|d| size(d) > 0);
    let files = all.flat_map(|d| ["svg", "png"].map(|ext| (size(&d), d.join(format!("{name}.{ext}"))))).filter(|(_, f)| f.is_file());
    files.max_by_key(|(px, _)| *px).map(|(_, f)| f)
}

fn read_directory(folder: &Path) -> Option<String> {
    let path = folder.join(DIRECTORY);
    // (asked first: a named pipe of that name would never answer)
    std::fs::metadata(&path).ok().filter(|m| m.is_file() && m.len() <= MAX_DIRECTORY)?;
    let mut text = Vec::new();
    std::fs::File::open(&path).ok()?.take(MAX_DIRECTORY).read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// Each line with whether it is the `Icon` of the file's main group. Pure.
fn directory_lines(text: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut main = false;
    text.lines().map(move |l| {
        if l.trim_start().starts_with('[') {
            main = l.trim() == "[Desktop Entry]";
        }
        (l, main && l.split_once('=').is_some_and(|(k, _)| k.trim() == "Icon"))
    })
}

fn directory_icon(text: &str) -> Option<String> {
    let line = directory_lines(text).find(|(_, icon)| *icon)?.0;
    Some(line.split_once('=')?.1.trim().to_string()).filter(|v| !v.is_empty())
}

/// `text` with another icon, or with none; the file's other lines (how Dolphin shows the folder) stay. Empty: nothing is left to keep.
fn with_icon(text: &str, icon: Option<&str>) -> String {
    let mut lines: Vec<&str> = directory_lines(text).filter(|(_, icon)| !icon).map(|(l, _)| l).collect();
    let icon = icon.map(|i| format!("Icon={i}"));
    if let Some(i) = &icon {
        match lines.iter().position(|l| l.trim() == "[Desktop Entry]") {
            Some(at) => lines.insert(at + 1, i),
            None => lines.extend(["[Desktop Entry]", i]),
        }
    }
    if lines.iter().all(|l| l.trim().is_empty() || l.trim() == "[Desktop Entry]") {
        return String::new();
    }
    lines.join("\n") + "\n"
}

fn write_directory(folder: &Path, icon: Option<&str>) -> std::io::Result<()> {
    let path = folder.join(DIRECTORY);
    // (a folder may come from anybody: a link in it would have a file elsewhere written, one of the user's settings say)
    if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err(std::io::Error::other(format!("{DIRECTORY} is no plain file")));
    }
    if icon.is_some_and(|i| i.contains(char::is_control)) {
        return Err(std::io::Error::other("the picture's name cannot be written"));
    }
    let old = read_directory(folder);
    if old.is_none() && path.symlink_metadata().is_ok() {
        return Err(std::io::Error::other(format!("{DIRECTORY} does not read")));
    }
    if old.is_none() && icon.is_none() {
        return Ok(());
    }
    match with_icon(old.as_deref().unwrap_or(""), icon) {
        t if t.is_empty() => std::fs::remove_file(path),
        t => replace(&path, &t),
    }
}

/// `text` as the file at `path`, in one step: the old one stays whole when the disk is full.
fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let beside = path.with_file_name(format!("{DIRECTORY}.rf-{}.tmp", std::process::id()));
    // (`create_new`: a link somebody put there is not written through)
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&beside)?;
    let done = f.write_all(text.as_bytes()).and_then(|()| match std::fs::metadata(path) {
        Ok(m) => f.set_permissions(m.permissions()),
        Err(_) => Ok(()),
    });
    done.and_then(|()| std::fs::rename(&beside, path)).inspect_err(|_| drop(std::fs::remove_file(&beside)))
}

pub fn folder_icon_info(dir: &Path) -> Option<FolderIcon> {
    let file = Icons::inside(dir.parent()?).of(dir)?;
    Some(FolderIcon { file: file.to_string_lossy().into_owned(), index: 0, localized: false })
}

pub fn folder_icon(dir: &Path) -> Option<(String, i32)> {
    folder_icon_info(dir).map(|i| (i.file, i.index))
}

/// Gives the folder the picture `icon` for its icon, or its plain one back.
pub fn set_folder_icon(dir: &Path, icon: Option<(&str, i32)>) -> anyhow::Result<()> {
    let icon = icon.map(|(f, _)| f);
    let mounts = crate::mounts::mounts();
    let real = std::fs::canonicalize(dir)?;
    if crate::mounts::holding(&mounts, &real).is_some_and(|m| crate::mounts::is_network_fs(&m.fs)) {
        anyhow::bail!("a folder on another computer cannot have an icon of its own");
    }
    let key = |name: &str, value: Option<&str>| {
        let kind = if value.is_some() { "string" } else { "unset" };
        let (name, value) = (format!("metadata::{name}"), value.unwrap_or(""));
        crate::fileactions::run("gio", &["set".as_ref(), "-t".as_ref(), kind.as_ref(), dir.as_os_str(), name.as_ref(), value.as_ref()])
    };
    match icon {
        Some(i) if is_kde() => write_directory(dir, Some(i))?,
        Some(i) => key("custom-icon", Some(&crate::fileactions::file_uri(Path::new(i))))?,
        None => {
            // (wherever it was from: both are read)
            if directory_icon(&read_directory(dir).unwrap_or_default()).is_some() {
                write_directory(dir, None)?;
            }
            let meta = Meta::of(real.parent().unwrap_or(&real));
            if meta.icon(&real).is_some() {
                key("custom-icon", None)?;
                key("custom-icon-name", None)?;
            }
        }
    }
    tell(dir);
    Ok(())
}

/// The folder itself was not touched, so the lists that show it heard nothing: given the time it already has, it tells them.
fn tell(dir: &Path) {
    if let Ok(t) = std::fs::metadata(dir).and_then(|m| m.modified()) {
        let _ = std::fs::File::open(dir).and_then(|f| f.set_modified(t));
    }
}

/// `from` was renamed to `to`: a folder's icon goes along where GNOME remembers it by its path (KDE's is inside the folder).
pub(crate) fn moved(from: &Path, to: &Path) {
    if std::fs::symlink_metadata(to).is_ok_and(|m| m.is_dir()) && crate::gvfs_meta::moved(from, to) {
        tell(to);
    }
}

/// Expands `$NAME` and `${NAME}` from the process environment (unknown names stay as written), Linux's way of writing a variable.
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('$') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        let (name, used) = match after.strip_prefix('{') {
            Some(r) => match r.find('}') {
                Some(b) => (&r[..b], b + 2),
                None => ("", 0),
            },
            None => {
                let n = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(after.len());
                (&after[..n], n)
            }
        };
        match std::env::var(name) {
            Ok(v) if !name.is_empty() => {
                out.push_str(&v);
                rest = &after[used..];
            }
            _ => {
                out.push('$');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_expanded_and_the_rest_stays() {
        let home = std::env::var("HOME").unwrap_or_default();
        assert_eq!(expand_env("$HOME/icons/a.png"), format!("{home}/icons/a.png"));
        assert_eq!(expand_env("${HOME}x"), format!("{home}x"));
        assert_eq!(expand_env("$RF_NO_SUCH_VAR/a"), "$RF_NO_SUCH_VAR/a");
        assert_eq!(expand_env("a$"), "a$");
        assert_eq!(expand_env("${unclosed"), "${unclosed");
        assert!(folder_icon(Path::new("/")).is_none());
    }

    #[test]
    fn the_directory_files_other_lines_stay() {
        let text = "[Desktop Entry]\nIcon=folder-red\nName=x\n\n[Dolphin]\nIcon=not this\nViewMode=1\n";
        assert_eq!(directory_icon(text).as_deref(), Some("folder-red"));
        assert_eq!(with_icon(text, Some("/a b.png")), "[Desktop Entry]\nIcon=/a b.png\nName=x\n\n[Dolphin]\nIcon=not this\nViewMode=1\n");
        let without = with_icon(text, None);
        assert_eq!(without, "[Desktop Entry]\nName=x\n\n[Dolphin]\nIcon=not this\nViewMode=1\n");
        assert_eq!(directory_icon(&without), None);
        assert_eq!(with_icon("", Some("/a.png")), "[Desktop Entry]\nIcon=/a.png\n");
        assert_eq!(with_icon("[Dolphin]\nViewMode=1", Some("/a.png")), "[Dolphin]\nViewMode=1\n[Desktop Entry]\nIcon=/a.png\n");
        assert_eq!(with_icon("[Desktop Entry]\nIcon=/a.png\n", None), "");
        for odd in ["Icon=x", "[", "[Desktop Entry]\nIcon", "[Desktop Entry]\nIcon=\n", "\u{fffd}="] {
            assert_eq!(directory_icon(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn an_icon_is_a_file_that_is_there() {
        let d = std::env::temp_dir().join(format!("rf-dir-icon-{}", std::process::id()));
        let sub = d.join("sub");
        std::fs::create_dir_all(d.join("theme/48x48/places")).unwrap();
        std::fs::create_dir_all(d.join("theme/places/64")).unwrap();
        std::fs::create_dir_all(d.join("theme/symbolic/places")).unwrap();
        std::fs::create_dir_all(&sub).unwrap();
        for f in ["sub/a b.png", "theme/48x48/places/x.png", "theme/places/64/x.svg", "theme/symbolic/places/y.svg"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let a = sub.join("a b.png");
        assert_eq!(found(&crate::fileactions::file_uri(&a), &sub), Some(a.clone()));
        assert_eq!(found("./a b.png", &sub), Some(sub.join("./a b.png")));
        assert_eq!(found("a b.png", &sub), Some(a.clone()));
        for gone in ["file:///nowhere/x.png", "/nowhere/x.png", "https://a/b.png", "no-such-icon-here", "file://"] {
            assert_eq!(found(gone, &sub), None, "{gone}");
        }
        assert_eq!(in_theme(&d.join("theme"), "x"), Some(d.join("theme/places/64/x.svg")), "the biggest");
        assert_eq!(in_theme(&d.join("theme"), "y"), None, "one colour only");
        // the folder's own file, written, read and taken away
        write_directory(&sub, a.to_str()).unwrap();
        assert_eq!(Icons::inside(&d).of(&sub), Some(a));
        write_directory(&sub, None).unwrap();
        write_directory(&sub, None).unwrap();
        assert!(!sub.join(DIRECTORY).exists() && Icons::inside(&d).of(&sub).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folders_icon_is_written_into_that_folder_only() {
        let d = std::env::temp_dir().join(format!("rf-dir-link-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let (own, sub) = (d.join("own settings"), d.join("sub"));
        std::fs::write(&own, "a=1\n").unwrap();
        // a folder that came from elsewhere, its `.directory` a link to a file of the user's
        std::os::unix::fs::symlink(&own, sub.join(DIRECTORY)).unwrap();
        assert!(write_directory(&sub, Some("/a.png")).is_err());
        assert_eq!(std::fs::read_to_string(&own).unwrap(), "a=1\n");
        std::fs::remove_file(sub.join(DIRECTORY)).unwrap();
        // a line's end in the picture's name would begin a line of its own
        assert!(write_directory(&sub, Some("/a\nURL=b.png")).is_err());
        assert_eq!(std::fs::read_dir(&sub).unwrap().count(), 0);
        write_directory(&sub, Some("/a.png")).unwrap();
        write_directory(&sub, Some("/b.png")).unwrap();
        assert_eq!(std::fs::read_to_string(sub.join(DIRECTORY)).unwrap(), "[Desktop Entry]\nIcon=/b.png\n");
        assert_eq!(std::fs::read_dir(&sub).unwrap().count(), 1, "no passing file is left");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn fuzz_a_changed_directory_file() {
        let text = "[Desktop Entry]\nIcon=folder-red\nName=a\n\n[Dolphin]\nIcon=x\nViewMode=1\n";
        crate::fuzz::changed_text(&[text, "\u{feff}[Desktop Entry]\r\nIcon = /a b.png\r\n"], 5000, |t| {
            assert_eq!(directory_icon(&with_icon(t, Some("new"))).as_deref(), Some("new"), "the icon given is the icon read");
            assert_eq!(directory_icon(&with_icon(t, None)), None);
        });
    }
}
