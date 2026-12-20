//! What a drive and the disk under it are, and the mask of drive letters: the part of `drives` that asks Windows nothing. rf-linux
//! compiles this file too.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Optical,
    RamDisk,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Drive {
    /// "C:\", or the folder it is mounted on (Linux).
    pub root: PathBuf,
    /// `'\0'` on Linux.
    pub letter: char,
    pub label: String,
    pub kind: DriveKind,
    pub total: u64,
    pub free: u64,
    pub fs: String,
    /// A fixed disk on an outside bus (USB, FireWire, SD): an external hard disk or SSD. Windows calls it fixed, not removable, and
    /// File Explorer still offers to eject it (discussion 762: the eject button was missing for external hard disks).
    pub external: bool,
    /// A removable drive with nothing in it (an empty slot of a card reader): Windows answers "the device is not ready".
    pub no_media: bool,
}

impl Drive {
    pub fn display_name(&self) -> String {
        let label = if self.label.is_empty() {
            match self.kind {
                DriveKind::Removable => crate::tr::tr("USB Drive"),
                DriveKind::Network => crate::tr::tr("Network Drive"),
                DriveKind::Optical => crate::tr::tr("DVD Drive"),
                _ => crate::tr::tr("Local Disk"),
            }
            .to_string()
        } else {
            self.label.clone()
        };
        // (a drive of Linux has no letter)
        if self.letter == '\0' { label } else { format!("{label} ({}:)", self.letter) }
    }
    pub fn used_fraction(&self) -> f32 {
        if self.total == 0 { 0.0 } else { 1.0 - self.free as f32 / self.total as f32 }
    }
}

// ---------------------------------------------------------------- masks of letters

/// The bit of a drive letter in a drive mask ('A' is bit 0), in either case; `None` for what is no drive letter.
pub fn letter_bit(letter: char) -> Option<u32> {
    let l = letter.to_ascii_uppercase();
    l.is_ascii_uppercase().then(|| 1u32 << (l as u8 - b'A'))
}

/// The mask of the letters as the settings keep them or a user writes them: "V", "v:", "V:\\". What is no drive letter is skipped.
pub fn mask_of_letters<S: AsRef<str>>(letters: &[S]) -> u32 {
    letters.iter().filter_map(|s| s.as_ref().trim().chars().next().and_then(letter_bit)).fold(0, |m, b| m | b)
}

/// The letters of a mask, A to Z.
pub fn letters_of_mask(mask: u32) -> Vec<char> {
    (0..26u8).filter(|i| mask & (1 << i) != 0).map(|i| (b'A' + i) as char).collect()
}

/// The drives the user hides in rustyfiles (Settings > Files and folders), as a mask. One value for the process, set from the
/// settings whenever they are applied.
static HIDDEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_hidden(mask: u32) {
    HIDDEN.store(mask, std::sync::atomic::Ordering::Relaxed);
}

pub fn hidden() -> u32 {
    HIDDEN.load(std::sync::atomic::Ordering::Relaxed)
}

// ---------------------------------------------------------------- the disk

/// How a disk is attached, as Windows' storage stack reports it (`STORAGE_BUS_TYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Nvme,
    Sata,
    Usb,
    Sd,
    Raid,
    Spaces,
    Scsi,
    Virtual,
    Other(u32),
}

impl Bus {
    #[cfg(windows)]
    pub(crate) fn from_raw(v: u32) -> Bus {
        match v {
            17 => Bus::Nvme,
            11 | 3 => Bus::Sata,
            7 => Bus::Usb,
            12 | 13 => Bus::Sd,
            8 => Bus::Raid,
            16 => Bus::Spaces,
            1 | 10 => Bus::Scsi,
            14 | 15 => Bus::Virtual,
            v => Bus::Other(v),
        }
    }
}

/// What the copy engine wants to know about the disk under a drive letter. Every part is `None` when Windows did not say.
#[derive(Debug, Clone, Default)]
pub struct DiskInfo {
    pub bus: Option<Bus>,
    /// The device's product name ("WD Blue SN5000 2TB").
    pub model: Option<String>,
    pub seek_penalty: Option<bool>,
    pub removable: bool,
    /// An NVMe drive's Host Memory Buffer wish, in KiB (preferred, minimum): a drive that asks for one has (almost always) no
    /// DRAM of its own. `Some((0, 0))`: an NVMe drive that asks for none.
    pub host_memory_buffer_kib: Option<(u32, u32)>,
}

