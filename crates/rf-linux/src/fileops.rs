//! Copy, move, rename, delete: rf-win's `fileops`, whose Windows side is the shell's engine. Here the copy engine (`fastcopy`) does every
//! transfer, `fastdelete` every permanent delete and `recycle` the rest.
//!
//! Nothing is ever done in another way than asked: an item the trash can't take stays where it is, and the error says so.
//! Blocking: call from a worker thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub use crate::copy_os::rename_no_replace;
use crate::tr::tr;
pub use crate::transfer::{ByteProgress, Held, HeldSkipped, InUse, Tracker, Transfer, unique_name};

/// What an operation was doing, for the words of what it left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Copy,
    Move,
    Delete,
    Recycle,
    Restore,
}

/// The error of an operation that left `left` items undone: how many, and the first reason the system gave.
pub(crate) fn not_done(job: Job, left: usize, tracker: &Tracker) -> anyhow::Error {
    let mut s = match job {
        Job::Copy => tr("Items that could not be copied"),
        Job::Move => tr("Items that could not be moved"),
        Job::Delete => tr("Items that could not be deleted"),
        Job::Recycle => tr("Items that could not be moved to the Recycle Bin"),
        Job::Restore => tr("Items that could not be restored"),
    }
    .to_string();
    s.push_str(&format!(": {left}"));
    if let Some((e, at)) = tracker.failures.lock().unwrap().first() {
        let name = at.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        s.push_str(&format!(" ({name}: {e})"));
    }
    anyhow::anyhow!(s)
}

fn quiet_tracker() -> Arc<Tracker> {
    Arc::new(Tracker::new(Box::new(|_, _, _| {}), Arc::new(AtomicBool::new(false))))
}

/// Copy or move into `dest_dir`. A copy into the items' own folder makes "x (2)" names.
pub fn transfer(kind: Transfer, sources: &[PathBuf], dest_dir: &Path) -> anyhow::Result<bool> {
    transfer_tracked(kind, sources, dest_dir, quiet_tracker())
}

pub fn transfer_tracked(kind: Transfer, sources: &[PathBuf], dest_dir: &Path, tracker: Arc<Tracker>) -> anyhow::Result<bool> {
    crate::fastcopy::transfer(kind, sources, dest_dir, tracker)
}

/// Delete to the trash (`permanent = false`) or for good. Nothing asks here: the caller has.
pub fn delete(paths: &[PathBuf], permanent: bool) -> anyhow::Result<bool> {
    delete_tracked(paths, permanent, quiet_tracker())
}

pub fn delete_tracked(paths: &[PathBuf], permanent: bool, tracker: Arc<Tracker>) -> anyhow::Result<bool> {
    tracker.failures.lock().unwrap().clear();
    if permanent {
        return crate::fastdelete::delete_permanent(paths, tracker, crate::fastdelete::threads_for(paths));
    }
    let rest = crate::recycle::put(paths, &tracker);
    if tracker.cancel.load(Ordering::Relaxed) {
        return Ok(false);
    }
    if rest.is_empty() { Ok(true) } else { Err(not_done(Job::Recycle, rest.len(), &tracker)) }
}

/// Gives `path` the name `new_name` in its folder; fails when the name is taken.
pub fn rename(path: &Path, new_name: &str) -> anyhow::Result<bool> {
    // (with a "/" in it the name would be another folder's: a move, or a file somewhere unseen)
    if new_name.is_empty() || new_name == "." || new_name == ".." || new_name.contains(['/', '\0']) {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidFilename).into());
    }
    rename_no_replace(path, &path.with_file_name(new_name))?;
    Ok(true)
}

/// `name`, `name (2)`, … (the caller passes the name in the UI language) — returns the created path.
pub fn new_folder(dir: &Path, name: &str) -> anyhow::Result<PathBuf> {
    let p = unique_name(dir, name, "");
    std::fs::create_dir(&p)?;
    Ok(p)
}

/// A new folder in a shell folder with no file-system path (Windows' phones over MTP). On Linux such a folder has a path (the
/// desktop's gvfs mounts it), and [`new_folder`] makes it: there is no shell folder to ask.
pub fn new_folder_in_shell(_parsing: &str, _name: &str) -> anyhow::Result<bool> {
    anyhow::bail!("no shell folders on Linux")
}

