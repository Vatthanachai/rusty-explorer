//! The trash, as the freedesktop.org Trash specification (1.0) says it, so that what is deleted here is in the desktop's own trash and
//! the other way round: the names are rf-win's `recycle`.
//!
//! A trash is a folder with the items in `files` and, beside them in `info`, one `<name>.trashinfo` for each that says where it came
//! from and when. The user's own (`~/.local/share/Trash`) takes what is on the drive of the home folder; every other drive has one at
//! its top (`.Trash/<user>` when the administrator made that folder, else `.Trash-<user>`), so that deleting is always a rename.
//!
//! Two rules of ours: an item that can't go to a trash stays where it is (never deleted for good, never copied to another drive), and
//! a restore never replaces anything. A drive's trash comes with the drive, perhaps from a stranger: where it says an item came from is
//! believed only inside that drive.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::{self, Error, ErrorKind, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::copy_os::{path_from, path_text, rename_no_replace, volume};
use crate::fileops::{Job, Tracker, not_done};
use crate::sta::HWND;
use crate::tr::tr;

/// One item in the trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecycleItem {
    /// The name it had.
    pub name: String,
    /// Folder the item was deleted from; empty when its trash does not say (or says one it may not).
    pub original_location: String,
    /// Deletion time, Unix milliseconds (UTC); 0 when unknown.
    pub deleted_ms: i64,
    pub size: u64,
    /// Where it is now, inside `files`; also the key used by [`restore`].
    pub parsing_path: String,
    pub is_dir: bool,
}

/// What [`restore_moved`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Restored {
    /// Put back where they were deleted from.
    pub done: usize,
    /// No longer in the trash (emptied, restored, or deleted for good meanwhile).
    pub gone: usize,
    /// Their old place is taken: left in the trash for [`restore`], which gives them another name (original, item in the trash).
    pub taken: Vec<(PathBuf, PathBuf)>,
}

/// A trash folder.
#[derive(Clone, Debug)]
struct Trash {
    dir: PathBuf,
    /// The top of the drive it is for, from which its paths are told; `None`: the user's own, with full paths.
    top: Option<PathBuf>,
}

fn me() -> u32 {
    rustix::process::geteuid().as_raw()
}

fn home_trash() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("Trash"))
}

/// Whether `dir` is a real folder (no link) of this user: another user's, or a link put there by one, would hand them what is deleted.
fn mine(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.uid() == me())
}

/// Makes `dir` for this user alone, or takes the one there when it is theirs.
fn ensure(dir: &Path) -> io::Result<()> {
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    if mine(dir) { Ok(()) } else { Err(ErrorKind::PermissionDenied.into()) }
}

/// The administrator's `.Trash` of a drive, good only as a real folder with the sticky bit (where no user can touch another's).
fn shared_trash(top: &Path) -> Option<PathBuf> {
    let dir = top.join(".Trash");
    let m = std::fs::symlink_metadata(&dir).ok()?;
    (m.is_dir() && m.mode() & 0o1000 != 0).then(|| dir.join(me().to_string()))
}

/// Where `real` (its folder's links already followed) belongs: the candidates, the best first. Nothing is made.
fn places(real: &Path, home: Option<&Path>) -> io::Result<Vec<Trash>> {
    let parent = real.parent().ok_or(ErrorKind::InvalidInput)?;
    let vol = volume(parent).ok_or(ErrorKind::NotFound)?;
    let mut out = Vec::new();
    // (the home trash may not be made yet: the drive of the folder it will be in)
    if let Some(h) = home.filter(|h| h.ancestors().find_map(|a| volume(&a.canonicalize().ok()?)) == Some(vol)) {
        out.push(Trash { dir: h.to_path_buf(), top: None });
    }
    let top = parent.ancestors().take_while(|a| volume(a) == Some(vol)).last().unwrap_or(parent).to_path_buf();
    if let Some(dir) = shared_trash(&top) {
        out.push(Trash { dir, top: Some(top.clone()) });
    }
    out.push(Trash { dir: top.join(format!(".Trash-{}", me())), top: Some(top) });
    Ok(out)
}

/// `p` with the links of its folder followed, but not `p` itself: a link goes to the trash as the link.
fn real(p: &Path) -> io::Result<PathBuf> {
    let (dir, name) = (p.parent().ok_or(ErrorKind::InvalidInput)?, p.file_name().ok_or(ErrorKind::InvalidInput)?);
    Ok(dir.canonicalize()?.join(name))
}

/// Puts what it can of `paths` in the trash and returns the rest, whose reasons are in `tracker.failures`. Each item done is added to
/// `tracker.results` as (original, where it is in the trash).
pub(crate) fn put(paths: &[PathBuf], tracker: &Tracker) -> Vec<PathBuf> {
    put_with(paths, tracker, home_trash().as_deref())
}

