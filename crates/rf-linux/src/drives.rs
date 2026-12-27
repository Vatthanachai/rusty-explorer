//! The file systems a user knows as drives, in rf-win's names: the root, disks and sticks that are mounted where a user looks for
//! them, shares. Linux names them by folder, so [`Drive::letter`] is always `'\0'` here, and what goes by letter (hiding a drive,
//! the share behind a letter) has nothing to answer.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub use crate::drive_kinds::*;
use crate::mounts::{Mount, holding, is_network_fs, mounts};

/// How long the list waits for a share's sizes, as in rf-win: a server that is away answers after minutes or never.
const NETWORK_WAIT: Duration = Duration::from_millis(400);

/// Blocking.
pub fn visible_drives() -> Vec<Drive> {
    list_drives()
}

/// Every drive with its name and sizes. Blocking.
pub fn list_drives() -> Vec<Drive> {
    let labels = labels();
    // each is asked on a thread of its own, so that one share that does not answer holds nothing up
    let asks: Vec<_> = shown(&mounts())
        .into_iter()
        .map(|m| {
            let (tx, rx) = std::sync::mpsc::channel();
            let dir = m.dir.clone();
            let _ = std::thread::Builder::new().name("drive info".into()).spawn(move || {
                let _ = tx.send(space(&dir));
            });
            (m, rx)
        })
        .collect();
    let deadline = Instant::now() + NETWORK_WAIT;
    asks.into_iter()
        .map(|(m, rx)| {
            let disk = disk_of(&m.source);
            let kind = kind_of(&m, disk.as_deref());
            let got = if kind == DriveKind::Network { rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok() } else { rx.recv().ok() };
            let (total, free) = got.flatten().unwrap_or((0, 0));
            let external = kind == DriveKind::Fixed && disk.as_deref().and_then(bus).is_some_and(|b| matches!(b, Bus::Usb | Bus::Sd));
            let label = std::fs::canonicalize(&m.source).ok().and_then(|dev| labels.iter().find(|(d, _)| *d == dev)).map(|(_, l)| l.clone());
            Drive { label: label.unwrap_or_else(|| name_of(&m)), root: m.dir, letter: '\0', kind, total, free, fs: m.fs, external, no_media: false }
        })
        .collect()
}

/// The mounts that are drives to a user: the root, and every disk or share that is not part of the system's own folders. Pure.
fn shown(mounts: &[Mount]) -> Vec<Mount> {
    const SYSTEM: [&str; 13] = ["/boot", "/dev", "/efi", "/etc", "/gnu", "/nix", "/proc", "/run", "/snap", "/sys", "/tmp", "/usr", "/var"];
    let mut out: Vec<Mount> = Vec::new();
    for m in mounts {
        let root = m.dir == Path::new("/");
        let system = SYSTEM.iter().any(|s| m.dir.starts_with(s)) && !m.dir.starts_with("/run/media");
        let hidden = m.dir.components().any(|c| c.as_os_str().as_bytes().starts_with(b"."));
        // (a loop device holds a snap or an image)
        let disk = m.source.starts_with("/dev/") && !m.source.starts_with("/dev/loop");
        if !root && (system || hidden || !(disk || is_network_fs(&m.fs))) {
            continue;
        }
        // a later mount on the same folder hides the earlier one
        out.retain(|o| o.dir != m.dir);
        out.push(m.clone());
    }
    // one disk mounted more than once (btrfs subvolumes, `mount --bind`) is one drive: the folder nearest the root
    out.sort_by(|a, b| a.dir.components().count().cmp(&b.dir.components().count()).then_with(|| a.dir.cmp(&b.dir)));
    let mut seen = HashSet::new();
    out.retain(|m| !m.source.starts_with("/dev/") || seen.insert(m.source.clone()));
    out
}

