//! Listing a folder, with the answers of rf-win's `listing`.

use std::fs::{FileType, Metadata};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::folder_custom::Icons;
use rf_core::{Entry, EntryKind, attrs};

#[derive(Debug, thiserror::Error)]
pub enum ListError {
    #[error("{}", crate::tr::tr("Folder not found"))]
    NotFound,
    #[error("{}", crate::tr::tr("Access denied"))]
    AccessDenied,
    #[error("{}", crate::tr::tr("Invalid folder name"))]
    InvalidName,
    #[error("{}", crate::tr::tr("The drive is not ready"))]
    NotReady,
    #[error("{}", crate::tr::tr("Network path not found"))]
    NetworkPath,
    #[error("{}", crate::tr::tr("The server does not answer"))]
    ServerSilent,
    #[error("{} ({} {})", crate::tr::tr("Listing error"), crate::tr::tr("code"), .0)]
    Os(u32),
    #[error("{}", crate::tr::tr("Cancelled"))]
    Cancelled,
}

impl From<std::io::Error> for ListError {
    fn from(e: std::io::Error) -> ListError {
        // (errno, the same numbers on x86-64 and ARM64)
        match e.raw_os_error().unwrap_or(0) {
            2 => ListError::NotFound,                           // ENOENT
            1 | 13 => ListError::AccessDenied,                  // EPERM, EACCES
            20 | 22 | 36 | 40 => ListError::InvalidName,        // ENOTDIR, EINVAL, ENAMETOOLONG, ELOOP
            6 | 19 | 123 => ListError::NotReady,                // ENXIO, ENODEV, ENOMEDIUM
            101 | 107 | 113 | 116 => ListError::NetworkPath,    // ENETUNREACH, ENOTCONN, EHOSTUNREACH, ESTALE
            110 | 112 => ListError::ServerSilent,               // ETIMEDOUT, EHOSTDOWN
            n => ListError::Os(n as u32),
        }
    }
}

/// Lists `dir` and streams the entries to `on_batch` in chunks, so the UI can show the first ones at once. `cancelled` is polled
/// between batches.
pub fn list_dir(dir: &Path, batch_size: usize, cancelled: &dyn Fn() -> bool, on_batch: &mut dyn FnMut(Vec<Entry>)) -> Result<usize, ListError> {
    let mut total = 0usize;
    let mut batch = Vec::with_capacity(batch_size.min(4096));
    let mut failed = None;
    // (asked for at the first folder)
    let mut icons = None;
    for e in std::fs::read_dir(dir)? {
        let e = match e {
            Ok(e) => e,
            Err(e) => {
                failed = Some(e.into());
                break;
            }
        };
        let Ok(kind) = e.file_type() else { continue };
        // (an entry that went away between its name and this question is not listed)
        let meta = match e.metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            m => m.ok(),
        };
        let mut entry = to_entry(&e.file_name().to_string_lossy(), &e.path(), kind, meta);
        mark_icon(&mut entry, &e.path(), &mut icons, dir);
        batch.push(entry);
        if batch.len() >= batch_size {
            total += batch.len();
            on_batch(std::mem::replace(&mut batch, Vec::with_capacity(batch_size.min(4096))));
            if cancelled() {
                return Err(ListError::Cancelled);
            }
        }
    }
    // (what came before an error is shown, as on Windows)
    if !batch.is_empty() {
        total += batch.len();
        on_batch(batch);
    }
    failed.map_or(Ok(total), Err)
}

/// Whether `dir` holds at least one folder; `None` when it can't be told. Stops at the first one.
pub fn has_subfolder(dir: &Path) -> Option<bool> {
    let is_dir = |e: std::fs::DirEntry| match e.file_type() {
        Ok(t) if t.is_symlink() => e.path().is_dir(),
        t => t.is_ok_and(|t| t.is_dir()),
    };
    Some(std::fs::read_dir(dir).ok()?.flatten().any(is_dir))
}

/// The entry `name` in `dir` as [`list_dir`] would list it: `Ok(None)` when there is no such entry, `Err` when it can't be told (no
/// access, the folder itself gone).
pub fn stat_entry(dir: &Path, name: &str) -> Result<Option<Entry>, ListError> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return Err(ListError::InvalidName);
    }
    let path = dir.join(name);
    match std::fs::symlink_metadata(&path) {
        Ok(m) => {
            let mut entry = to_entry(name, &path, m.file_type(), Some(m));
            mark_icon(&mut entry, &path, &mut None, dir);
            Ok(Some(entry))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::symlink_metadata(dir)?;
            Ok(None)
        }
        Err(e) => Err(e.into()),
    }
}

/// A folder with an icon of its own is marked, as Windows marks one: the views ask for a picture only then.
fn mark_icon(e: &mut Entry, path: &Path, icons: &mut Option<Icons>, dir: &Path) {
    if e.is_dir() && icons.get_or_insert_with(|| Icons::inside(dir)).of(path).is_some() {
        e.attrs |= crate::thumbs::OWN_ICON;
    }
}