fn put_with(paths: &[PathBuf], tracker: &Tracker, home: Option<&Path>) -> Vec<PathBuf> {
    let mut rest = Vec::new();
    let now = stamp(rf_core::localtime::now_ms());
    for (i, p) in paths.iter().enumerate() {
        if tracker.cancel.load(Ordering::Relaxed) {
            rest.extend_from_slice(&paths[i..]);
            break;
        }
        (tracker.on_progress)(paths.len() as u32, i as u32, p.file_name().map(|n| n.to_string_lossy().into_owned()));
        match put_one(p, &now, home) {
            Ok(at) => tracker.results.lock().unwrap().push((p.clone(), at)),
            Err(e) => {
                log::info!("trash: {} ({e})", p.display());
                tracker.failures.lock().unwrap().push((e, Some(p.clone())));
                rest.push(p.clone());
            }
        }
    }
    (tracker.on_progress)(paths.len() as u32, (paths.len() - rest.len()) as u32, None);
    rest
}

fn put_one(p: &Path, now: &str, home: Option<&Path>) -> io::Result<PathBuf> {
    let real = real(p)?;
    std::fs::symlink_metadata(&real)?;
    if in_bin(&real) || home.is_some_and(|h| real.starts_with(h)) {
        return Err(Error::other(tr("This item is in the Recycle Bin already")));
    }
    let mut why = Error::from(ErrorKind::PermissionDenied);
    for t in places(&real, home)? {
        // (a folder that holds the trash)
        if t.dir.starts_with(&real) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let ready = || -> io::Result<()> {
            if t.top.is_none() {
                std::fs::create_dir_all(t.dir.parent().unwrap_or(&t.dir))?;
            }
            ensure(&t.dir)?;
            ensure(&t.dir.join("files"))?;
            ensure(&t.dir.join("info"))
        };
        match ready().and_then(|()| put_in(&t, &real, now)) {
            Ok(at) => return Ok(at),
            // (the home trash on a second mount of the drive, say: the drive's own trash may still take it)
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// The item's record first, whose name nobody else can take then, and the item after it; when that fails the record goes again.
fn put_in(t: &Trash, real: &Path, now: &str) -> io::Result<PathBuf> {
    let from = match &t.top {
        Some(top) => real.strip_prefix(top).map_err(|_| ErrorKind::InvalidInput)?,
        None => real,
    };
    let record = format!("[Trash Info]\nPath={}\nDeletionDate={now}\n", path_text(from));
    let name = real.file_name().ok_or(ErrorKind::InvalidInput)?.to_string_lossy().into_owned();
    for n in 1u32.. {
        let name = numbered(&name, n);
        let (item, info) = (t.dir.join("files").join(&name), info_of(&t.dir, OsStr::new(&name)));
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&info) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            r => r?,
        };
        match f.write_all(record.as_bytes()).and_then(|()| rename_no_replace(real, &item)) {
            Ok(()) => return Ok(item),
            Err(e) => {
                let _ = std::fs::remove_file(&info);
                // (an item without a record is in the way: the next name)
                if e.kind() != ErrorKind::AlreadyExists {
                    return Err(e);
                }
            }
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// The `n`th name for `name` in a trash: "a.txt", "a.2.txt", … Short enough for ".trashinfo" to fit behind it (255 bytes in all).
fn numbered(name: &str, n: u32) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i <= 20 => name.split_at(i),
        _ => (name, ""),
    };
    let mut end = stem.len().min(200);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let stem = &stem[..end];
    if n == 1 { format!("{stem}{ext}") } else { format!("{stem}.{n}{ext}") }
}

fn info_of(trash: &Path, name: &OsStr) -> PathBuf {
    let mut n = name.to_os_string();
    n.push(".trashinfo");
    trash.join("info").join(n)
}

/// Whether no trash will take `p`. Makes nothing.
pub(crate) fn refuses(p: &Path) -> bool {
    let can = |t: &Trash| {
        let at = if t.dir.exists() { mine(&t.dir).then_some(t.dir.as_path()) } else { t.dir.ancestors().find(|a| a.exists()) };
        at.is_some_and(|d| rustix::fs::access(d, rustix::fs::Access::WRITE_OK).is_ok())
    };
    !real(p).and_then(|r| places(&r, home_trash().as_deref())).is_ok_and(|all| all.iter().any(can))
}

/// Every trash of this user there is now.
fn trashes() -> Vec<Trash> {
    let home = home_trash().filter(|d| mine(d)).map(|dir| Trash { dir, top: None });
    let mut out: Vec<Trash> = home.into_iter().collect();
    // (looking into a folder of automount would mount it)
    let all = crate::mounts::mounts().into_iter().filter(|m| m.fs != "autofs");
    let (far, near): (Vec<_>, Vec<_>) = all.partition(|m| crate::mounts::is_network_fs(&m.fs));
    for m in near {
        out.extend(on_drive(&m.dir));
    }
    // (a server that does not answer keeps whoever asks waiting, for minutes: each is asked on a thread of its own)
    let (tx, rx) = std::sync::mpsc::channel();
    let mut asked = 0;
    for m in far {
        let tx = tx.clone();
        asked += usize::from(std::thread::Builder::new().name("rf-trash".into()).spawn(move || tx.send(on_drive(&m.dir))).is_ok());
    }
    let until = Instant::now() + Duration::from_secs(1);
    for _ in 0..asked {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(found) => out.extend(found),
            Err(_) => {
                log::warn!("trash: a network drive did not answer; its trash is left out");
                break;
            }
        }
    }
    // (a drive mounted twice has one trash)
    let mut seen = std::collections::HashSet::new();
    out.retain(|t| std::fs::symlink_metadata(&t.dir).is_ok_and(|m| seen.insert((m.dev(), m.ino()))));
    out
}

fn on_drive(top: &Path) -> Vec<Trash> {
    shared_trash(top)
        .into_iter()
        .chain([top.join(format!(".Trash-{}", me()))])
        .filter(|d| mine(d))
        .map(|dir| Trash { dir, top: Some(top.to_path_buf()) })
        .collect()
}

/// An item in a trash.
#[derive(Clone, Debug)]
struct Found {
    trash: Trash,
    name: OsString,
}

impl Found {
    fn path(&self) -> PathBuf {
        self.trash.dir.join("files").join(&self.name)
    }

    /// Where it came from, as far as it may be believed, and when it was deleted.
    fn record(&self) -> (io::Result<PathBuf>, i64) {
        let mut text = String::new();
        // (a path has at most 4096 bytes, three letters each: anything longer is no record)
        let read = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags((rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOFOLLOW).bits() as i32)
            .open(info_of(&self.trash.dir, &self.name))
            .and_then(|f| f.take(64 << 10).read_to_string(&mut text));
        if let Err(e) = read {
            return (Err(e), 0);
        }
        let (path, deleted) = parse(&text);
        (path.ok_or_else(|| ErrorKind::InvalidData.into()).and_then(|p| allowed(&p, self.trash.top.as_deref())), deleted)
    }
}

/// `Path` and the deletion time of a record.
fn parse(text: &str) -> (Option<PathBuf>, i64) {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("[Trash Info]") {
        return (None, 0);
    }
    let (mut path, mut date) = (None, None);
    // (the first of each counts, and another group's are not ours)
    for l in lines.take_while(|l| !l.starts_with('[')) {
        match l.split_once('=') {
            Some(("Path", v)) if path.is_none() => path = Some(path_from(v)),
            Some(("DeletionDate", v)) if date.is_none() => date = Some(millis(v.trim())),
            _ => {}
        }
    }
    (path, date.flatten().unwrap_or(0))
}

/// The full path a record may name: in the user's own trash a full one, in a drive's trash one inside the drive.
fn allowed(path: &Path, top: Option<&Path>) -> io::Result<PathBuf> {
    let plain = path.components().all(|c| matches!(c, Component::Normal(_) | Component::RootDir)) && path.file_name().is_some();
    match top {
        None if plain && path.is_absolute() => Ok(path.to_path_buf()),
        Some(top) if plain && !path.is_absolute() => Ok(top.join(path)),
        _ => Err(ErrorKind::InvalidData.into()),
    }
}

/// Everything in `all`.
fn found(all: &[Trash]) -> Vec<Found> {
    let mut out = Vec::new();
    for t in all {
        let Ok(rd) = std::fs::read_dir(t.dir.join("files")) else { continue };
        out.extend(rd.flatten().map(|e| Found { trash: t.clone(), name: e.file_name() }));
    }
    out
}

/// [`found`] by the path the app knows each by. Two names that are not UTF-8 can look the same as text: both are kept, and whoever
/// means one of them is refused ([`the_one`]).
fn by_key(all: &[Trash]) -> HashMap<String, Vec<Found>> {
    let mut map: HashMap<String, Vec<Found>> = HashMap::new();
    for f in found(all) {
        map.entry(f.path().to_string_lossy().into_owned()).or_default().push(f);
    }
    map
}

/// The one item `key` means.
fn the_one<'a>(map: &'a HashMap<String, Vec<Found>>, key: &str) -> io::Result<&'a Found> {
    match map.get(key).map(Vec::as_slice) {
        Some([one]) => Ok(one),
        Some(_) => Err(ErrorKind::InvalidFilename.into()),
        None => Err(ErrorKind::NotFound.into()),
    }
}

