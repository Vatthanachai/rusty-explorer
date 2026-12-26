//! rf-win's `fileinfo`: what the Properties window shows and changes about a file. On Linux it comes from `stat`; of Windows'
//! attributes only read-only has a counterpart (nobody may write: the write bits), and hidden, archive and not-indexed are not there
//! (a Linux file is hidden by its name). NTFS compression, EFS encryption, named streams, the Internet zone and network shares are
//! Windows' alone. A received file is marked with the desktop's own attribute for where a download came from.

use std::os::unix::fs::{MetadataExt as _, PermissionsExt};
use std::path::Path;

use crate::os_ext::MetadataExt;

#[derive(Debug, Clone, Default)]
pub struct Info {
    pub is_dir: bool,
    pub size: u64,
    /// The blocks the file takes on the disk (sparse files take fewer). Files only.
    pub size_on_disk: Option<u64>,
    pub created_ms: i64,
    pub modified_ms: i64,
    pub accessed_ms: i64,
    pub attrs: u32,
    /// The program that opens this type. Not read yet on Linux (the desktop's default applications): `None`.
    pub opens_with: Option<String>,
}

fn ms(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn info(path: &Path) -> std::io::Result<Info> {
    let m = std::fs::metadata(path)?;
    let is_dir = m.is_dir();
    Ok(Info {
        is_dir,
        size: if is_dir { 0 } else { m.len() },
        size_on_disk: if is_dir { None } else { Some(m.blocks().saturating_mul(512)) },
        // (0 where the file system keeps no birth time)
        created_ms: ms(m.created()),
        modified_ms: ms(m.modified()),
        accessed_ms: ms(m.accessed()),
        attrs: m.file_attributes(),
        opens_with: None,
    })
}

/// Not read yet on Linux: see [`Info::opens_with`].
pub fn opens_with(_path: &Path) -> Option<String> {
    None
}

/// Nothing on Linux blocks a downloaded file the way Windows' Internet zone does.
pub fn zone_blocked(_path: &Path) -> bool {
    false
}

/// Linux file systems have no named data streams (extended attributes are something else).
pub fn streams(_path: &Path) -> Vec<(String, u64)> {
    Vec::new()
}

/// The attribute the desktop keeps a download's address in (freedesktop's "Common Extended Attributes"; GNOME Files shows it).
const ORIGIN: &str = "user.xdg.origin.url";

/// Marks a received file with where it came from, as a browser marks a download. A file system without user attributes (FAT,
/// some network ones) can't carry it: an error, which the caller may ignore.
pub fn mark_downloaded(path: &Path, from: &str) -> std::io::Result<()> {
    let from: String = from.chars().filter(|c| !c.is_control()).collect();
    rustix::fs::setxattr(path, ORIGIN, from.as_bytes(), rustix::fs::XattrFlags::empty()).map_err(std::io::Error::from)
}

/// Nothing is blocked (see [`zone_blocked`]), so nothing to undo; where the file came from stays known.
pub fn unblock(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

pub const ARCHIVE: u32 = 0x20;
pub const NOT_INDEXED: u32 = 0x2000;
pub const COMPRESSED: u32 = 0x800;
pub const ENCRYPTED: u32 = 0x4000;
const READONLY: u32 = 0x1;

/// Read-only set takes every write bit away; cleared, the owner may write again. The other bits have no counterpart on Linux and
/// are left as they are. A link itself has no permissions of its own: left as it is.
pub fn set_attrs(path: &Path, set: u32, clear: u32) -> std::io::Result<()> {
    set_attrs_changed(path, set, clear).map(|_| ())
}

/// Like `set_attrs`; true when the permissions actually changed.
fn set_attrs_changed(path: &Path, set: u32, clear: u32) -> std::io::Result<bool> {
    let m = std::fs::symlink_metadata(path)?;
    if m.file_type().is_symlink() {
        return Ok(false);
    }
    let mode = m.permissions().mode();
    let new = if set & READONLY != 0 {
        mode & !0o222
    } else if clear & READONLY != 0 && mode & 0o222 == 0 {
        mode | 0o200
    } else {
        mode
    };
    if new == mode {
        return Ok(false);
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(new))?;
    Ok(true)
}

/// `set_attrs` on the folder and everything under it (links are not followed). Returns how many items changed; the first error
/// stops. `cancel` is polled per item and ends the walk early with what was done so far.
pub fn set_attrs_tree(dir: &Path, set: u32, clear: u32, cancel: &dyn Fn() -> bool) -> std::io::Result<usize> {
    let mut changed = 0usize;
    if cancel() {
        return Ok(0);
    }
    // (a folder made read-only is still walked: reading it needs no write bit)
    if set_attrs_changed(dir, set, clear)? {
        changed += 1;
    }
    if std::fs::symlink_metadata(dir)?.file_type().is_symlink() {
        return Ok(changed);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            if cancel() {
                return Ok(changed);
            }
            let p = e?.path();
            if set_attrs_changed(&p, set, clear)? {
                changed += 1;
            }
            let m = std::fs::symlink_metadata(&p)?;
            if m.is_dir() {
                stack.push(p);
            }
        }
    }
    Ok(changed)
}

fn unsupported(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Unsupported, format!("{what} is Windows' (NTFS) alone"))
}

