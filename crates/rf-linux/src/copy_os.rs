//! What the copy engine (rf-win's `fastcopy`, compiled here too) asks of Linux: one file copied, one item renamed, and whether two
//! paths are one file or on one drive.
//!
//! Links are copied as links. Pipes, sockets and devices are refused: opening a pipe would wait for ever, and a device has no end.

use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Error, ErrorKind, Read as _, Write as _};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, CWD, OFlags, RenameFlags, StatxFlags, XattrFlags};
use rustix::io::Errno;

use crate::tr::tr;

/// How much is copied between two looks at Pause, Stop and the speed limit.
const CHUNK: usize = 1 << 20;

/// Whether the engine must leave an item to someone else, as it leaves links to Windows' shell: none here, a link is copied as a file is.
pub fn is_reparse(_m: &Metadata) -> bool {
    false
}

/// Any path as text that gives exactly it back ([`path_from`]): names here are bytes, which need not be UTF-8 and may hold a tab or a
/// line break. Everything but the plain characters of a web address is written `%XX`, which is also how the trash writes a path.
pub fn path_text(p: &Path) -> String {
    let mut out = String::with_capacity(p.as_os_str().len());
    for &b in p.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~!*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The path [`path_text`] wrote. A `%` that no two hex digits follow stands for itself.
pub fn path_from(s: &str) -> PathBuf {
    let raw = s.as_bytes();
    let hex = |i: usize| raw.get(i).and_then(|b| (*b as char).to_digit(16));
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        match (raw[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    std::ffi::OsString::from_vec(out).into()
}

/// What tells two destinations of one transfer apart: "a" and "A" are two files here.
pub fn key(p: &Path) -> String {
    path_text(p)
}

/// Whether two paths are the same file or folder.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let id = |p: &Path| std::fs::symlink_metadata(p).ok().map(|m| (m.dev(), m.ino()));
    matches!((id(a), id(b)), (Some(x), Some(y)) if x == y)
}

/// The mounted file system `p` (not what it links to) is on. The device alone does not tell: a folder mounted a second time elsewhere
/// is the same device, and a rename between the two is refused.
pub fn volume(p: &Path) -> Option<(u64, u64)> {
    match rustix::fs::statx(CWD, p, AtFlags::SYMLINK_NOFOLLOW, StatxFlags::BASIC_STATS | StatxFlags::MNT_ID) {
        // (kernels before 5.8 leave the mount out: 0 for every path)
        Ok(s) => Some((u64::from(s.stx_dev_major) << 32 | u64::from(s.stx_dev_minor), s.stx_mnt_id)),
        Err(Errno::NOSYS) => std::fs::symlink_metadata(p).ok().map(|m| (m.dev(), 0)),
        Err(_) => None,
    }
}

/// Whether a move of `a` into the folder `b` is a rename.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    // (`b` may be a link to a folder: what counts is where the folder is)
    let b = b.canonicalize().ok().and_then(|b| volume(&b));
    b.is_some() && volume(a) == b
}

/// The drive a path is on, to ask about each once.
pub fn volume_key(p: &Path) -> String {
    volume(p).map_or_else(|| path_text(p), |(dev, mount)| format!("{dev}:{mount}"))
}

/// `inner` is the folder `outer` or inside it, whatever links lead there.
pub fn inside(inner: &Path, outer: &Path) -> bool {
    match (inner.canonicalize(), outer.canonicalize()) {
        (Ok(i), Ok(o)) => i.starts_with(o),
        _ => inner.starts_with(outer),
    }
}

/// A temporary name next to `dst` for a copy that replaces it. Not made of `dst`'s name: a name has at most 255 bytes, which 80 Thai
/// letters nearly fill, and nothing would be left for the rest.
pub fn part_name(dst: &Path, tag: &str) -> PathBuf {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::hash::DefaultHasher::new();
    dst.file_name().hash(&mut h);
    dst.with_file_name(format!(".{:016x}.{tag}.rfpart", h.finish()))
}

/// Moves `from` to `to`, replacing what is there only when asked.
pub fn move_into_place(from: &Path, to: &Path, replace: bool) -> io::Result<()> {
    if replace { std::fs::rename(from, to).inspect(|()| crate::folder_custom::moved(from, to)) } else { rename_no_replace(from, to) }
}

/// A rename that fails when the new name is taken (a plain one replaces it without a word).
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    rename_only(from, to).inspect(|()| crate::folder_custom::moved(from, to))
}

