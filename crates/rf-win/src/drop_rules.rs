//! What a drop does: copy or move, and where it makes no sense. Shared with rf-linux; `dnd` gives these names on.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::fileops::Transfer;

/// How long a copy-only drag may last before its paths stop being marked (a drag that never returns must not mark them for good).
const DRAG_LIMIT: Duration = Duration::from_secs(600);
/// How long the paths stay marked after the drag's loop has ended.
const AFTER_DRAG: Duration = Duration::from_secs(5);

/// Paths of drags that must never be moved, each with the time its mark ends.
static COPY_ONLY: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

#[cfg(windows)]
fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

// ("a" and "A" are two files on Linux)
#[cfg(not(windows))]
fn key(p: &Path) -> String {
    crate::copy_os::key(p)
}

/// Marks `items` as the subject of a copy-only drag for `for_how_long` (replacing an earlier mark of the same path).
pub fn mark_copy_only(items: &[PathBuf], for_how_long: Duration) {
    let now = Instant::now();
    let Ok(mut marks) = COPY_ONLY.lock() else { return };
    marks.retain(|(_, until)| *until > now);
    for p in items {
        let k = key(p);
        marks.retain(|(m, _)| *m != k);
        marks.push((k, now + for_how_long));
    }
}

/// Runs a drag of `items` that may only be copied, marked as such.
pub(crate) fn copy_only_during<R>(items: &[PathBuf], drag: impl FnOnce() -> R) -> R {
    mark_copy_only(items, DRAG_LIMIT);
    let r = drag();
    // (the drop is handled a moment after the loop ends: the paths stay marked for that, then they are let go)
    mark_copy_only(items, AFTER_DRAG);
    r
}

/// Whether every one of `sources` belongs to a copy-only drag that is going on or has just ended at `now`.
fn copy_only_at(sources: &[PathBuf], now: Instant) -> bool {
    let Ok(marks) = COPY_ONLY.lock() else { return false };
    !sources.is_empty() && sources.iter().all(|s| marks.iter().any(|(m, until)| *until > now && *m == key(s)))
}

/// Explorer's default for a plain drag: same volume → move, otherwise copy.
/// Ctrl forces copy, Shift forces move.
/// What a drag without Ctrl or Shift does (Settings › Files and folders; issue 466: "Choose if a mouse file drag does a move or a copy").
/// 0: as Windows does (a move on the same drive, else a copy), 1: always a move, 2: always a copy. Ctrl and Shift still decide.
static PLAIN_DRAG: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Sets [`PLAIN_DRAG`] (from the settings).
pub fn set_plain_drag(kind: u8) {
    PLAIN_DRAG.store(kind.min(2), std::sync::atomic::Ordering::Relaxed);
}

pub fn default_transfer(sources: &[PathBuf], dest_dir: &Path, ctrl: bool, shift: bool) -> Transfer {
    transfer_with(sources, dest_dir, ctrl, shift, PLAIN_DRAG.load(std::sync::atomic::Ordering::Relaxed))
}

/// [`default_transfer`] with the plain-drag setting given (`plain`, see [`PLAIN_DRAG`]).
fn transfer_with(sources: &[PathBuf], dest_dir: &Path, ctrl: bool, shift: bool, plain: u8) -> Transfer {
    // (a drag that was started copy-only, the Start panel's recommended files, is copied by our own windows as well: not even Shift moves it)
    if copy_only_at(sources, Instant::now()) {
        return Transfer::Copy;
    }
    if ctrl {
        return Transfer::Copy;
    }
    if shift {
        return Transfer::Move;
    }
    match plain {
        1 => return Transfer::Move,
        2 => return Transfer::Copy,
        _ => {}
    }
    match sources.first() {
        Some(s) if same_drive(s, dest_dir) => Transfer::Move,
        _ => Transfer::Copy,
    }
}

#[cfg(windows)]
fn same_drive(a: &Path, b: &Path) -> bool {
    let vol = |p: &Path| p.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase());
    vol(a) == vol(b)
}

/// By the mounts alone: this is asked at every move of a drag, on the interface thread, and a look at the files may wait for a server.
#[cfg(not(windows))]
fn same_drive(a: &Path, b: &Path) -> bool {
    let all = crate::mounts::mounts();
    let dir = |p: &Path| crate::mounts::holding(&all, p).map(|m| &m.dir);
    dir(a) == dir(b)
}

/// True when dropping `sources` into `dest_dir` makes no sense (onto itself or its own child, or a move into the folder they are in).
pub fn is_invalid_drop(sources: &[PathBuf], dest_dir: &Path) -> bool {
    is_invalid_drop_as(sources, dest_dir, Transfer::Move)
}

