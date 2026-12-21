//! rf-win's `volume`: a drive's details for the info pane, Properties and the downloads' free space. On Linux they come from the
//! mount that holds the folder (`/proc/self/mounts`), its size from `statvfs`, its label from udev's `/dev/disk/by-label`. Drive
//! letters, BitLocker and Windows' own eject are Windows' alone: there are no letters to name a drive by, so nothing is listed or
//! ejected by one, and renaming a file system (which needs its own tool and usually administrator rights) is not offered.

use std::path::{Path, PathBuf};

use crate::mounts::{holding, is_network_fs, mounts};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeInfo {
    pub root: PathBuf,
    pub label: String,
    pub filesystem: String,
    /// Windows' volume serial; Linux file systems have a UUID instead, not shown here: 0.
    pub serial: u32,
    pub total: u64,
    pub free: u64,
    /// In the user's language, e.g. "Local Disk".
    pub drive_type: String,
}

impl VolumeInfo {
    pub fn serial_string(&self) -> String {
        format!("{:04X}-{:04X}", self.serial >> 16, self.serial & 0xFFFF)
    }
}

/// Details of the file system that holds `root`. Size fields stay 0 when it can't be asked.
pub fn volume_info(root: &Path) -> anyhow::Result<VolumeInfo> {
    anyhow::ensure!(root.exists(), crate::tr::tr("Folder not found"));
    let all = mounts();
    let m = holding(&all, root).cloned();
    let (total, free) = crate::drives::space(root).unwrap_or((0, 0));
    let Some(m) = m else {
        return Ok(VolumeInfo { root: root.to_path_buf(), label: String::new(), filesystem: String::new(), serial: 0, total, free, drive_type: crate::tr::tr("Local Disk").into() });
    };
    let dev = std::fs::canonicalize(&m.source).ok();
    let label = dev.and_then(|d| crate::drives::labels().into_iter().find(|(l, _)| *l == d).map(|(_, name)| name)).unwrap_or_default();
    let drive_type = if is_network_fs(&m.fs) {
        crate::tr::tr("Network Drive")
    } else if crate::drives::is_removable(&m.dir) {
        crate::tr::tr("Removable Disk")
    } else {
        crate::tr::tr("Local Disk")
    };
    Ok(VolumeInfo { root: m.dir, label, filesystem: m.fs, serial: 0, total, free, drive_type: drive_type.into() })
}

pub fn set_label(_root: &Path, _label: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "a file system's label is changed with its own tool on Linux"))
}

pub fn bitlocker_locked(_letter: char) -> bool {
    false
}

pub fn bitlocker_unlock_prompt(_letter: char) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "BitLocker is Windows' alone"))
}

/// The drives by letter that can be ejected: Linux names none by a letter.
pub fn removable_drives() -> Vec<(char, String)> {
    Vec::new()
}

pub fn eject(_drive_letter: char) -> anyhow::Result<()> {
    anyhow::bail!(crate::tr::tr("Invalid drive letter"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_has_a_file_system_and_a_size() {
        let v = volume_info(Path::new("/")).unwrap();
        assert_eq!(v.root, PathBuf::from("/"));
        assert!(!v.filesystem.is_empty(), "{v:?}");
        assert!(v.total > 0 && v.free <= v.total, "{v:?}");
        let tmp = volume_info(&std::env::temp_dir()).unwrap();
        assert!(tmp.root.starts_with("/"));
        assert!(volume_info(Path::new("/nonexistent/rf-volume")).is_err());
    }

    #[test]
    fn windows_only_parts_say_so() {
        assert!(set_label(Path::new("/"), "x").is_err());
        assert!(!bitlocker_locked('C') && bitlocker_unlock_prompt('C').is_err());
        assert!(removable_drives().is_empty() && eject('E').is_err());
    }
}
