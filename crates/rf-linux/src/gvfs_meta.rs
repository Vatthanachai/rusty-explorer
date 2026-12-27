//! What GNOME's Files remembers about a folder beside the file system: its own icon (`metadata::custom-icon`). GVfs keeps that in
//! `~/.local/share/gvfs-metadata`: one database for the home folder ("home"), one for the rest of the system's disk ("root") and one
//! for each other disk ("uuid-…"), each with a journal of the changes since it was written (`….log`).
//!
//! They are read here, not asked for through `gio`: a program started for every folder of a list would be far too slow, and most
//! databases hold no icon at all, which one look tells. Only `gio` writes them ([`crate::folder_custom`]).
//!
//! The files are another program's: every offset is checked, nothing is followed without an end, and what does not read is "no icon".

use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// The key as it stands in the files (`metadata::` is only how `gio` writes it). `custom-icon-name` is a theme's icon by name.
const ICON: &[u8] = b"custom-icon";
const ICON_NAME: &[u8] = b"custom-icon-name";
/// A database far bigger than any desktop makes is not read.
const MAX_FILE: u64 = 32 << 20;
/// Folders copied from copied folders: how many copies back an icon is looked for.
const MAX_COPIES: usize = 8;

/// One change of the journal that can touch an icon.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    /// The path, whether the key is `custom-icon-name`, and the value (`None`: taken away).
    Set(Vec<u8>, bool, Option<Vec<u8>>),
    /// To, from.
    Copy(Vec<u8>, Vec<u8>),
    Remove(Vec<u8>),
}

/// The databases' part about one disk.
#[derive(Default)]
pub struct Meta {
    /// The database's file.
    file: PathBuf,
    /// The folder the paths in the files begin at.
    root: PathBuf,
    tree: Vec<u8>,
    changes: Vec<Change>,
}

impl Meta {
    /// What is remembered about the folders in `dir` (its real path). Empty for most disks, and then [`Self::icon`] costs nothing.
    pub fn of(dir: &Path) -> Meta {
        let (Some(data), Some(home)) = (dirs::data_dir(), dirs::home_dir()) else { return Meta::default() };
        let home = std::fs::canonicalize(&home).unwrap_or(home);
        let Some((name, root)) = database(dir, &home, &crate::mounts::mounts(), uuid_of) else { return Meta::default() };
        Meta::read(&data.join("gvfs-metadata"), &name, root)
    }