/// `kind` and `meta` are the entry's own (a link's, not its target's); `meta` is missing when the folder lets its names be read but
/// not its files.
fn to_entry(name: &str, path: &Path, kind: FileType, meta: Option<Metadata>) -> Entry {
    let link = kind.is_symlink();
    // a link shows as what it stands for (a broken one as a file)
    let target = if link { std::fs::metadata(path).ok().or(meta) } else { meta };
    let is_dir = if link { target.as_ref().is_some_and(|m| m.is_dir()) } else { kind.is_dir() };
    let mut a = if is_dir { attrs::DIRECTORY } else { 0 };
    if name.starts_with('.') {
        a |= attrs::HIDDEN;
    }
    if link {
        a |= attrs::REPARSE_POINT;
    }
    if target.as_ref().is_some_and(|m| m.permissions().mode() & 0o222 == 0) {
        a |= attrs::READONLY;
    }
    let ms = |t: std::io::Result<SystemTime>| match t.map(|t| t.duration_since(UNIX_EPOCH)) {
        Ok(Ok(d)) => d.as_millis() as i64,
        // (before 1970)
        Ok(Err(e)) => -(e.duration().as_millis() as i64),
        Err(_) => 0,
    };
    let size = target.as_ref().filter(|m| m.is_file()).map_or(0, |m| m.len());
    let modified = target.as_ref().map_or(0, |m| ms(m.modified()));
    // (not every file system keeps it: 0 is "unknown")
    let created = target.as_ref().map_or(0, |m| ms(m.created()));
    let mut e = Entry::new(name, if is_dir { EntryKind::Dir } else { EntryKind::File }, size, modified, created, a);
    e.link = link;
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let d = std::env::temp_dir().join(format!("rf-linux-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Temp(d)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn all(dir: &Path) -> Vec<Entry> {
        let mut v = Vec::new();
        list_dir(dir, 100, &|| false, &mut |b| v.extend(b)).unwrap();
        v
    }

    #[test]
    fn files_and_folders_come_in_batches() {
        let t = Temp::new("list");
        std::fs::create_dir(t.0.join("sub")).unwrap();
        for i in 0..250 {
            std::fs::write(t.0.join(format!("f{i}.TXT")), b"hello").unwrap();
        }
        let (mut seen, mut batches) = (Vec::new(), 0);
        let n = list_dir(&t.0, 100, &|| false, &mut |b| {
            batches += 1;
            seen.extend(b)
        });
        assert_eq!((n.unwrap(), seen.len(), batches), (251, 251, 3));
        assert!(seen.iter().any(|e| e.is_dir() && &*e.name == "sub"));
        assert!(seen.iter().any(|e| &*e.name == "f7.TXT" && e.size == 5 && &*e.ext == "txt" && e.modified_ms > 1_600_000_000_000));
        assert!(matches!(list_dir(&t.0, 100, &|| true, &mut |_| {}), Err(ListError::Cancelled)));
    }

    #[test]
    fn links_show_as_what_they_stand_for_and_dot_names_are_hidden() {
        let t = Temp::new("links");
        std::fs::create_dir(t.0.join("real")).unwrap();
        std::fs::write(t.0.join(".secret"), b"abc").unwrap();
        for (to, name) in [("real", "to-dir"), (".secret", "to-file"), ("gone", "broken")] {
            std::os::unix::fs::symlink(to, t.0.join(name)).unwrap();
        }
        let v = all(&t.0);
        let of = |n: &str| v.iter().find(|e| &*e.name == n).map(|e| (e.is_dir(), e.link, e.is_hidden())).unwrap();
        assert_eq!(of("real"), (true, false, false));
        assert_eq!(of("to-dir"), (true, true, false));
        assert_eq!(of("to-file"), (false, true, false));
        assert_eq!(of("broken"), (false, true, false));
        assert_eq!(of(".secret"), (false, false, true));
        // one entry asked for alone is the one of the list
        for e in &v {
            let one = stat_entry(&t.0, &e.name).unwrap().unwrap();
            assert_eq!((one.kind, one.size, one.modified_ms, one.attrs, one.link), (e.kind, e.size, e.modified_ms, e.attrs, e.link), "{}", e.name);
        }
    }

    #[test]
    fn a_gone_entry_and_a_gone_folder_are_told_apart() {
        let t = Temp::new("gone");
        std::fs::write(t.0.join("file"), b"").unwrap();
        assert!(matches!(stat_entry(&t.0, "nothing"), Ok(None)));
        assert!(matches!(stat_entry(&t.0.join("no"), "nothing"), Err(ListError::NotFound)));
        assert!(matches!(stat_entry(&t.0, "../etc"), Err(ListError::InvalidName)));
        assert!(matches!(list_dir(&t.0.join("no"), 10, &|| false, &mut |_| {}), Err(ListError::NotFound)));
        assert!(matches!(list_dir(&t.0.join("file"), 10, &|| false, &mut |_| {}), Err(ListError::InvalidName)));
    }

    /// Names Windows forbids, and one that is no UTF-8: listed, not a panic.
    #[test]
    fn any_name_a_file_can_have_is_listed() {
        use std::os::unix::ffi::OsStrExt as _;
        let t = Temp::new("names");
        for n in ["a*b?.txt", "back\\slash", "ไฟล์ ไทย"] {
            std::fs::write(t.0.join(n), b"1").unwrap();
            assert!(stat_entry(&t.0, n).unwrap().is_some(), "{n}");
        }
        std::fs::write(t.0.join(std::ffi::OsStr::from_bytes(b"bad\xff")), b"1").unwrap();
        assert_eq!(all(&t.0).len(), 4);
    }

    #[test]
    fn a_folder_with_files_only_has_no_subfolder() {
        let t = Temp::new("subfolder");
        std::fs::create_dir_all(t.0.join("branch/inner")).unwrap();
        std::fs::create_dir(t.0.join("leaf")).unwrap();
        std::fs::write(t.0.join("leaf/a.txt"), b"x").unwrap();
        assert_eq!(has_subfolder(&t.0.join("leaf")), Some(false));
        assert_eq!(has_subfolder(&t.0.join("branch")), Some(true));
        assert_eq!(has_subfolder(&t.0.join("gone")), None);
    }
}