pub fn set_compressed(_path: &Path, _on: bool) -> std::io::Result<()> {
    Err(unsupported("compression"))
}

pub fn set_encrypted(_path: &Path, _on: bool) -> std::io::Result<()> {
    Err(unsupported("encryption"))
}

/// (compression, encryption) the volume supports: neither, so Properties does not offer them.
pub fn volume_caps(_path: &Path) -> (bool, bool) {
    (false, false)
}

/// Windows' network share list. Linux shares (Samba's `usershare`) are not read yet.
pub fn share_of(_dir: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rf-fileinfo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn info_reads_sizes_and_times() {
        let d = temp("info");
        let f = d.join("a.bin");
        std::fs::write(&f, vec![7u8; 10_000]).unwrap();
        let i = info(&f).unwrap();
        assert!(!i.is_dir);
        assert_eq!(i.size, 10_000);
        assert!(i.size_on_disk.is_some());
        assert!(i.modified_ms > 0);
        let i = info(&d).unwrap();
        assert!(i.is_dir && i.size == 0 && i.size_on_disk.is_none());
        assert_eq!(i.attrs & rf_core::attrs::DIRECTORY, rf_core::attrs::DIRECTORY);
        assert!(info(&d.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn read_only_is_the_write_bits_and_a_tree_counts_its_changes() {
        let d = temp("ro");
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a"), b"x").unwrap();
        std::fs::write(d.join("sub/b"), b"y").unwrap();
        std::os::unix::fs::symlink(d.join("a"), d.join("link")).unwrap();
        // files only: the folders stay writable so the test can clean up
        set_attrs(&d.join("a"), READONLY, 0).unwrap();
        assert_eq!(info(&d.join("a")).unwrap().attrs & READONLY, READONLY);
        // already read-only: nothing changes; hidden and archive are ignored
        assert!(!set_attrs_changed(&d.join("a"), READONLY | 0x2 | ARCHIVE, 0).unwrap());
        set_attrs(&d.join("a"), 0, READONLY).unwrap();
        assert_eq!(info(&d.join("a")).unwrap().attrs & READONLY, 0);
        // made read-only one by one, cleared for the whole tree: the two files are counted, the link is left alone
        set_attrs(&d.join("a"), READONLY, 0).unwrap();
        set_attrs(&d.join("sub/b"), READONLY, 0).unwrap();
        assert_eq!(set_attrs_tree(&d, 0, READONLY, &|| false).unwrap(), 2);
        assert_eq!(set_attrs_tree(&d, 0, READONLY, &|| false).unwrap(), 0, "nothing left to change");
        assert_eq!(set_attrs_tree(&d, 0, 0, &|| true).unwrap(), 0, "cancelled at once");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn windows_only_parts_say_so() {
        let d = temp("win");
        assert!(set_compressed(&d, true).is_err());
        assert!(set_encrypted(&d, true).is_err());
        assert_eq!(volume_caps(&d), (false, false));
        assert!(!zone_blocked(&d) && streams(&d).is_empty() && share_of(&d).is_none());
        assert!(unblock(&d).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_received_file_keeps_where_it_came_from() {
        let d = temp("origin");
        let f = d.join("got.txt");
        std::fs::write(&f, b"x").unwrap();
        // (a file system without user attributes refuses: not this test's question)
        if mark_downloaded(&f, "ferry://phone\n").is_ok() {
            let mut buf = [0u8; 64];
            let n = rustix::fs::getxattr(&f, ORIGIN, &mut buf[..]).unwrap();
            assert_eq!(&buf[..n], b"ferry://phone", "control characters are left out");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