pub fn new_text_file(dir: &Path, name: &str) -> anyhow::Result<PathBuf> {
    let p = unique_name(dir, name, ".txt");
    std::fs::OpenOptions::new().write(true).create_new(true).open(&p)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink};
    use std::time::{Duration, UNIX_EPOCH};

    fn place(name: &str) -> PathBuf {
        place_in(&std::env::temp_dir(), name)
    }

    fn place_in(dir: &Path, name: &str) -> PathBuf {
        let d = dir.join(format!("rf-ops-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    fn mode(p: &Path) -> u32 {
        std::fs::symlink_metadata(p).unwrap().mode() & 0o7777
    }

    /// A folder with what Linux files can be: links (one leading nowhere, one to a folder), modes, an old date, two names that differ in
    /// their letters' case, a name that is not UTF-8, one with a line break, and a hidden one.
    fn tree(root: &Path) {
        std::fs::create_dir_all(root.join("sub/private")).unwrap();
        std::fs::create_dir_all(root.join("empty")).unwrap();
        for (name, text) in [("A.txt", "big"), ("a.txt", "small"), ("sub/run.sh", "#!/bin/sh"), ("sub/private/key", "secret"), ("tab\tline\nbreak %41", "x"), (".hidden", "")] {
            std::fs::write(root.join(name), text).unwrap();
        }
        std::fs::write(root.join(OsStr::from_bytes(b"caf\xe9")), "latin").unwrap();
        std::fs::write(root.join(OsStr::from_bytes(b"caf\xe8")), "other").unwrap();
        symlink("a.txt", root.join("link")).unwrap();
        symlink("/nowhere/at all", root.join("broken")).unwrap();
        symlink("sub", root.join("linked folder")).unwrap();
        std::fs::set_permissions(root.join("sub/run.sh"), std::fs::Permissions::from_mode(0o4755)).unwrap();
        std::fs::set_permissions(root.join("sub/private/key"), std::fs::Permissions::from_mode(0o400)).unwrap();
        std::fs::set_permissions(root.join("sub/private"), std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::File::options().write(true).open(root.join("a.txt")).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000)).unwrap();
    }

    /// Every item below `root`: its path, its mode, what it holds, and its date.
    fn told(root: &Path) -> Vec<(PathBuf, u32, Vec<u8>, i64)> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(p) = stack.pop() {
            let m = std::fs::symlink_metadata(&p).unwrap();
            let what = if m.is_symlink() {
                std::fs::read_link(&p).unwrap().as_os_str().as_bytes().to_vec()
            } else if m.is_dir() {
                stack.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
                b"dir".to_vec()
            } else {
                std::fs::read(&p).unwrap()
            };
            // (a copy never runs as the owner of its source)
            out.push((p.strip_prefix(root).unwrap().to_path_buf(), m.mode() & 0o777, what, m.mtime()));
        }
        out.sort();
        out
    }

    #[test]
    fn a_copy_has_every_kind_of_item_as_it_was() {
        let d = place("copy");
        let src = d.join("src");
        tree(&src);
        std::fs::create_dir(d.join("to")).unwrap();
        assert!(transfer(Transfer::Copy, &[src.clone()], &d.join("to")).unwrap());
        assert_eq!(told(&d.join("to/src")), told(&src));
        assert_eq!(mode(&d.join("to/src/sub/run.sh")), 0o755, "the copy does not run as its owner");
        // once more: what is there stays, and nothing is copied over it
        assert!(transfer(Transfer::Copy, &[src.join("a.txt"), src.join("link")], &d.join("to/src")).unwrap());
        assert_eq!(std::fs::read_link(d.join("to/src/link (2)")).unwrap(), Path::new("a.txt"));
        assert_eq!(std::fs::read(d.join("to/src/a (2).txt")).unwrap(), b"small");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_copy_in_its_own_folder_gets_a_name_of_its_own() {
        let d = place("dup");
        std::fs::write(d.join("a.txt"), "1").unwrap();
        std::fs::create_dir(d.join("x.y")).unwrap();
        for _ in 0..2 {
            assert!(transfer(Transfer::Copy, &[d.join("a.txt"), d.join("x.y")], &d).unwrap());
        }
        assert!(transfer(Transfer::Move, &[d.join("a.txt")], &d).unwrap(), "a move there does nothing");
        for n in ["a.txt", "a (2).txt", "a (3).txt", "x.y", "x.y (2)", "x.y (3)"] {
            assert!(d.join(n).exists(), "{n}");
        }
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 6);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Between two drives (`/dev/shm` is in memory): the copy arrives whole, and only then the source goes.
    #[test]
    fn a_move_to_another_drive_arrives_whole() {
        let shm = Path::new("/dev/shm");
        let d = place("across");
        if !shm.is_dir() || crate::copy_os::same_volume(&d, shm) {
            eprintln!("NOT RUN: /dev/shm is no drive of its own here");
            return;
        }
        let to = place_in(shm, "across");
        let src = d.join("src");
        tree(&src);
        std::fs::create_dir(d.join("outside")).unwrap();
        std::fs::create_dir(d.join("outside/empty")).unwrap();
        symlink(d.join("outside"), src.join("way out")).unwrap();
        let before = told(&src);
        assert!(transfer(Transfer::Move, &[src.clone()], &to).unwrap());
        assert_eq!(told(&to.join("src")), before);
        assert!(!src.exists(), "the source is gone");
        assert!(d.join("outside/empty").exists(), "what a link leads to is not the move's");
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&to);
    }

    #[test]
    fn a_move_on_one_drive_merges_and_never_replaces_unasked() {
        let d = place("merge");
        for (n, t) in [("from/x/a", "new"), ("from/x/b", "b"), ("to/x/a", "old")] {
            std::fs::create_dir_all(d.join(n).parent().unwrap()).unwrap();
            std::fs::write(d.join(n), t).unwrap();
        }
        assert!(transfer(Transfer::Move, &[d.join("from/x")], &d.join("to")).unwrap());
        assert_eq!(std::fs::read(d.join("to/x/a")).unwrap(), b"old");
        assert_eq!(std::fs::read(d.join("to/x/a (2)")).unwrap(), b"new");
        assert!(d.join("to/x/b").exists() && !d.join("from/x").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_cannot_be_copied_is_said_and_stays() {
        let d = place("refused");
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::create_dir(d.join("to")).unwrap();
        symlink(d.join("a/b"), d.join("way in")).unwrap();
        for into in ["a", "a/b", "way in"] {
            for kind in [Transfer::Copy, Transfer::Move] {
                let e = transfer(kind, &[d.join("a")], &d.join(into)).unwrap_err().to_string();
                assert!(e.contains(": 1 (a: A folder cannot be"), "{into}: {e}");
            }
        }
        assert_eq!(std::fs::read_dir(d.join("a/b")).unwrap().count(), 0);
        // a pipe: a copy that opened it would wait for ever
        assert!(std::process::Command::new("mkfifo").arg(d.join("pipe")).status().unwrap().success());
        std::fs::write(d.join("z"), "z").unwrap();
        let e = transfer(Transfer::Copy, &[d.join("pipe"), d.join("z"), d.join("gone")], &d.join("to")).unwrap_err().to_string();
        assert!(e.starts_with("Items that could not be copied: 2"), "{e}");
        assert_eq!(std::fs::read(d.join("to/z")).unwrap(), b"z", "the rest is copied");
        assert!(!d.join("to/pipe").exists());
        assert!(transfer(Transfer::Copy, &[PathBuf::from("z")], &d.join("to")).is_err(), "not a full path");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_rename_never_replaces_and_never_leaves_its_folder() {
        let d = place("rename");
        std::fs::write(d.join("a"), "a").unwrap();
        std::fs::write(d.join("b"), "b").unwrap();
        assert!(rename(&d.join("a"), "b").is_err());
        for bad in ["", ".", "..", "x/y", "../z", "/tmp/z"] {
            assert!(rename(&d.join("a"), bad).is_err(), "{bad}");
        }
        assert_eq!((std::fs::read(d.join("a")).unwrap(), std::fs::read(d.join("b")).unwrap()), (b"a".to_vec(), b"b".to_vec()));
        assert!(rename(&d.join("a"), "A").unwrap());
        assert!(d.join("A").exists() && !d.join("a").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_permanent_delete_leaves_what_links_lead_to_and_every_mode() {
        let d = place("delete");
        tree(&d.join("src"));
        std::fs::create_dir(d.join("kept")).unwrap();
        std::fs::write(d.join("kept/a"), "1").unwrap();
        std::fs::set_permissions(d.join("kept/a"), std::fs::Permissions::from_mode(0o444)).unwrap();
        symlink(d.join("kept"), d.join("src/to kept")).unwrap();
        symlink(d.join("kept"), d.join("top link")).unwrap();
        assert!(delete(&[d.join("src"), d.join("top link"), d.join("gone already")], true).unwrap());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        assert_eq!((std::fs::read(d.join("kept/a")).unwrap(), mode(&d.join("kept/a"))), (b"1".to_vec(), 0o444));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The journal of a copy keeps names as they are, whatever bytes they have: a resumed job must not look for another file.
    #[test]
    fn any_name_goes_through_the_journals_text() {
        for raw in [&b"/a/caf\xe9"[..], b"/tab\there", b"/line\nbreak", b"/%41 100%", "/ไทย 😀".as_bytes(), b"/\xff\xfe"] {
            let p = Path::new(OsStr::from_bytes(raw));
            let text = crate::copy_os::path_text(p);
            assert!(text.bytes().all(|b| b.is_ascii_graphic()), "{text}");
            assert_eq!(crate::copy_os::path_from(&text), p);
        }
    }

    #[test]
    fn replacing_a_file_with_a_very_long_name_works() {
        let d = place("long");
        let name = format!("{}.txt", "ก".repeat(83));
        for (n, t) in [("from", "new"), ("to", "old")] {
            std::fs::create_dir(d.join(n)).unwrap();
            std::fs::write(d.join(n).join(&name), t).unwrap();
        }
        let mut t = Tracker::new(Box::new(|_, _, _| {}), Arc::new(AtomicBool::new(false)));
        t.ask = Some(Box::new(|c| Some(vec![crate::fastcopy::Resolve::Replace; c.len()])));
        assert!(transfer_tracked(Transfer::Copy, &[d.join("from").join(&name)], &d.join("to"), Arc::new(t)).unwrap());
        assert_eq!(std::fs::read(d.join("to").join(&name)).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(d.join("to")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