    fn read(folder: &Path, name: &str, root: PathBuf) -> Meta {
        let Some(tree) = bytes(&folder.join(name)) else { return Meta::default() };
        // (the journal belongs to one writing of the database, by the number in both)
        let journal = tree.get(12..16).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes).and_then(|tag| bytes(&folder.join(format!("{name}-{tag:08x}.log"))));
        Meta { file: folder.join(name), ..Meta::new(root, tree, journal.unwrap_or_default()) }
    }

    fn new(root: PathBuf, mut tree: Vec<u8>, journal: Vec<u8>) -> Meta {
        let holds = |b: &[u8]| b.windows(ICON.len()).any(|w| w == ICON);
        if !tree.starts_with(b"\xda\x1ameta\x01") || !holds(&tree) {
            tree.clear();
        }
        // (a folder that was only moved is in the journal by its two paths, without a word of the icon the database has for it)
        let changes = if !tree.is_empty() || holds(&journal) { changes(&journal) } else { Vec::new() };
        Meta { file: PathBuf::new(), root, tree, changes }
    }

    /// The icon the folder was given: an address (`file:///…`), a path from the folder, or a theme's icon by name.
    pub fn icon(&self, folder: &Path) -> Option<String> {
        self.given(folder).map(|(_, icon)| icon)
    }

    /// [`Self::icon`], after the key it is under.
    fn given(&self, folder: &Path) -> Option<(&'static str, String)> {
        if self.tree.is_empty() && self.changes.is_empty() {
            return None;
        }
        let path = self.path_of(folder)?;
        let get = |name: bool| self.at(&path, name, self.changes.len(), 0).filter(|v| !v.is_empty()).map(|v| String::from_utf8_lossy(&v).into_owned());
        get(false).map(|v| ("metadata::custom-icon", v)).or_else(|| get(true).map(|v| ("metadata::custom-icon-name", v)))
    }

    /// The folder as the files write it.
    fn path_of(&self, folder: &Path) -> Option<Vec<u8>> {
        let inside = folder.strip_prefix(&self.root).ok()?;
        Some([b"/", inside.as_os_str().as_bytes()].concat())
    }

    /// Whether `folder` or one somewhere inside it may have an icon. (A yes too many costs a call to GVfs, no more.)
    fn any_in(&self, folder: &[u8]) -> bool {
        let touched = |c: &Change| match c {
            Change::Set(p, _, value) => value.is_some() && below(p, folder).is_some(),
            Change::Copy(to, _) => below(to, folder).is_some() || below(folder, to).is_some(),
            Change::Remove(_) => false,
        };
        self.changes.iter().any(touched) || self.any_in_tree(folder).unwrap_or(false)
    }

    fn any_in_tree(&self, folder: &[u8]) -> Option<bool> {
        let keys: Vec<usize> = [ICON, ICON_NAME].iter().filter_map(|k| self.key(k)).collect();
        let mut open = vec![self.entry(folder)?];
        // (and so is each folder's list of values: a broken file may give them all the same long one)
        let mut values = self.tree.len() / 8;
        // (each folder is a place of its own in the file: more of them than fit are a circle in a broken one)
        for _ in 0..self.tree.len() / 16 {
            let Some(entry) = open.pop() else { return Some(false) };
            if let Some(list) = self.u32(entry + 8).filter(|&at| at != 0) {
                let Some(left) = values.checked_sub(self.u32(list).unwrap_or(0)) else { return Some(false) };
                values = left;
            }
            if keys.iter().any(|&k| self.value(entry, k).is_some()) {
                return Some(true);
            }
            if let Some(inside) = self.u32(entry + 4).filter(|&at| at != 0) {
                let left = (self.tree.len() / 16).saturating_sub(open.len());
                open.extend((0..self.u32(inside)?.min(left)).map(|i| inside + 4 + i * 16));
            }
        }
        Some(false)
    }

    /// The value after the first `upto` changes.
    fn at(&self, path: &[u8], name: bool, upto: usize, copies: usize) -> Option<Vec<u8>> {
        for (i, c) in self.changes[..upto].iter().enumerate().rev() {
            match c {
                Change::Set(p, n, value) if p == path && *n == name => return value.clone(),
                Change::Remove(p) if below(path, p).is_some() => return None,
                Change::Copy(to, from) => {
                    if let Some(rest) = below(path, to) {
                        return if copies < MAX_COPIES { self.at(&[from, rest].concat(), name, i, copies + 1) } else { None };
                    }
                }
                _ => {}
            }
        }
        self.in_tree(path, if name { ICON_NAME } else { ICON })
    }

    fn u32(&self, at: usize) -> Option<usize> {
        Some(u32::from_be_bytes(self.tree.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
    }

    fn text(&self, at: usize) -> Option<&[u8]> {
        self.tree.get(at..)?.split(|&b| b == 0).next()
    }

    /// The header, then from the root folder down: a folder is its name, its folders, its values and a time, each a place in the file.
    fn in_tree(&self, path: &[u8], key: &[u8]) -> Option<Vec<u8>> {
        self.value(self.entry(path)?, self.key(key)?)
    }

    fn key(&self, key: &[u8]) -> Option<usize> {
        let keys = self.u32(20)?;
        (0..self.u32(keys)?.min(self.tree.len() / 4)).find(|i| {
            // (only as far as the key is long: the text at a wrong place may be the whole file)
            let rest = self.u32(keys + 4 + i * 4).and_then(|at| self.tree.get(at..)?.strip_prefix(key));
            rest.is_some_and(|rest| rest.first().is_none_or(|&b| b == 0))
        })
    }

    fn entry(&self, path: &[u8]) -> Option<usize> {
        let mut entry = self.u32(16)?;
        for part in path.split(|&b| b == b'/').filter(|p| !p.is_empty()) {
            let inside = self.u32(entry.checked_add(4)?).filter(|&at| at != 0)?;
            // (sorted by name, as GVfs looks them up)
            let (mut low, mut high) = (0, self.u32(inside)?.min(self.tree.len() / 16));
            entry = loop {
                if low >= high {
                    return None;
                }
                let mid = (low + high) / 2;
                let at = inside + 4 + mid * 16;
                match self.text(self.u32(at)?)?.cmp(part) {
                    std::cmp::Ordering::Equal => break at,
                    std::cmp::Ordering::Less => low = mid + 1,
                    std::cmp::Ordering::Greater => high = mid,
                }
            };
        }
        Some(entry)
    }

    fn value(&self, entry: usize, wanted: usize) -> Option<Vec<u8>> {
        let values = self.u32(entry.checked_add(8)?).filter(|&at| at != 0)?;
        // (a list of values has the top bit of its key set, so it is no icon)
        let at = (0..self.u32(values)?.min(self.tree.len() / 8)).map(|i| values + 4 + i * 8).find(|&at| self.u32(at) == Some(wanted))?;
        Some(self.text(self.u32(at + 4)?)?.to_vec())
    }
}

/// The folder `from` was just renamed to `to`, on the same disk: what GNOME remembers of it, and of the folders in it, goes along, as
/// when its Files does the renaming. Nothing is asked when no folder in it has an icon. Whether it did.
pub fn moved(from: &Path, to: &Path) -> bool {
    let real = |p: &Path| Some(std::fs::canonicalize(p.parent()?).ok()?.join(p.file_name()?));
    let (Some(from), Some(to)) = (real(from), real(to)) else { return false };
    let meta = from.parent().map(Meta::of).unwrap_or_default();
    let (Some(old), Some(new)) = (meta.path_of(&from), meta.path_of(&to)) else { return false };
    if !meta.any_in(&old) {
        return false;
    }
    let call = ["call", "--session", "--timeout", "5", "--dest", "org.gtk.vfs.Metadata", "--object-path", "/org/gtk/vfs/metadata", "--method", "org.gtk.vfs.Metadata.Move"];
    let what = [meta.file.as_os_str().as_bytes(), &old, &new].map(byte_text);
    let args: Vec<&std::ffi::OsStr> = call.into_iter().chain(what.iter().map(String::as_str)).map(std::ffi::OsStr::new).collect();
    crate::fileactions::run("gdbus", &args).inspect_err(|e| log::warn!("a moved folder's icon stays behind: {e:#}")).is_ok()
}

/// The folder `from` was copied to `to` on another disk and is about to go: GNOME remembers each disk's folders in a database of its own,
/// so the icons are given again there, to `to` and the folders in it.
pub fn moved_across(from: &Path, to: &Path) {
    let Ok(from) = std::fs::canonicalize(from) else { return };
    let meta = from.parent().map(Meta::of).unwrap_or_default();
    if !meta.path_of(&from).is_some_and(|p| meta.any_in(&p)) {
        return;
    }
    let mut open = vec![PathBuf::new()];
    while let Some(inside) = open.pop() {
        let folder = from.join(&inside);
        if let Some((key, icon)) = meta.given(&folder) {
            let there = to.join(&inside);
            let args = ["set".as_ref(), "-t".as_ref(), "string".as_ref(), there.as_os_str(), key.as_ref(), icon.as_ref()];
            if let Err(e) = crate::fileactions::run("gio", &args) {
                // (a disk GNOME remembers nothing of: the next one would fail as well)
                log::warn!("a moved folder's icon stays behind: {e:#}");
                return;
            }
        }
        // (a link to a folder is not a folder here)
        let Ok(list) = std::fs::read_dir(&folder) else { continue };
        open.extend(list.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| inside.join(e.file_name())));
    }
}