/// [`is_invalid_drop`] for a drop that is known to be a `kind`: a COPY into the folder the items are in makes "x - Copy" beside them,
/// as in Explorer (issue 219: Ctrl and a drop in the same folder did nothing).
pub fn is_invalid_drop_as(sources: &[PathBuf], dest_dir: &Path, kind: Transfer) -> bool {
    sources.iter().any(|s| dest_dir == s || dest_dir.starts_with(s))
        || (kind == Transfer::Move && sources.iter().all(|s| s.parent() == Some(dest_dir)))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn transfer_rules() {
        let src = vec![PathBuf::from(r"C:\a\x.txt")];
        assert_eq!(default_transfer(&src, Path::new(r"C:\b"), false, false), Transfer::Move);
        assert_eq!(default_transfer(&src, Path::new(r"D:\b"), false, false), Transfer::Copy);
        assert_eq!(default_transfer(&src, Path::new(r"D:\b"), false, true), Transfer::Move);
        assert_eq!(default_transfer(&src, Path::new(r"C:\b"), true, false), Transfer::Copy);
        // the setting for a plain drag (issue 466); Ctrl and Shift still win
        assert_eq!(transfer_with(&src, Path::new(r"C:"), false, false, 2), Transfer::Copy);
        assert_eq!(transfer_with(&src, Path::new(r"C:"), false, true, 2), Transfer::Move);
        assert_eq!(transfer_with(&src, Path::new(r"D:"), false, false, 1), Transfer::Move);
        assert_eq!(transfer_with(&src, Path::new(r"D:"), true, false, 1), Transfer::Copy);
        assert_eq!(transfer_with(&src, Path::new(r"D:"), false, false, 0), Transfer::Copy);
        assert!(is_invalid_drop(&src, Path::new(r"C:\a")));
        assert!(is_invalid_drop(&[PathBuf::from(r"C:\a")], Path::new(r"C:\a\sub")));
        assert!(!is_invalid_drop(&src, Path::new(r"C:\b")));
        // a copy into the items' own folder is a duplicate; a folder still cannot go into itself or its own child
        assert!(!is_invalid_drop_as(&src, Path::new(r"C:\a"), Transfer::Copy));
        assert!(is_invalid_drop_as(&[PathBuf::from(r"C:\a")], Path::new(r"C:\a"), Transfer::Copy));
        assert!(is_invalid_drop_as(&[PathBuf::from(r"C:\a")], Path::new(r"C:\a\sub"), Transfer::Copy));
    }

    #[test]
    fn a_file_dragged_copy_only_is_copied_by_our_own_windows_even_on_the_same_drive() {
        let mine = PathBuf::from("C:/rf-copy-only-test/mine.txt");
        let other = PathBuf::from("C:/rf-copy-only-test/other.txt");
        let one = |p: &PathBuf, shift: bool| default_transfer(std::slice::from_ref(p), Path::new("C:/rf-copy-only-dest"), false, shift);
        // (before the fix a same-volume drop was a Move whatever the drag allowed)
        assert_eq!(one(&mine, false), Transfer::Move);
        mark_copy_only(std::slice::from_ref(&mine), Duration::from_secs(60));
        assert_eq!(one(&mine, false), Transfer::Copy);
        assert_eq!(one(&mine, true), Transfer::Copy, "Shift does not move it");
        assert_eq!(default_transfer(&[PathBuf::from("c:/RF-COPY-ONLY-TEST/MINE.TXT")], Path::new("C:/rf-copy-only-dest"), false, false), Transfer::Copy, "case does not matter");
        // another file, or a list that is not all marked, keeps the ordinary rule
        assert_eq!(one(&other, false), Transfer::Move);
        assert_eq!(default_transfer(&[mine.clone(), other], Path::new("C:/rf-copy-only-dest"), false, false), Transfer::Move);
        // the mark ends
        assert!(copy_only_at(std::slice::from_ref(&mine), Instant::now()));
        assert!(!copy_only_at(std::slice::from_ref(&mine), Instant::now() + Duration::from_secs(61)));
        mark_copy_only(std::slice::from_ref(&mine), Duration::ZERO);
        assert_eq!(one(&mine, false), Transfer::Move);
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn the_same_drive_moves_and_keys_decide() {
        let src = vec![PathBuf::from("/home/x.txt")];
        // (/proc is mounted everywhere, and is not the drive of /home)
        assert_eq!(transfer_with(&src, Path::new("/home/b"), false, false, 0), Transfer::Move);
        assert_eq!(transfer_with(&src, Path::new("/proc"), false, false, 0), Transfer::Copy);
        assert_eq!(transfer_with(&src, Path::new("/proc"), false, true, 0), Transfer::Move);
        assert_eq!(transfer_with(&src, Path::new("/home/b"), true, false, 0), Transfer::Copy);
        assert_eq!(transfer_with(&src, Path::new("/home/b"), false, false, 2), Transfer::Copy);
        assert!(is_invalid_drop(&src, Path::new("/home")));
        assert!(!is_invalid_drop_as(&src, Path::new("/home"), Transfer::Copy));
        assert!(is_invalid_drop_as(&["/a".into()], Path::new("/a/sub"), Transfer::Copy));
    }

    #[test]
    fn a_copy_only_file_is_copied_and_its_namesake_in_capitals_is_another() {
        let mine = PathBuf::from("/rf-copy-only-test/mine.txt");
        mark_copy_only(std::slice::from_ref(&mine), Duration::from_secs(60));
        let one = |p: &str| default_transfer(&[p.into()], Path::new("/rf-copy-only-dest"), false, true);
        assert_eq!(one("/rf-copy-only-test/mine.txt"), Transfer::Copy, "Shift does not move it");
        assert_eq!(one("/rf-copy-only-test/MINE.txt"), Transfer::Move);
    }
}