impl DiskInfo {
    /// A DRAM-less SSD: an NVMe drive that asks the PC for a host memory buffer.
    pub fn dramless(&self) -> Option<bool> {
        self.host_memory_buffer_kib.map(|(preferred, min)| preferred > 0 || min > 0)
    }
}

/// The kind of disk a path is on, as the copy engine sizes its work for it: how many files it copies at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DiskKind {
    /// A spinning disk (also in a USB enclosure that doesn't say what it holds): one file at a time.
    Hdd,
    /// An SSD on SATA (or another bus that says it has no seek penalty).
    SataSsd,
    /// An NVMe SSD with DRAM of its own.
    NvmeSsd,
    /// An NVMe SSD that borrows the PC's memory (Host Memory Buffer) instead of having DRAM.
    DramlessSsd,
    /// Removable media: a USB stick, a memory card.
    UsbStick,
    /// A network share or a mapped network drive.
    Network,
    /// Windows did not say.
    Unknown,
}

impl DiskKind {
    /// The kinds a person can choose for a drive (Settings › Advanced), in the order they are offered.
    pub const CHOICES: [DiskKind; 6] = [DiskKind::Hdd, DiskKind::SataSsd, DiskKind::NvmeSsd, DiskKind::DramlessSsd, DiskKind::UsbStick, DiskKind::Network];
}

/// The kind a [`DiskInfo`] stands for. A USB enclosure seldom passes a disk's seek penalty on: unknown there means a spinning disk.
pub fn kind_from(i: &DiskInfo) -> DiskKind {
    match (i.seek_penalty, i.bus, i.removable) {
        (Some(true), _, _) => DiskKind::Hdd,
        (_, _, true) => DiskKind::UsbStick,
        (None, Some(Bus::Usb), _) => DiskKind::Hdd,
        (_, Some(Bus::Nvme), _) if i.dramless() == Some(true) => DiskKind::DramlessSsd,
        (_, Some(Bus::Nvme), _) => DiskKind::NvmeSsd,
        (Some(false), _, _) => DiskKind::SataSsd,
        _ => DiskKind::Unknown,
    }
}

#[cfg(test)]
mod disk_kind_tests {
    use super::{Bus, DiskInfo, DiskKind, kind_from};

    #[test]
    fn what_windows_says_becomes_a_kind() {
        let d = |seek, bus, removable, hmb| DiskInfo { seek_penalty: seek, bus, removable, host_memory_buffer_kib: hmb, model: None };
        assert_eq!(kind_from(&d(Some(true), Some(Bus::Sata), false, None)), DiskKind::Hdd);
        assert_eq!(kind_from(&d(None, Some(Bus::Usb), false, None)), DiskKind::Hdd, "a USB enclosure that doesn't say");
        assert_eq!(kind_from(&d(None, Some(Bus::Usb), true, None)), DiskKind::UsbStick);
        assert_eq!(kind_from(&d(Some(false), Some(Bus::Nvme), false, Some((0, 0)))), DiskKind::NvmeSsd);
        assert_eq!(kind_from(&d(Some(false), Some(Bus::Nvme), false, Some((65536, 3292)))), DiskKind::DramlessSsd);
        assert_eq!(kind_from(&d(Some(false), Some(Bus::Sata), false, None)), DiskKind::SataSsd);
        assert_eq!(kind_from(&d(Some(false), Some(Bus::Usb), false, None)), DiskKind::SataSsd, "a USB SSD that says so");
        assert_eq!(kind_from(&d(None, None, false, None)), DiskKind::Unknown);
    }
}

#[cfg(test)]
mod tests {
    use super::{letter_bit, letters_of_mask, mask_of_letters};

    #[test]
    fn hidden_drives_are_a_mask_of_their_letters() {
        assert_eq!(letter_bit('A'), Some(1));
        assert_eq!(letter_bit('c'), Some(4));
        assert_eq!(letter_bit('Z'), Some(1 << 25));
        assert_eq!(letter_bit('1'), None);
        assert_eq!(letter_bit('ç'), None);
        assert_eq!(mask_of_letters(&["V", "c:", " Z:\\ ", "", "9", "é"]), (1 << 21) | 4 | (1 << 25));
        assert_eq!(mask_of_letters::<&str>(&[]), 0);
        assert_eq!(letters_of_mask((1 << 21) | 4 | 1), ['A', 'C', 'V']);
        assert!(letters_of_mask(0).is_empty());
        // back and forth
        let letters: Vec<String> = letters_of_mask(0b1010_0100).into_iter().map(String::from).collect();
        assert_eq!(mask_of_letters(&letters), 0b1010_0100);
    }
}
