//! The mounted file systems, from `/proc/self/mountinfo`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    /// Where it is mounted.
    pub dir: PathBuf,
    /// The file system's type ("ext4", "cifs", "fuse.sshfs").
    pub fs: String,
    /// What is mounted ("/dev/sda2", "//nas/media").
    pub source: String,
}

/// The mounts now, in the order they were made (a later one on the same folder hides the earlier). Kept for a second: the question
/// "is this on the network" is asked several times for one folder.
pub fn mounts() -> Vec<Mount> {
    static LAST: Mutex<Option<(Instant, Vec<Mount>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    match &*last {
        Some((at, m)) if at.elapsed() < Duration::from_secs(1) => m.clone(),
        _ => {
            // (bytes: a folder's name need not be UTF-8)
            let m = parse(&std::fs::read("/proc/self/mountinfo").unwrap_or_default());
            *last = Some((Instant::now(), m.clone()));
            m
        }
    }
}

/// The mount that holds `path`: the one whose folder is the longest beginning of it, the last of several on one folder.
pub fn holding<'a>(mounts: &'a [Mount], path: &Path) -> Option<&'a Mount> {
    mounts.iter().filter(|m| path.starts_with(&m.dir)).max_by_key(|m| m.dir.as_os_str().len())
}

/// Whether the file system is another computer's. `fuse.gvfsd-fuse` is where GNOME shows the servers opened in its Files.
pub fn is_network_fs(fs: &str) -> bool {
    const NETWORK: [&str; 14] = [
        "nfs", "nfs4", "cifs", "smb3", "smbfs", "afs", "ceph", "ncpfs", "davfs", "fuse.sshfs", "fuse.davfs2", "fuse.rclone", "fuse.gvfsd-fuse", "fuse.glusterfs",
    ];
    NETWORK.contains(&fs)
}

/// `36 35 98:0 /root /folder rw,noatime shared:1 - ext4 /dev/root rw`: any number of fields may stand before the lone dash. A line
/// that is cut short is left out.
fn parse(text: &[u8]) -> Vec<Mount> {
    text.split(|&b| b == b'\n')
        .filter_map(|line| {
            let fields: Vec<&[u8]> = line.split(|&b| b == b' ').collect();
            let dash = fields.iter().skip(6).position(|f| *f == b"-")? + 6;
            Some(Mount {
                dir: path_of(unescape(fields.get(4)?)),
                fs: String::from_utf8_lossy(fields.get(dash + 1)?).into_owned(),
                source: String::from_utf8_lossy(&unescape(fields.get(dash + 2)?)).into_owned(),
            })
        })
        .collect()
}

#[cfg(unix)]
fn path_of(raw: Vec<u8>) -> PathBuf {
    <std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(raw).into()
}

// (this crate is built and tested on Windows too)
#[cfg(not(unix))]
fn path_of(raw: Vec<u8>) -> PathBuf {
    String::from_utf8_lossy(&raw).into_owned().into()
}

/// The kernel writes a space, a tab, a line break and a backslash as `\` and three octal digits.
fn unescape(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let code = raw.get(i + 1..i + 4).filter(|d| raw[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        match code.and_then(|d| u8::try_from(d.iter().fold(0u32, |n, c| n * 8 + u32::from(c - b'0'))).ok()) {
            Some(b) => {
                out.push(b);
                i += 4;
            }
            None => {
                out.push(raw[i]);
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &[u8] = b"22 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw\n\
        90 22 0:50 / /mnt/my\\040nas rw shared:2 master:3 - cifs //nas/My\\040Media rw,vers=3\n\
        91 22 8:17 / /media/me/USB rw - vfat /dev/sdb1 rw\n\
        92 22 0:51 / /mnt/my\\040nas/inner rw - ext4 /dev/sdc1 rw\n";

    #[test]
    fn a_path_is_held_by_the_innermost_mount() {
        let m = parse(TEXT);
        assert_eq!(m.len(), 4);
        assert_eq!(m[1], Mount { dir: "/mnt/my nas".into(), fs: "cifs".into(), source: "//nas/My Media".into() });
        let fs = |p: &str| holding(&m, Path::new(p)).map(|m| m.fs.as_str());
        assert_eq!(fs("/home/me"), Some("ext4"));
        assert_eq!(fs("/mnt/my nas/films"), Some("cifs"));
        assert_eq!(fs("/mnt/my nas/inner/x"), Some("ext4"));
        assert_eq!(fs("/mnt/my nas 2"), Some("ext4"), "only whole folder names");
        assert_eq!(fs("relative"), None);
        assert!(is_network_fs("cifs") && !is_network_fs("ext4") && !is_network_fs("fuse.ntfs-3g"));
    }

    #[test]
    fn broken_lines_are_left_out() {
        for bad in [&b""[..], b"\n\n", b"1 2 3", b"22 1 8:2 / / rw shared:1 -", b"22 1 8:2 / / rw - ext4", b"\xff\xfe - - -", b"- - - - - - - -"] {
            assert!(parse(bad).is_empty(), "{bad:?}");
        }
        assert_eq!(unescape(b"a\\04"), b"a\\04", "cut short");
        assert_eq!(unescape(b"\\777\\134"), b"\\777\\", "no byte has that number");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_pc_has_a_root() {
        assert!(holding(&mounts(), Path::new("/")).is_some_and(|m| m.dir == Path::new("/")));
    }

    #[test]
    fn fuzz_a_changed_list_of_mounts() {
        crate::fuzz::changed(&[b"36 35 98:0 /root /a\\040b rw,noatime shared:1 - ext4 /dev/root rw\n37 35 0:5 / / rw - cifs //nas/a\\134 rw\n"], 5000, |b| {
            let all = parse(b);
            holding(&all, Path::new("/a b/c"));
        });
    }
}