fn size_of(p: &Path, m: &std::fs::Metadata) -> u64 {
    if !m.is_dir() {
        return m.len();
    }
    let mut total = 0;
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

/// Lists everything in the trashes of all drives.
pub fn list() -> anyhow::Result<Vec<RecycleItem>> {
    Ok(list_of(&trashes()))
}

fn list_of(all: &[Trash]) -> Vec<RecycleItem> {
    let item = |f: Found| {
        let at = f.path();
        let m = std::fs::symlink_metadata(&at).ok()?;
        let (from, deleted_ms) = f.record();
        let from = from.ok();
        let name = from.as_ref().and_then(|p| p.file_name()).unwrap_or(&f.name).to_string_lossy().into_owned();
        let original_location = from.as_ref().and_then(|p| p.parent()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        Some(RecycleItem { name, original_location, deleted_ms, size: size_of(&at, &m), parsing_path: at.to_string_lossy().into_owned(), is_dir: m.is_dir() })
    };
    found(all).into_iter().filter_map(item).collect()
}

/// `(item_count, total_bytes)` across all drives. The bytes are 0: they would need a walk of every folder in the trash, and those who
/// ask (the trash's icon, again and again) want to know whether there is anything.
pub fn info() -> anyhow::Result<(u64, u64)> {
    Ok((found(&trashes()).len() as u64, 0))
}

/// Puts `items` back where they were deleted from. Where the old name is taken meanwhile the item gets one of its own beside it
/// ("a (2).txt"): nothing is replaced, and nobody is asked. What can't be put back stays in the trash and is said.
pub fn restore(items: &[RecycleItem]) -> anyhow::Result<()> {
    restore_from(items, &trashes())
}

/// A tracker that only collects failures.
fn quiet() -> Tracker {
    Tracker::new(Box::new(|_, _, _| {}), Arc::new(AtomicBool::new(false)))
}

fn restore_from(items: &[RecycleItem], all: &[Trash]) -> anyhow::Result<()> {
    let map = by_key(all);
    let t = quiet();
    let mut left = 0;
    for it in items {
        if let Err(e) = the_one(&map, &it.parsing_path).and_then(restore_one) {
            left += 1;
            t.failures.lock().unwrap().push((e, Some(PathBuf::from(&it.name))));
        }
    }
    if left == 0 { Ok(()) } else { Err(not_done(Job::Restore, left, &t)) }
}

fn restore_one(f: &Found) -> io::Result<()> {
    let to = f.record().0?;
    let dir = to.parent().ok_or(ErrorKind::InvalidData)?;
    if let Some(top) = &f.trash.top {
        // (a link on the drive may lead out of it: the folder that is there now is looked at, before any is made)
        let there = dir.ancestors().find_map(|a| a.canonicalize().ok()).ok_or(ErrorKind::NotFound)?;
        if !there.starts_with(top.canonicalize()?) {
            return Err(ErrorKind::InvalidData.into());
        }
    }
    std::fs::create_dir_all(dir)?;
    put_at(f, &to)
}

/// Takes an item out of the trash to `to`, or to a name beside it when that is taken ("a (2).txt").
fn put_at(f: &Found, to: &Path) -> io::Result<()> {
    match move_beside(&f.path(), to) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => carry(f, to)?,
        r => r?,
    }
    forget(f);
    Ok(())
}

/// Renames `at` to `to`, or to the first free name beside it.
fn move_beside(at: &Path, to: &Path) -> io::Result<()> {
    let dir = to.parent().ok_or(ErrorKind::InvalidData)?;
    let is_dir = std::fs::symlink_metadata(at)?.is_dir();
    let name = to.file_name().ok_or(ErrorKind::InvalidData)?.to_string_lossy().into_owned();
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => name.split_at(i),
        _ => (name.as_str(), ""),
    };
    for n in 1u32.. {
        let to = if n == 1 { to.to_path_buf() } else { dir.join(format!("{stem} ({n}){ext}")) };
        match rename_no_replace(at, &to) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            r => return r,
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// [`put_at`] for a folder on another drive: the copy engine moves the item into a folder of its own there, and it gets its name then
/// (the system says "another drive" before it says that a name is taken). So it is never seen half there under its name.
fn carry(f: &Found, to: &Path) -> io::Result<()> {
    let dir = to.parent().ok_or(ErrorKind::InvalidData)?;
    let stage = dir.join(format!(".rusty-explorer-{}-{}", std::process::id(), rf_core::localtime::now_ms()));
    std::fs::create_dir(&stage)?;
    let moved = crate::fileops::transfer(crate::fileops::Transfer::Move, &[f.path()], &stage).map_err(Error::other);
    let named = moved.and_then(|_| move_beside(&stage.join(&f.name), to));
    // (only when it is empty: what did arrive of a move that stopped halfway is kept)
    let _ = std::fs::remove_dir(&stage);
    named
}

/// Takes the record of an item away once the item itself is.
fn forget(f: &Found) {
    if std::fs::symlink_metadata(f.path()).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
        let _ = std::fs::remove_file(info_of(&f.trash.dir, &f.name));
    }
}

/// Puts `items` on the clipboard as cut files: a paste in this app takes them out of the trash into that folder, under their own names
/// ([`drop_into`]); another file manager moves them under the names they have in the trash.
pub fn cut(items: &[RecycleItem]) -> anyhow::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let all = trashes();
    let map = by_key(&all);
    let paths: io::Result<Vec<PathBuf>> = items.iter().map(|i| the_one(&map, &i.parsing_path).map(Found::path)).collect();
    crate::clipboard::set_files(HWND::default(), &paths?, crate::fileops::Transfer::Move)
}