/// The bytes of the file system at `dir` and those free to this user.
pub(crate) fn space(dir: &Path) -> Option<(u64, u64)> {
    let s = rustix::fs::statvfs(dir).map_err(|e| log::debug!("drives: {}: {e}", dir.display())).ok()?;
    Some((s.f_blocks.saturating_mul(s.f_frsize), s.f_bavail.saturating_mul(s.f_frsize)))
}

/// A drive without a label: the folder it is mounted on, and for a share its own name and server, as rf-win names one. Pure.
fn name_of(m: &Mount) -> String {
    if is_network_fs(&m.fs)
        && let Some(name) = share_name(&m.source)
    {
        return name;
    }
    // (empty for the root: the interface says "Local Disk")
    m.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `//nas/media` and `nas:/export/media` → `media (nas)`. Pure.
fn share_name(source: &str) -> Option<String> {
    let (server, path) = match source.strip_prefix("//") {
        Some(rest) => rest.split_once('/')?,
        None => source.split_once(":/")?,
    };
    // (sshfs: `me@host:/folder`)
    let server = server.rsplit('@').next().filter(|s| !s.is_empty())?;
    let name = path.trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty())?;
    Some(format!("{name} ({server})"))
}

/// The labels udev read from the disks: the device and its label.
pub(crate) fn labels() -> Vec<(PathBuf, String)> {
    let Ok(dir) = std::fs::read_dir("/dev/disk/by-label") else { return Vec::new() };
    dir.flatten().filter_map(|e| Some((std::fs::canonicalize(e.path()).ok()?, unescape(&e.file_name().to_string_lossy())))).collect()
}

