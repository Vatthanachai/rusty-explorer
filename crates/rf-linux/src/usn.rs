//! rf-win's `usn`: NTFS's change journal, which tells the search index what changed while the app was closed. Linux file systems keep
//! no such journal an ordinary program can read: there is none, and the index walks its folders again instead.

use std::collections::HashSet;
use std::path::Path;

/// Where a volume's journal stands; never on Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Journal {
    pub id: u64,
    pub first: i64,
    pub next: i64,
}

pub fn query(_path: &Path) -> Option<Journal> {
    None
}

/// Why changes since a saved point can't be read.
#[derive(Debug, PartialEq, Eq)]
pub enum Gap {
    Lost,
    Unreadable,
}

pub fn changed_folders(_path: &Path, _id: u64, _from: i64, _max: usize) -> Result<(HashSet<u64>, i64), Gap> {
    Err(Gap::Unreadable)
}

/// What the index knows a folder by on Linux ([`folder_id`]).
pub fn file_id(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| folder_id(&m))
}

/// A folder's id: its inode and when it was made. The inode alone is not enough: Linux gives a deleted folder's inode to the next
/// one made, often at once, and a folder deleted and made again under its name would keep the old one's entries in the index
/// (Windows' file ids carry a sequence number for that). The time of making comes from `statx`; a file system that does not keep
/// it gives the time of the last change instead, which only makes a refresh read a changed folder again.
pub fn folder_id(m: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    let made = m.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as u64);
    let made = made.unwrap_or_else(|| (m.ctime() as u64).wrapping_mul(1_000_000_000).wrapping_add(m.ctime_nsec() as u64));
    // (mixed, not added: two folders' sums could meet)
    m.ino() ^ made.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29)
}