fn rename_only(from: &Path, to: &Path) -> io::Result<()> {
    match rustix::fs::renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        // "a.txt" to "A.txt" on a drive that takes both for one name (a USB stick): what is in the way is the item itself
        Err(Errno::EXIST) if same_but_for_case(from, to) => std::fs::rename(from, to),
        // some file systems (a few network and FUSE ones) don't know the question
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => rename_by_hand(from, to),
        Err(e) => Err(e.into()),
    }
}

fn same_but_for_case(a: &Path, b: &Path) -> bool {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    a.parent() == b.parent() && name(a) == name(b) && same_file(a, b)
}

/// [`rename_no_replace`] where the system has no such rename. A file gets its second name first, which the system refuses when the name
/// is taken; what can't have two names (a folder, a file on FAT) is looked for and then renamed.
fn rename_by_hand(from: &Path, to: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(to).is_ok() {
        return if same_but_for_case(from, to) { std::fs::rename(from, to) } else { Err(ErrorKind::AlreadyExists.into()) };
    }
    if std::fs::symlink_metadata(from)?.is_file() {
        match std::fs::hard_link(from, to) {
            Ok(()) => {
                return std::fs::remove_file(from).inspect_err(|_| {
                    let _ = std::fs::remove_file(to);
                });
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => return Err(e),
            Err(_) => {}
        }
    }
    std::fs::rename(from, to)
}

/// A folder of a copy: only the user's own until its content is in and [`finish_dir`] gives it the source's mode, so that a private
/// folder is not open to others meanwhile.
pub fn create_dir(d: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new().mode(0o700).create(d)
}

/// The mode and times of the copied folder `dst`, as its source's `m`. A drive that keeps none (FAT) is no failure.
pub fn finish_dir(m: &Metadata, dst: &Path) {
    let _ = File::open(dst).and_then(|f| f.set_times(times(m)));
    let _ = std::fs::set_permissions(dst, std::fs::Permissions::from_mode(m.mode() & 0o1777));
}

fn times(m: &Metadata) -> std::fs::FileTimes {
    let mut t = std::fs::FileTimes::new();
    if let Ok(x) = m.modified() {
        t = t.set_modified(x);
    }
    if let Ok(x) = m.accessed() {
        t = t.set_accessed(x);
    }
    t
}

/// Copies the file or link `src` to the new name `dst` with its mode, times and own attributes. `go_on` is told the bytes of each step
/// and answers whether to go on. A copy that fails or is stopped leaves nothing at `dst`.
pub fn copy_file(src: &Path, dst: &Path, go_on: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    let m = std::fs::symlink_metadata(src)?;
    if m.is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(src)?, dst)?;
        let at = |s, n| rustix::fs::Timespec { tv_sec: s, tv_nsec: n };
        let t = rustix::fs::Timestamps { last_access: at(m.atime(), m.atime_nsec() as _), last_modification: at(m.mtime(), m.mtime_nsec() as _) };
        let _ = rustix::fs::utimensat(CWD, dst, &t, AtFlags::SYMLINK_NOFOLLOW);
        return Ok(());
    }
    let not_a_file = || Error::other(tr("This kind of file (a device, pipe or socket) cannot be copied"));
    if !m.is_file() {
        return Err(not_a_file());
    }
    // (no waiting and no following, should the name have become something else since)
    let mut from = OpenOptions::new().read(true).custom_flags((OFlags::NONBLOCK | OFlags::NOFOLLOW).bits() as i32).open(src)?;
    let m = from.metadata()?;
    if !m.is_file() {
        return Err(not_a_file());
    }
    let mut to = OpenOptions::new().write(true).create_new(true).mode(0o600).open(dst)?;
    let r = copy_content(&mut from, &mut to, go_on).and_then(|bytes| {
        // (a drive may say only now that it took less)
        if to.metadata()?.len() != bytes {
            return Err(ErrorKind::WriteZero.into());
        }
        copy_attributes(&from, &to);
        // (a drive that keeps no modes or times is no failure; a move checks the time before it deletes the source)
        let _ = to.set_times(times(&m));
        // Never "runs as its owner": the copy's owner is another one.
        let _ = to.set_permissions(std::fs::Permissions::from_mode(m.mode() & 0o777));
        Ok(())
    });
    if r.is_err() {
        drop(to);
        let _ = std::fs::remove_file(dst);
    }
    r
}