/// udev writes what it does not want in a file's name as `\x20`, byte by byte. Pure.
fn unescape(name: &str) -> String {
    let b = name.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let code = b.get(i..i + 4).filter(|c| c.starts_with(b"\\x")).and_then(|c| std::str::from_utf8(&c[2..]).ok()).filter(|c| c.bytes().all(|d| d.is_ascii_hexdigit()));
        match code.and_then(|c| u8::from_str_radix(c, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                i += 4;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------- the disk under a mount

/// The whole disk's folder under `/sys` for a device (`/dev/sda2`, `/dev/mapper/luks-…`); `None` for what is no disk.
fn disk_of(source: &str) -> Option<PathBuf> {
    let dev = std::fs::canonicalize(source).ok().filter(|d| d.starts_with("/dev"))?;
    let mut at = std::fs::canonicalize(Path::new("/sys/class/block").join(dev.file_name()?)).ok()?;
    // an encrypted or logical volume stands on another device; the first is asked (a few steps at most: never a circle)
    for _ in 0..8 {
        let Some(below) = std::fs::read_dir(at.join("slaves")).ok().and_then(|mut d| d.next()?.ok()) else { break };
        at = std::fs::canonicalize(below.path()).ok()?;
    }
    // a partition is a folder in its disk's
    if at.join("partition").exists() { at.parent().map(Path::to_path_buf) } else { Some(at) }
}

/// A file of `/sys`, whose content is a word or a line.
fn read(disk: &Path, file: &str) -> Option<String> {
    let text = std::fs::read_to_string(disk.join(file)).ok()?;
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

/// How the disk is attached, from the devices its folder lies in. Pure.
fn bus(disk: &Path) -> Option<Bus> {
    let path = disk.to_string_lossy();
    let name = disk.file_name()?.to_string_lossy();
    // (USB first: a SATA or NVMe disk in a USB enclosure is a USB disk)
    Some(if path.contains("/usb") {
        Bus::Usb
    } else if name.starts_with("nvme") {
        Bus::Nvme
    } else if name.starts_with("mmcblk") {
        Bus::Sd
    } else if path.contains("/ata") {
        Bus::Sata
    } else if name.starts_with("md") {
        Bus::Raid
    } else if path.contains("/virtio") || path.contains("/vmbus") || path.contains("/VMBUS") {
        Bus::Virtual
    } else if name.starts_with("sd") {
        Bus::Scsi
    } else {
        return None;
    })
}

fn kind_of(m: &Mount, disk: Option<&Path>) -> DriveKind {
    if is_network_fs(&m.fs) {
        DriveKind::Network
    } else if matches!(m.fs.as_str(), "iso9660" | "udf") || m.source.starts_with("/dev/sr") {
        DriveKind::Optical
    } else if disk.is_some_and(|d| read(d, "removable").as_deref() == Some("1")) {
        DriveKind::Removable
    } else {
        DriveKind::Fixed
    }
}

/// The mount that holds `path`, and its disk.
fn under(path: &Path) -> Option<(Mount, Option<PathBuf>)> {
    let all = mounts();
    let m = holding(&all, path)?.clone();
    let disk = disk_of(&m.source);
    Some((m, disk))
}

/// The disk under `path`: its bus, model and whether it spins.
pub fn disk_info(path: &Path) -> DiskInfo {
    let Some((m, disk)) = under(path) else { return DiskInfo::default() };
    let removable = kind_of(&m, disk.as_deref()) == DriveKind::Removable;
    let Some(disk) = disk else { return DiskInfo { removable, ..Default::default() } };
    let seek_penalty = match read(&disk, "queue/rotational").as_deref() {
        // (a USB stick says it spins when its maker left the question open: believed of nothing removable)
        Some("1") if !removable => Some(true),
        Some("0") => Some(false),
        _ => None,
    };
    DiskInfo { bus: bus(&disk), model: read(&disk, "device/model"), seek_penalty, removable, host_memory_buffer_kib: None }
}

pub fn seek_penalty(path: &Path) -> Option<bool> {
    disk_info(path).seek_penalty
}

/// What kind of disk `path` is on.
pub fn disk_kind(path: &Path) -> DiskKind {
    if is_network_path(path) { DiskKind::Network } else { kind_from(&disk_info(path)) }
}

pub fn is_removable(path: &Path) -> bool {
    under(path).is_some_and(|(m, disk)| kind_of(&m, disk.as_deref()) == DriveKind::Removable)
}

/// Whether `p` is on a share. Nothing is asked of the server.
pub fn is_network_path(p: &Path) -> bool {
    crate::localized::is_network(p)
}

/// Whether reading `path` may take seconds: a share, a removable or an optical disk.
pub fn slow_to_read(path: &Path) -> bool {
    under(path).is_some_and(|(m, disk)| matches!(kind_of(&m, disk.as_deref()), DriveKind::Network | DriveKind::Removable | DriveKind::Optical))
}

// ---------------------------------------------------------------- what goes by letter on Windows

/// A number that is another one when the list of drives is (it is polled to notice a stick that comes or goes). No mask of letters
/// here: there are none.
pub fn drive_mask() -> u32 {
    let mut h = std::hash::DefaultHasher::new();
    for m in shown(&mounts()) {
        (m.dir, m.source).hash(&mut h);
    }
    h.finish() as u32
}

/// No drive is gone because its letter is: none has one.
pub fn letter_present(_letter: char) -> bool {
    true
}

/// Explorer's policy hides nothing here.
pub fn policy_hidden() -> u32 {
    0
}

pub fn mapped_drives() -> Vec<(char, String)> {
    Vec::new()
}

pub fn share_of(_letter: char) -> Option<String> {
    None
}

pub fn set_mapped_label(_share: &str, _label: &str) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(dir: &str, fs: &str, source: &str) -> Mount {
        Mount { dir: dir.into(), fs: fs.into(), source: source.into() }
    }

    #[test]
    fn drives_are_the_root_and_what_a_user_mounted() {
        let all = [
            m("/proc", "proc", "proc"),
            m("/home", "btrfs", "/dev/nvme0n1p2"),
            m("/", "btrfs", "/dev/nvme0n1p2"),
            m("/boot/efi", "vfat", "/dev/nvme0n1p1"),
            m("/snap/core/1", "squashfs", "/dev/loop3"),
            m("/opt/image", "ext4", "/dev/loop4"),
            m("/run/user/1000/gvfs", "fuse.gvfsd-fuse", "gvfsd-fuse"),
            m("/run/media/me/STICK", "vfat", "/dev/sdb1"),
            m("/mnt/nas", "autofs", "systemd-1"),
            m("/mnt/nas", "cifs", "//nas/media"),
            m("/home/me/.cache/app", "ext4", "/dev/sdc1"),
            m("/media/me/Films", "fuseblk", "/dev/sdd1"),
            m("/variety", "ext4", "/dev/sde1"),
        ];
        let dirs: Vec<_> = shown(&all).into_iter().map(|m| m.dir.to_string_lossy().into_owned()).collect();
        assert_eq!(dirs, ["/", "/variety", "/mnt/nas", "/media/me/Films", "/run/media/me/STICK"]);
        assert_eq!(shown(&[m("/", "overlay", "overlay")]).len(), 1, "the root is there whatever it is on");
    }

    #[test]
    fn a_drive_without_a_label_is_named_by_its_folder_or_share() {
        assert_eq!(name_of(&m("/", "ext4", "/dev/sda1")), "");
        assert_eq!(name_of(&m("/media/me/Films", "ext4", "/dev/sdb1")), "Films");
        assert_eq!(name_of(&m("/mnt/a", "cifs", "//nas/media/")), "media (nas)");
        assert_eq!(name_of(&m("/mnt/a", "nfs4", "srv:/export/films")), "films (srv)");
        assert_eq!(name_of(&m("/mnt/a", "fuse.sshfs", "me@host:/data")), "data (host)");
        for odd in ["", "//", "//nas", "//nas/", "srv:/", ":/x", "@:/x"] {
            assert_eq!(name_of(&m("/mnt/a", "cifs", odd)), "a", "{odd:?}");
        }
    }

    #[test]
    fn labels_are_read_as_udev_writes_them() {
        assert_eq!(unescape(r"My\x20Disk"), "My Disk");
        assert_eq!(unescape(r"caf\xc3\xa9"), "café");
        for odd in [r"a\x2", r"a\xzz", r"a\", r"\x+1", "é"] {
            assert_eq!(unescape(odd), odd);
        }
    }

    #[test]
    fn the_bus_is_told_by_the_devices_folder() {
        let b = |p: &str| bus(Path::new(p));
        assert_eq!(b("/sys/devices/pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0/block/sda"), Some(Bus::Sata));
        assert_eq!(b("/sys/devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0/block/sdb"), Some(Bus::Usb));
        assert_eq!(b("/sys/devices/pci0000:00/0000:01:00.0/nvme/nvme0/nvme0n1"), Some(Bus::Nvme));
        assert_eq!(b("/sys/devices/virtual/block/zram0"), None);
    }

    #[test]
    fn this_pcs_root_has_a_size() {
        let drives = list_drives();
        let root = drives.iter().find(|d| d.root == Path::new("/")).expect("the root is always there");
        assert!(root.total > 0 && root.free <= root.total, "{root:?}");
        assert_eq!(root.letter, '\0');
        assert_eq!(drive_mask(), drive_mask());
        // (what the disk of the PC the tests run on says is not known; asking must not fail)
        let _ = (disk_kind(Path::new("/")), slow_to_read(Path::new("/proc/self")));
        assert_eq!(disk_kind(Path::new("relative")), DiskKind::Unknown);
    }

    #[test]
    fn fuzz_changed_names_of_disks_and_shares() {
        crate::fuzz::changed_text(&[r"My\x20Disk\xe0\xb8\x81", "//me@nas/media/a", "nas:/export/media"], 5000, |t| {
            unescape(t);
            share_name(t);
        });
    }
}