/// Drags items of the trash out of the app: a move only. `keys` are their `parsing_path`s.
pub fn drag_out(_owner: HWND, _ui_thread: u32, keys: &[String]) -> anyhow::Result<crate::dnd::DropEffect> {
    let all = trashes();
    let map = by_key(&all);
    let found: io::Result<Vec<&Found>> = keys.iter().map(|k| the_one(&map, k)).collect();
    let found = found?;
    let paths: Vec<PathBuf> = found.iter().map(|f| f.path()).collect();
    let effect = crate::dnd::drag(&paths, crate::dnd::MOVE)?;
    // (another program moved the files and knows nothing of their records)
    found.iter().for_each(|f| forget(f));
    Ok(effect)
}

/// Takes items of the trash (their places in it) out into `dir`, under the names they had. Nothing there is replaced.
pub fn drop_into(_owner: HWND, dir: &Path, bin_paths: &[PathBuf]) -> anyhow::Result<()> {
    drop_from(dir, bin_paths, &trashes())
}

fn drop_from(dir: &Path, bin_paths: &[PathBuf], all: &[Trash]) -> anyhow::Result<()> {
    let map = by_key(all);
    let t = quiet();
    let mut left = 0;
    for p in bin_paths {
        let put = the_one(&map, &p.to_string_lossy()).and_then(|f| {
            let had = f.record().0.ok();
            put_at(f, &dir.join(had.as_deref().and_then(Path::file_name).unwrap_or(&f.name)))
        });
        if let Err(e) = put {
            left += 1;
            t.failures.lock().unwrap().push((e, Some(p.clone())));
        }
    }
    if left == 0 { Ok(()) } else { Err(not_done(Job::Restore, left, &t)) }
}