/// The content, inside the system where it can (which makes no second copy at all on btrfs and XFS), else through memory.
fn copy_content(from: &mut File, to: &mut File, go_on: &mut dyn FnMut(u64) -> bool) -> io::Result<u64> {
    let mut total = 0u64;
    loop {
        match rustix::fs::copy_file_range(&*from, None, &*to, None, CHUNK) {
            // (0 also for files that only say their content when read, as those of /proc: the loop below reads to the end)
            Ok(0) => break,
            Ok(n) => {
                total += n as u64;
                if !go_on(n as u64) {
                    return Err(ErrorKind::Interrupted.into());
                }
            }
            Err(Errno::INTR) => {}
            Err(e @ (Errno::NOSPC | Errno::DQUOT | Errno::IO | Errno::FBIG | Errno::ROFS)) => return Err(e.into()),
            // (two file systems, or one that can't: both files stand where the last step left them)
            Err(_) => break,
        }
    }
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => return Ok(total),
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        to.write_all(&buf[..n])?;
        total += n as u64;
        if !go_on(n as u64) {
            return Err(ErrorKind::Interrupted.into());
        }
    }
}

/// The attributes programs and people put on a file (`user.…`: where it was downloaded from, its tags). One that can't be kept is
/// left out.
pub(crate) fn copy_attributes(from: &File, to: &File) {
    // (the kernel's own limits for all names and for one value)
    let mut names = vec![0u8; 64 << 10];
    let Ok(len) = rustix::fs::flistxattr(from, &mut names[..]) else { return };
    let mut value = Vec::new();
    for name in names[..len].split(|b| *b == 0).filter(|n| n.starts_with(b"user.")) {
        value.resize(64 << 10, 0);
        if let Ok(n) = rustix::fs::fgetxattr(from, name, &mut value[..]) {
            let _ = rustix::fs::fsetxattr(to, name, &value[..n], XattrFlags::empty());
        }
    }
}

/// Whether both are links that say the same.
pub fn same_link(a: &Path, b: &Path) -> bool {
    matches!((std::fs::read_link(a), std::fs::read_link(b)), (Ok(x), Ok(y)) if x == y)
}

/// Same bytes; the copy is read from the disk, not from what was just written to memory.
pub fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
    fb.sync_data()?;
    let _ = rustix::fs::fadvise(&fb, 0, None, rustix::fs::Advice::DontNeed);
    let (mut ba, mut bb) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    crate::fastcopy::same_readers(&mut fa, &mut fb, &mut ba, &mut bb)
}

/// Returns when everything written to the drive that holds `dir` is on it; an error when the drive could not write some of it.
pub fn flush(dir: &Path) -> io::Result<()> {
    Ok(rustix::fs::syncfs(File::open(dir)?)?)
}

/// Why an item could not be taken at all: gone, a folder that would go into itself (`into`), or one that can't be read.
pub fn why_not(item: &Path, into: Option<&Path>) -> Error {
    if into.is_some() {
        return Error::other(tr("A folder cannot be copied or moved into itself"));
    }
    let look = || -> io::Result<()> {
        let mut stack = vec![item.to_path_buf()];
        while let Some(p) = stack.pop() {
            if std::fs::symlink_metadata(&p)?.is_dir() {
                for e in std::fs::read_dir(&p)? {
                    let e = e?;
                    if e.file_type()?.is_dir() {
                        stack.push(e.path());
                    }
                }
            }
        }
        Ok(())
    };
    look().err().unwrap_or_else(|| ErrorKind::PermissionDenied.into())
}