/// Bytes as `gdbus` reads them: `b"/a\040b"`.
fn byte_text(bytes: &[u8]) -> String {
    let mut out = String::from("b\"");
    for &b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.') {
            out.push(b as char);
        } else {
            out.push_str(&format!("\\{b:03o}"));
        }
    }
    out.push('"');
    out
}

/// `path` as a place in `above` or `above` itself: what comes after it.
fn below<'a>(path: &'a [u8], above: &[u8]) -> Option<&'a [u8]> {
    if above == b"/" {
        return Some(path);
    }
    path.strip_prefix(above).filter(|rest| rest.is_empty() || rest[0] == b'/')
}

fn bytes(p: &Path) -> Option<Vec<u8>> {
    let f = std::fs::File::open(p).ok().filter(|f| f.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE))?;
    let mut out = Vec::new();
    f.take(MAX_FILE).read_to_end(&mut out).ok()?;
    Some(out)
}

/// The journal's changes, up to its end or to the first that does not read. Each is its length, a checksum, a time, what it does and
/// its texts, each closed by a zero, and the length once more. (Not summed up here: GVfs may be writing the last one.)
fn changes(journal: &[u8]) -> Vec<Change> {
    let mut out = Vec::new();
    if !journal.starts_with(b"\xda\x1ajour\x01") {
        return out;
    }
    let number = |at: usize| journal.get(at..at + 4).and_then(|b| b.try_into().ok()).map(|b| u32::from_be_bytes(b) as usize);
    let mut at = 20;
    for _ in 0..number(16).unwrap_or(0) {
        let Some(len) = number(at).filter(|&n| n >= 24) else { break };
        let Some(entry) = at.checked_add(len).and_then(|end| journal.get(at..end)) else { break };
        at += len;
        let mut texts = entry[17..len - 4].split(|&b| b == 0).map(<[u8]>::to_vec);
        let mut text = || texts.next().unwrap_or_default();
        let what = entry[16];
        let path = text();
        match what {
            0 | 2 => {
                let key = text();
                if key == ICON || key == ICON_NAME {
                    out.push(Change::Set(path, key == ICON_NAME, (what == 0).then(text)));
                }
            }
            3 => out.push(Change::Copy(path, text())),
            4 => out.push(Change::Remove(path)),
            // (1: a list of values)
            _ => {}
        }
    }
    out
}