/// Puts items the app itself deleted back where they were. `pairs` are (original path, path in the trash), as the delete recorded them.
/// Checked between items, `cancel` stops it.
pub fn restore_moved(pairs: &[(PathBuf, PathBuf)], cancel: &dyn Fn() -> bool) -> Restored {
    let mut out = Restored::default();
    for (orig, bin) in pairs {
        if cancel() {
            break;
        }
        if std::fs::symlink_metadata(bin).is_err() {
            out.gone += 1;
            continue;
        }
        if let Some(dir) = orig.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match rename_no_replace(bin, orig) {
            Ok(()) => {
                out.done += 1;
                if let (Some(trash), Some(name)) = (bin.parent().and_then(Path::parent), bin.file_name()) {
                    let _ = std::fs::remove_file(info_of(trash, name));
                }
            }
            Err(e) => {
                log::warn!("restore {}: {e}", orig.display());
                out.taken.push((orig.clone(), bin.clone()));
            }
        }
    }
    out
}

/// Whether `path` lies inside a trash. Looks at the path alone.
pub fn in_bin(path: &Path) -> bool {
    let of_a_drive = |c: Component| {
        let n = c.as_os_str().to_string_lossy();
        n == ".Trash" || n.strip_prefix(".Trash-").is_some_and(|u| !u.is_empty() && u.bytes().all(|b| b.is_ascii_digit()))
    };
    home_trash().is_some_and(|h| path.starts_with(h)) || path.components().any(of_a_drive)
}

/// Deletes an item of the trash for good, then its record.
fn erase(f: &Found) -> io::Result<()> {
    let at = f.path();
    if std::fs::symlink_metadata(&at)?.is_dir() {
        if std::fs::remove_dir_all(&at).is_err() {
            // (folders nothing may be deleted from, as Go's module store has: opened for the user first)
            open_up(&at);
            std::fs::remove_dir_all(&at)?;
        }
    } else {
        std::fs::remove_file(&at)?;
    }
    let _ = std::fs::remove_file(info_of(&f.trash.dir, &f.name));
    Ok(())
}

fn open_up(dir: &Path) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(m) = std::fs::symlink_metadata(&d)
            && m.is_dir()
            && m.mode() & 0o700 != 0o700
        {
            let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(m.mode() & 0o777 | 0o700));
        }
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            // (the entry's own type: a link to a folder is none)
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(e.path());
            }
        }
    }
}

/// Deletes exactly the items whose keys are given, for good.
pub fn delete_by_keys(keys: &[String]) -> anyhow::Result<()> {
    anyhow::ensure!(!keys.is_empty(), "no items to delete");
    delete_from(keys, &trashes())
}

fn delete_from(keys: &[String], all: &[Trash]) -> anyhow::Result<()> {
    let map = by_key(all);
    erase_all(keys.iter().map(|k| (PathBuf::from(k), the_one(&map, k).cloned())))
}

fn erase_all(items: impl Iterator<Item = (PathBuf, io::Result<Found>)>) -> anyhow::Result<()> {
    let t = quiet();
    let mut left = 0;
    for (name, f) in items {
        if let Err(e) = f.and_then(|f| erase(&f)) {
            left += 1;
            t.failures.lock().unwrap().push((e, Some(name)));
        }
    }
    if left == 0 { Ok(()) } else { Err(not_done(Job::Delete, left, &t)) }
}

/// [`rf_core::recycle_bin::BinBackend`] on the real trash.
pub struct ShellBin;

impl rf_core::recycle_bin::BinBackend for ShellBin {
    fn list_keys(&self) -> anyhow::Result<Vec<String>> {
        Ok(found(&trashes()).iter().map(|f| f.path().to_string_lossy().into_owned()).collect())
    }
    fn delete_keys(&self, keys: &[String]) -> anyhow::Result<()> {
        delete_by_keys(keys)
    }
}

/// Empties the trash of every drive. On Windows `confirm` has the system ask first; nothing here can ask, so it is refused: the app asks
/// and then calls with `false`.
pub fn empty(confirm: bool) -> anyhow::Result<()> {
    anyhow::ensure!(!confirm, "emptying the trash was not confirmed");
    empty_of(&trashes())
}

fn empty_of(all: &[Trash]) -> anyhow::Result<()> {
    erase_all(found(all).into_iter().map(|f| (f.path(), Ok(f))))
}

/// `ms` as the records write it: local time, to the second.
fn stamp(ms: i64) -> String {
    let Some(t) = rf_core::localtime::local(ms) else { return "1970-01-01T00:00:00".into() };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", t.year(), t.month(), t.day(), t.hour(), t.minute(), t.second())
}

/// The time [`stamp`] wrote, in milliseconds since 1970 (UTC).
fn millis(s: &str) -> Option<i64> {
    let (date, time) = s.split_once('T')?;
    let numbers = |s: &str, sep: char| -> Option<[i64; 3]> { s.split(sep).map(|n| n.parse().ok()).collect::<Option<Vec<i64>>>()?.try_into().ok() };
    let ([y, m, d], [h, min, s]) = (numbers(date, '-')?, numbers(time, ':')?);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(0..24).contains(&h) || !(0..60).contains(&min) || !(0..=60).contains(&s) {
        return None;
    }
    // days since 1970 (the year counted from March, so that a leap day is its last)
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d - 1 - 719_468;
    let local = (((days * 24 + h) * 60 + min) * 60 + s) * 1000;
    // (the offset is told by the UTC time, which is what is looked for: the second look is right on either side of a change of it)
    let offset = |ms| rf_core::localtime::offset_seconds(ms).map(|s| i64::from(s) * 1000);
    let utc = local - offset(local)?;
    Some(local - offset(utc)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-trash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    #[test]
    fn an_item_goes_to_the_trash_is_listed_and_comes_back() {
        let d = place("round");
        let home = d.join("share/Trash");
        let a = d.join("ก ข%\n.txt");
        std::fs::write(&a, b"abc").unwrap();
        let t = quiet();
        assert!(put_with(&[a.clone()], &t, Some(&home)).is_empty(), "{:?}", t.failures);
        assert!(!a.exists());
        let all = [Trash { dir: home.clone(), top: None }];
        let items = list_of(&all);
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].name.as_str(), items[0].size, items[0].is_dir), ("ก ข%\n.txt", 3, false));
        assert_eq!(items[0].original_location, d.to_string_lossy());
        assert!((rf_core::localtime::now_ms() - items[0].deleted_ms).abs() < 60_000, "{}", items[0].deleted_ms);
        assert_eq!(std::fs::metadata(&home).unwrap().mode() & 0o777, 0o700, "nobody else reads the trash");
        // the place is taken meanwhile: both are there afterwards
        std::fs::write(&a, b"new").unwrap();
        restore_from(&items, &all).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"new");
        assert_eq!(std::fs::read(d.join("ก ข%\n (2).txt")).unwrap(), b"abc");
        assert_eq!(std::fs::read_dir(home.join("info")).unwrap().count(), 0, "the record goes with the item");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_item_is_taken_out_into_another_folder_under_its_own_name() {
        let d = place("out");
        let home = d.join("Trash");
        let all = [Trash { dir: home.clone(), top: None }];
        // two of one name: the second has another one in the trash
        for text in ["1", "2"] {
            std::fs::write(d.join("a.txt"), text).unwrap();
            assert!(put_with(&[d.join("a.txt")], &quiet(), Some(&home)).is_empty());
        }
        let bin: Vec<PathBuf> = list_of(&all).iter().map(|i| PathBuf::from(&i.parsing_path)).collect();
        let to = d.join("to");
        std::fs::create_dir(&to).unwrap();
        drop_from(&to, &bin, &all).unwrap();
        let mut got: Vec<_> = ["a.txt", "a (2).txt"].iter().map(|n| std::fs::read_to_string(to.join(n)).unwrap()).collect();
        got.sort();
        assert_eq!(got, ["1", "2"]);
        assert_eq!(std::fs::read_dir(home.join("info")).unwrap().count(), 0);
        assert!(drop_from(&to, &[d.join("to/a.txt")], &all).is_err(), "not in the trash");
        assert!(to.join("a.txt").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_item_taken_to_another_drive_arrives_whole() {
        let d = place("carry");
        let shm = Path::new("/dev/shm");
        if !shm.is_dir() || volume(shm) == volume(&d) {
            return;
        }
        let home = d.join("Trash");
        let all = [Trash { dir: home.clone(), top: None }];
        std::fs::create_dir_all(d.join("f/sub")).unwrap();
        std::fs::write(d.join("f/sub/x"), b"abc").unwrap();
        assert!(put_with(&[d.join("f")], &quiet(), Some(&home)).is_empty());
        let to = shm.join(format!("rf-trash-carry-{}", std::process::id()));
        std::fs::create_dir(&to).unwrap();
        std::fs::write(to.join("f"), b"in the way").unwrap();
        drop_from(&to, &[home.join("files/f")], &all).unwrap();
        assert_eq!(std::fs::read(to.join("f (2)/sub/x")).unwrap(), b"abc");
        assert_eq!(std::fs::read(to.join("f")).unwrap(), b"in the way");
        assert_eq!(std::fs::read_dir(&to).unwrap().count(), 2, "nothing of the way there is left");
        assert_eq!(std::fs::read_dir(home.join("files")).unwrap().count() + std::fs::read_dir(home.join("info")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&to);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn same_names_are_kept_apart_and_undo_puts_each_back() {
        let d = place("same");
        let home = d.join("Trash");
        let files: Vec<PathBuf> = ["x", "y", "z"].iter().map(|s| d.join(s).join("a.txt")).collect();
        for f in &files {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, f.to_string_lossy().as_bytes()).unwrap();
        }
        let t = quiet();
        assert!(put_with(&files, &t, Some(&home)).is_empty());
        let pairs = t.results.lock().unwrap().clone();
        std::fs::remove_dir(d.join("y")).unwrap();
        std::fs::write(&files[2], b"in the way").unwrap();
        let r = restore_moved(&pairs, &|| false);
        assert_eq!((r.done, r.gone, r.taken.len()), (2, 0, 1));
        for f in &files[..2] {
            assert_eq!(std::fs::read(f).unwrap(), f.to_string_lossy().as_bytes());
        }
        assert_eq!(std::fs::read(&files[2]).unwrap(), b"in the way");
        assert_eq!(restore_moved(&pairs[..1], &|| false).gone, 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_link_goes_to_the_trash_and_not_what_it_leads_to() {
        let d = place("link");
        let home = d.join("Trash");
        std::fs::create_dir(d.join("kept")).unwrap();
        std::fs::write(d.join("kept/a"), b"1").unwrap();
        std::os::unix::fs::symlink(d.join("kept"), d.join("link")).unwrap();
        assert!(put_with(&[d.join("link")], &quiet(), Some(&home)).is_empty());
        let all = [Trash { dir: home, top: None }];
        assert!(!list_of(&all)[0].is_dir);
        empty_of(&all).unwrap();
        assert!(list_of(&all).is_empty());
        assert!(d.join("kept/a").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_no_trash_takes_stays_where_it_is() {
        let d = place("stays");
        // the trash is another's doing: a link to a folder elsewhere
        std::fs::create_dir(d.join("elsewhere")).unwrap();
        let home = d.join("Trash");
        std::os::unix::fs::symlink(d.join("elsewhere"), &home).unwrap();
        assert!(ensure(&home).is_err());
        // a folder that holds the trash, an item that is gone, and one that is in the trash already
        std::fs::remove_file(&home).unwrap();
        std::fs::create_dir_all(home.join("files")).unwrap();
        let (a, b) = (d.join("a.txt"), home.join("files/b.txt"));
        std::fs::write(&a, b"1").unwrap();
        std::fs::write(&b, b"1").unwrap();
        let t = quiet();
        assert_eq!(put_with(&[d.clone(), d.join("gone"), b.clone()], &t, Some(&home)).len(), 3);
        assert_eq!(t.failures.lock().unwrap().len(), 3);
        assert!(a.exists() && b.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_drives_trash_cannot_name_a_place_outside_the_drive() {
        let d = place("foreign");
        let (top, out) = (d.join("drive"), d.join("home"));
        let dir = top.join(".Trash-1");
        for p in [&out, &dir.join("files"), &dir.join("info"), &top.join("sub")] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::os::unix::fs::symlink(&out, top.join("way")).unwrap();
        let all = [Trash { dir: dir.clone(), top: Some(top.clone()) }];
        let outside = path_text(&out.join("evil"));
        for path in ["../home/evil", outside.as_str(), "way/evil", "sub/../../home/evil", "", "."] {
            std::fs::write(dir.join("files/evil"), b"x").unwrap();
            std::fs::write(dir.join("info/evil.trashinfo"), format!("[Trash Info]\nPath={path}\nDeletionDate=2026-01-02T03:04:05\n")).unwrap();
            let items = list_of(&all);
            assert_eq!(items.len(), 1, "it is listed, to be deleted");
            assert!(restore_from(&items, &all).is_err(), "{path}");
            assert!(dir.join("files/evil").exists());
            assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0, "{path}");
        }
        std::fs::write(dir.join("info/evil.trashinfo"), "[Trash Info]\nPath=sub/new/a%20b\n").unwrap();
        restore_from(&list_of(&all), &all).unwrap();
        assert_eq!(std::fs::read(top.join("sub/new/a b")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_item_meant_is_deleted_for_good() {
        let d = place("keys");
        let home = d.join("Trash");
        let files: Vec<PathBuf> = ["A.txt", "a.txt"].iter().map(|n| d.join(n)).collect();
        for f in &files {
            std::fs::write(f, b"1").unwrap();
        }
        assert!(put_with(&files, &quiet(), Some(&home)).is_empty());
        let all = [Trash { dir: home.clone(), top: None }];
        let key = rf_core::recycle_bin::key_of(&home.join("files/a.txt").to_string_lossy());
        delete_from(&[key.clone()], &all).unwrap();
        assert_eq!(list_of(&all).into_iter().map(|i| i.name).collect::<Vec<_>>(), ["A.txt"]);
        assert!(delete_from(&[key], &all).is_err(), "gone already");
        // a folder that lets nothing be deleted from it
        let ro = home.join("files/ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::write(ro.join("x"), b"1").unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o500)).unwrap();
        empty_of(&all).unwrap();
        assert!(list_of(&all).is_empty());
        assert!(empty(true).is_err(), "never without a question");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn broken_records_are_read_as_none() {
        for text in ["", "Path=/a", "[Other]\nPath=/a", "[Trash Info]\n[X]\nPath=/a\n", "[Trash Info]"] {
            assert_eq!(parse(text), (None, 0), "{text:?}");
        }
        assert_eq!(parse("[Trash Info]\nPath=/a%2\nPath=/b\nDeletionDate=x").0, Some("/a%2".into()));
        for date in ["", "T", "2026-13-01T00:00:00", "2026-01-01", "2026-01-01T25:00:00", "99999999999999999999-01-01T00:00:00", "2026-01-01T00:00", "-5-01-01T00:00:00"] {
            assert_eq!(millis(date), None, "{date}");
        }
        for ms in [0, 951_782_400_000, 1_709_208_000_000, 1_782_000_000_000, 4_102_444_799_000] {
            assert_eq!(millis(&stamp(ms)), Some(ms), "{}", stamp(ms));
        }
    }

    /// What the desktop's own tool (GLib, which GNOME's Files uses) puts in the trash is read here as it was meant.
    #[test]
    fn what_the_desktop_deleted_is_in_our_list() {
        let d = place("gio");
        let a = d.join("ไทย a%b.txt");
        std::fs::write(&a, b"abc").unwrap();
        match std::process::Command::new("gio").arg("trash").arg(&a).env("XDG_DATA_HOME", d.join("data")).status() {
            Ok(s) if s.success() => {}
            other => return eprintln!("NOT RUN: gio has put nothing in the trash here ({other:?})"),
        }
        let all = [Trash { dir: d.join("data/Trash"), top: None }];
        let items = list_of(&all);
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!((items[0].name.as_str(), items[0].original_location.as_str()), ("ไทย a%b.txt", &*d.to_string_lossy()));
        assert!((rf_core::localtime::now_ms() - items[0].deleted_ms).abs() < 60_000);
        restore_from(&items, &all).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"abc");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn long_names_leave_room_for_the_record() {
        for n in [1, 2, 4_000_000_000] {
            let name = numbered(&format!("{}.txt", "ก".repeat(80)), n);
            assert!(name.len() + ".trashinfo".len() <= 255 && name.ends_with(".txt"), "{}", name.len());
        }
        assert_eq!(numbered("a.tar.gz", 2), "a.tar.2.gz");
        assert_eq!(numbered(".hidden", 2), ".hidden.2");
    }

    #[test]
    fn what_lies_in_a_trash_is_told_by_its_path() {
        assert!(in_bin(Path::new("/media/me/STICK/.Trash-1000/files/a")));
        assert!(in_bin(Path::new("/mnt/d/.Trash/1000/files/a")));
        assert!(!in_bin(Path::new("/home/me/.Trash-notes/a")));
        assert!(!in_bin(Path::new("/home/me/Trash/a")));
    }

    /// The trash of a USB stick is written by whoever had it.
    #[test]
    fn fuzz_a_changed_record() {
        crate::fuzz::changed_text(&["[Trash Info]\nPath=/home/a/%E0%B8%81%20b.txt\nDeletionDate=2026-12-25T08:30:00\n", "[Trash Info]\nPath=a/b\nDeletionDate=2024-02-29T23:59:60\n"], 10_000, |t| {
            let (Some(p), at) = parse(t) else { return };
            assert!((0..=253_402_400_000_000).contains(&at) || at > -90_000_000, "{at}");
            for (top, inside) in [(None, "/"), (Some(Path::new("/media/usb")), "/media/usb")] {
                if let Ok(p) = allowed(&p, top) {
                    assert!(p.starts_with(inside) && p.components().all(|c| c != Component::ParentDir), "{p:?}");
                }
            }
        });
    }
}