/// The database a folder's icon is in and the folder its paths begin at: a disk mounted inside the home folder has its own.
fn database(dir: &Path, home: &Path, mounts: &[crate::mounts::Mount], uuid: impl Fn(&str) -> Option<String>) -> Option<(String, PathBuf)> {
    let mount = crate::mounts::holding(mounts, dir)?;
    if dir.starts_with(home) && home.starts_with(&mount.dir) {
        return Some(("home".into(), home.to_path_buf()));
    }
    match uuid(&mount.source) {
        Some(id) if mount.dir != Path::new("/") => Some((format!("uuid-{id}"), mount.dir.clone())),
        _ => Some(("root".into(), "/".into())),
    }
}

/// The disk's number as udev writes it, which is how GVfs names the file.
fn uuid_of(device: &str) -> Option<String> {
    let device = std::fs::canonicalize(device).ok().filter(|_| device.starts_with("/dev/"))?;
    let links = std::fs::read_dir("/dev/disk/by-uuid").ok()?;
    links.flatten().find(|e| std::fs::canonicalize(e.path()).is_ok_and(|to| to == device)).map(|e| e.file_name().to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by GVfs 1.54: `/pdft/t1` has the icon `file:///usr/share/pixmaps/x.png`, and another value.
    const TREE: &str = "da1a6d657461010000000000c369725f0000005000000020000000006b2e7323000000020000002c00000038637573746f6d2d69636f6e006e617574696c75732d69636f6e2d706f736974696f6e000000000060000000640000009c418ab8072f000000000000010000007800000080000000b0000000007064667400000000000000010000009400000098000000b40000000174310000000000000000000100000001000000a836382c3135300000000000000000000100000000000000c066696c653a2f2f2f7573722f73686172652f7069786d6170732f782e706e6700";

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
    }

    /// A journal as GVfs writes it (its checksums, which are not looked at, are 0).
    fn journal(entries: &[(u8, &[&str])]) -> Vec<u8> {
        let mut out = b"\xda\x1ajour\x01\0\xc3\x69\x72\x5f\0\0\x80\0".to_vec();
        out.extend((entries.len() as u32).to_be_bytes());
        for (what, texts) in entries {
            let mut body = vec![0u8; 12];
            body.push(*what);
            for t in *texts {
                body.extend(t.as_bytes());
                body.push(0);
            }
            body.resize(body.len().next_multiple_of(4), 0);
            let len = (body.len() as u32 + 8).to_be_bytes();
            out.extend(len);
            out.extend(body);
            out.extend(len);
        }
        out.resize(32768, 0);
        out
    }

    fn meta(entries: &[(u8, &[&str])]) -> Meta {
        Meta::new("/home/me".into(), hex(TREE), journal(entries))
    }

    #[test]
    fn an_icon_in_the_database_is_found() {
        let m = meta(&[]);
        assert_eq!(m.icon(Path::new("/home/me/pdft/t1")).as_deref(), Some("file:///usr/share/pixmaps/x.png"));
        assert_eq!(m.given(Path::new("/home/me/pdft/t1")).unwrap().0, "metadata::custom-icon");
        for p in ["/home/me/pdft", "/home/me", "/home/me/pdft/t2", "/home/me/pdft/t1/in", "/etc"] {
            assert_eq!(m.icon(Path::new(p)), None, "{p}");
        }
    }

    #[test]
    fn the_journal_is_newer_than_the_database() {
        let t1 = Path::new("/home/me/pdft/t1");
        assert_eq!(meta(&[(0, &["/pdft/t1", "custom-icon", "file:///b.png"])]).icon(t1).as_deref(), Some("file:///b.png"));
        assert_eq!(meta(&[(2, &["/pdft/t1", "custom-icon"])]).icon(t1), None);
        assert_eq!(meta(&[(0, &["/pdft/t1", "other", "x"])]).icon(t1).as_deref(), Some("file:///usr/share/pixmaps/x.png"));
        assert_eq!(meta(&[(0, &["/pdft/n", "custom-icon-name", "folder-red"])]).icon(Path::new("/home/me/pdft/n")).as_deref(), Some("folder-red"));
    }

    /// A folder moved in GNOME's Files is a copy and a removal.
    #[test]
    fn the_icon_goes_along_when_the_folder_is_moved() {
        let m = meta(&[(3, &["/new", "/pdft"]), (4, &["/pdft"]), (0, &["/custom-icon", "x", "y"])]);
        assert_eq!(m.icon(Path::new("/home/me/new/t1")).as_deref(), Some("file:///usr/share/pixmaps/x.png"));
        assert_eq!(m.icon(Path::new("/home/me/pdft/t1")), None);
        assert_eq!(m.icon(Path::new("/home/me/newer/t1")), None);
        // a copy onto itself has an end
        let mut round: Vec<(u8, &[&str])> = vec![(3, &["/a", "/a/a"]); 50];
        round.push((0, &["/z", "custom-icon", "q"]));
        assert_eq!(meta(&round).icon(Path::new("/home/me/a")), None);
    }

    #[test]
    fn a_folder_with_an_icon_inside_is_told_from_one_without() {
        let m = meta(&[(0, &["/n/deep", "custom-icon", "x"]), (2, &["/away", "custom-icon"]), (3, &["/copy", "/n"])]);
        for p in ["/", "/pdft", "/pdft/t1", "/n", "/n/deep", "/copy", "/copy/deep"] {
            assert!(m.any_in(p.as_bytes()), "{p}");
        }
        for p in ["/pdft/t2", "/pdft/t1/in", "/n/deep/er", "/away", "/nn"] {
            assert!(!m.any_in(p.as_bytes()), "{p}");
        }
        assert_eq!(byte_text("/ก a\"".as_bytes()), r#"b"/\340\270\201\040a\042""#);
    }

    #[test]
    fn a_folder_that_was_only_moved_keeps_its_icon() {
        let before = meta(&[]);
        let icon = before.icon(Path::new("/home/me/pdft/t1"));
        assert!(icon.is_some());
        let m = meta(&[(3, &["/away/t1", "/pdft/t1"]), (4, &["/pdft/t1"])]);
        assert_eq!(m.icon(Path::new("/home/me/away/t1")), icon);
        assert_eq!(m.icon(Path::new("/home/me/pdft/t1")), None);
        assert!(m.any_in(b"/away"));
    }

    #[test]
    fn a_broken_database_has_no_icons_and_does_not_panic() {
        let (whole, log) = (hex(TREE), journal(&[(0, &["/a", "custom-icon", "b"]), (3, &["/c", "/a"])]));
        let ask = |t: Vec<u8>, j: Vec<u8>| {
            let m = Meta::new("/".into(), t, j);
            for p in ["/", "/a", "/c", "/pdft/t1"] {
                let _ = m.icon(Path::new(p));
                let _ = m.any_in(p.as_bytes());
            }
        };
        for n in 0..whole.len() {
            ask(whole[..n].to_vec(), Vec::new());
            for b in [0, 1, 0x7f, 0xff] {
                let mut t = whole.clone();
                t[n] = b;
                ask(t, Vec::new());
            }
        }
        for n in 0..120 {
            ask(Vec::new(), log[..n].to_vec());
            for b in [0, 1, 0x7f, 0xff] {
                let mut j = log.clone();
                j[n] = b;
                ask(Vec::new(), j);
            }
        }
    }

    #[test]
    fn each_disk_has_its_own_database() {
        let mount = |dir: &str, source: &str| crate::mounts::Mount { dir: dir.into(), fs: "ext4".into(), source: source.into() };
        let mounts = [mount("/", "/dev/a"), mount("/home/me/disk", "/dev/b"), mount("/mnt/c", "/dev/c"), mount("/dev/shm", "tmpfs")];
        let of = |d: &str| database(Path::new(d), Path::new("/home/me"), &mounts, |s| s.strip_prefix("/dev/").map(str::to_string)).unwrap();
        assert_eq!(of("/home/me/x"), ("home".into(), "/home/me".into()));
        assert_eq!(of("/home/me/disk/x"), ("uuid-b".into(), "/home/me/disk".into()));
        assert_eq!(of("/mnt/c"), ("uuid-c".into(), "/mnt/c".into()));
        assert_eq!(of("/usr"), ("root".into(), "/".into()));
        assert_eq!(of("/dev/shm/q"), ("root".into(), "/".into()));
        // a home on a disk of its own is still "home"
        let own = [mount("/", "/dev/a"), mount("/home", "/dev/h")];
        assert_eq!(database(Path::new("/home/me/x"), Path::new("/home/me"), &own, |_| Some("h".into())).unwrap().0, "home");
    }

    /// GVfs may be writing, and a disk may be failing.
    #[test]
    fn fuzz_a_changed_database_or_journal() {
        let log = journal(&[(3, &["/new", "/pdft"]), (4, &["/pdft"]), (0, &["/a/b", "custom-icon-name", "folder-red"]), (2, &["/pdft/t1", "custom-icon"])]);
        let ask = |m: Meta| {
            for p in ["/home/me", "/home/me/pdft/t1", "/home/me/new/t1", "/home/me/a/b"].map(Path::new) {
                if m.icon(p).is_some() {
                    assert!(m.any_in(&m.path_of(p).unwrap()), "{p:?} has an icon, and is told to have none");
                }
                m.any_in(b"/");
            }
        };
        crate::fuzz::changed(&[&hex(TREE)], 5000, |b| ask(Meta::new("/home/me".into(), b.to_vec(), log.clone())));
        crate::fuzz::changed(&[&log[..200]], 5000, |b| ask(Meta::new("/home/me".into(), hex(TREE), b.to_vec())));
    }

    /// Places in the file that are used again and again: a file of a few megabytes would be read for hours.
    #[test]
    fn a_database_that_points_in_circles_is_soon_done() {
        let word = |out: &mut Vec<u8>, n: usize| out.extend((n as u32).to_be_bytes());
        // 100,000 folders in the root, all with the same 100,000 values, none of them an icon
        let n = 100_000;
        let (keys, root, inside) = (36, 60, 76);
        let values = inside + 4 + n * 16;
        let mut t = b"\xda\x1ameta\x01\0\0\0\0\0".to_vec();
        [0, root, keys].iter().for_each(|&v| word(&mut t, v));
        t.resize(keys, 0);
        [1, keys + 8].iter().for_each(|&v| word(&mut t, v));
        t.extend(b"custom-icon\0\0\0\0\0");
        assert_eq!(t.len(), root);
        [keys + 19, inside, 0, 0].iter().for_each(|&v| word(&mut t, v));
        word(&mut t, n);
        (0..n).for_each(|_| [keys + 19, 0, values, 0].iter().for_each(|&v| word(&mut t, v)));
        word(&mut t, n);
        (0..n).for_each(|_| [7, 0].iter().for_each(|&v| word(&mut t, v)));
        let began = std::time::Instant::now();
        assert!(!Meta::new("/".into(), t, Vec::new()).any_in(b"/"));
        // 200,000 keys, all the same long text
        let mut t = b"\xda\x1ameta\x01\0\0\0\0\0".to_vec();
        [0, 24, 24, n * 2].iter().for_each(|&v| word(&mut t, v));
        (0..n * 2).for_each(|_| word(&mut t, 28 + n * 8));
        t.resize(t.len() + (1 << 20), b'x');
        t.extend(ICON);
        assert_eq!(Meta::new("/".into(), t, Vec::new()).icon(Path::new("/")), None);
        assert!(began.elapsed() < std::time::Duration::from_secs(2), "{:?}", began.elapsed());
    }
}
