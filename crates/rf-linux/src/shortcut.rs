//! rf-win's `shortcut`. A Linux shortcut is a symbolic link (what the desktop's own file managers make for "Make Link"), so
//! `create` makes one and `resolve` follows one. A `.lnk` that came from Windows (a USB stick, a shared drive) is read here too,
//! from its bytes ([MS-SHLLINK]), so its target, arguments and folder can be shown; it is never written. A target the link names
//! relative to itself is found next to the link, which is how a shortcut on a stick still points at its file.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcutInfo {
    /// Empty when the target is not a file-system path (e.g. a Control Panel item).
    pub target: PathBuf,
    pub args: String,
    pub working_dir: PathBuf,
    /// Icon file ("" = use the target's icon) and its resource index.
    pub icon: String,
    pub icon_index: i32,
}

/// What the Shortcut tab shows and edits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    pub target: String,
    pub args: String,
    pub working_dir: String,
    pub comment: String,
    /// SW_SHOWNORMAL (1), SW_SHOWMAXIMIZED (3) or SW_SHOWMINNOACTIVE (7).
    pub show: i32,
    pub hotkey: u16,
    pub icon: String,
    pub icon_index: i32,
    pub run_as_admin: bool,
}

/// The name a new shortcut gets in a folder. A symbolic link needs no extension (rf-win's adds `.lnk`).
pub fn file_name(base: &str) -> String {
    base.to_string()
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Reads a symbolic link, or a `.lnk` from Windows.
pub fn resolve(path: &Path) -> anyhow::Result<ShortcutInfo> {
    if is_symlink(path) {
        let raw = std::fs::read_link(path)?;
        let target = match path.parent() {
            Some(dir) if raw.is_relative() => dir.join(&raw),
            _ => raw,
        };
        let working_dir = if target.is_dir() { target.clone() } else { target.parent().map(Path::to_path_buf).unwrap_or_default() };
        return Ok(ShortcutInfo { target, working_dir, ..Default::default() });
    }
    let l = lnk::read(path)?;
    let target = l.target_on_disk(path);
    Ok(ShortcutInfo {
        target,
        args: l.args,
        working_dir: PathBuf::from(l.working_dir),
        icon: l.icon,
        icon_index: l.icon_index,
    })
}

/// Creates (or replaces) a symbolic link at `link_path` to `target`. Made under a passing name and renamed over the old one, so
/// nobody sees a moment without it.
pub fn create(link_path: &Path, target: &Path) -> anyhow::Result<()> {
    let name = link_path.file_name().ok_or_else(|| anyhow::anyhow!("a shortcut needs a name"))?;
    let mut temp = name.to_os_string();
    temp.push(format!(".rf-link-{}", std::process::id()));
    let temp = link_path.with_file_name(temp);
    let _ = std::fs::remove_file(&temp);
    std::os::unix::fs::symlink(target, &temp)?;
    if let Err(e) = std::fs::rename(&temp, link_path) {
        let _ = std::fs::remove_file(&temp);
        return Err(e.into());
    }
    Ok(())
}

/// Everything the Shortcut tab shows. A symbolic link has only its target.
pub fn details(path: &Path) -> anyhow::Result<Details> {
    if is_symlink(path) {
        let i = resolve(path)?;
        return Ok(Details {
            target: i.target.to_string_lossy().into_owned(),
            working_dir: i.working_dir.to_string_lossy().into_owned(),
            show: 1,
            ..Default::default()
        });
    }
    let l = lnk::read(path)?;
    Ok(Details {
        target: l.target.clone(),
        args: l.args,
        working_dir: l.working_dir,
        comment: l.name,
        show: l.show,
        hotkey: l.hotkey,
        icon: l.icon,
        icon_index: l.icon_index,
        run_as_admin: l.run_as_admin,
    })
}

/// A symbolic link takes a new target; nothing else of it can change. A `.lnk` from Windows is not written on Linux.
pub fn save(path: &Path, d: &Details) -> anyhow::Result<()> {
    anyhow::ensure!(is_symlink(path), "a Windows shortcut is not changed on Linux");
    let now = details(path)?;
    if !d.target.is_empty() && d.target != now.target {
        create(path, Path::new(&d.target))?;
    }
    Ok(())
}

/// "Ctrl + Alt + K" text for a hotkey as a `.lnk` stores it (empty for 0).
pub fn hotkey_text(hotkey: u16) -> String {
    rf_core::hotkey::text(hotkey)
}

/// The parts of a Windows `.lnk` ([MS-SHLLINK]) the app shows. Every length is checked against the file; a file that does not
/// add up is an error, never a panic.
mod lnk {
    use std::path::{Path, PathBuf};

    /// A `.lnk` is a few kilobytes; anything far bigger is not one.
    const MAX: u64 = 1 << 20;
    const HEADER: usize = 0x4C;
    const CLSID: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    const HAS_ID_LIST: u32 = 0x1;
    const HAS_LINK_INFO: u32 = 0x2;
    const HAS_NAME: u32 = 0x4;
    const HAS_RELATIVE_PATH: u32 = 0x8;
    const HAS_WORKING_DIR: u32 = 0x10;
    const HAS_ARGUMENTS: u32 = 0x20;
    const HAS_ICON: u32 = 0x40;
    const IS_UNICODE: u32 = 0x80;
    const RUN_AS_USER: u32 = 0x2000;

    #[derive(Debug, Default, PartialEq, Eq)]
    pub struct Lnk {
        /// The path as the link stores it (a Windows path, `C:\…` or `\\server\share\…`); "" for a non-file item.
        pub target: String,
        /// The target relative to the link (`..\docs\a.txt`), when it stores one.
        pub relative: String,
        pub name: String,
        pub working_dir: String,
        pub args: String,
        pub icon: String,
        pub icon_index: i32,
        pub show: i32,
        pub hotkey: u16,
        pub run_as_admin: bool,
    }

    impl Lnk {
        /// Where the target is on this disk: the relative path from the link's folder when that is there, else the stored path
        /// as it is (a Windows path, which the callers' "is it there" checks turn away).
        pub fn target_on_disk(&self, link: &Path) -> PathBuf {
            if !self.relative.is_empty()
                && let Some(dir) = link.parent()
            {
                let near = dir.join(self.relative.replace('\\', "/"));
                if near.exists() {
                    return near;
                }
            }
            PathBuf::from(&self.target)
        }
    }

    fn u16_at(b: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
    }

    fn u32_at(b: &[u8], at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
    }

    /// A NUL-ended string of bytes (the system code page: read as UTF-8, else Latin-1, which is right for plain ASCII paths).
    fn ansi_z(b: &[u8], at: usize) -> Option<String> {
        let rest = b.get(at..)?;
        let s = &rest[..rest.iter().position(|&c| c == 0)?];
        Some(std::str::from_utf8(s).map(str::to_string).unwrap_or_else(|_| s.iter().map(|&c| c as char).collect()))
    }

    fn wide_z(b: &[u8], at: usize) -> Option<String> {
        let rest = b.get(at..)?;
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
        // (the end must be in the file: a string that runs off it is broken)
        (units.len() * 2 + 2 <= rest.len()).then(|| String::from_utf16_lossy(&units))
    }

    pub fn read(path: &Path) -> anyhow::Result<Lnk> {
        let m = std::fs::metadata(path)?;
        // (a named pipe would never answer)
        anyhow::ensure!(m.is_file(), "not a shortcut: no file");
        anyhow::ensure!(m.len() <= MAX, "not a shortcut: too big");
        parse(&std::fs::read(path)?).ok_or_else(|| anyhow::anyhow!("not a Windows shortcut, or a broken one"))
    }

    pub fn parse(b: &[u8]) -> Option<Lnk> {
        if u32_at(b, 0)? as usize != HEADER || b.get(4..20)? != CLSID {
            return None;
        }
        let flags = u32_at(b, 0x14)?;
        let mut l = Lnk {
            icon_index: u32_at(b, 0x38)? as i32,
            show: u32_at(b, 0x3C)? as i32,
            hotkey: u16_at(b, 0x40)?,
            run_as_admin: flags & RUN_AS_USER != 0,
            ..Default::default()
        };
        let mut at = HEADER;
        if flags & HAS_ID_LIST != 0 {
            at = at.checked_add(2 + u16_at(b, at)? as usize)?;
        }
        if flags & HAS_LINK_INFO != 0 {
            let size = u32_at(b, at)? as usize;
            let info = b.get(at..at.checked_add(size)?)?;
            l.target = link_info(info).unwrap_or_default();
            at += size;
        }
        let unicode = flags & IS_UNICODE != 0;
        let mut next = |on: bool| -> Option<String> {
            if !on {
                return Some(String::new());
            }
            let n = u16_at(b, at)? as usize;
            let start = at + 2;
            let s = if unicode {
                let raw = b.get(start..start.checked_add(n * 2)?)?;
                at = start + n * 2;
                String::from_utf16_lossy(&raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
            } else {
                let raw = b.get(start..start.checked_add(n)?)?;
                at = start + n;
                String::from_utf8_lossy(raw).into_owned()
            };
            Some(s)
        };
        l.name = next(flags & HAS_NAME != 0)?;
        l.relative = next(flags & HAS_RELATIVE_PATH != 0)?;
        l.working_dir = next(flags & HAS_WORKING_DIR != 0)?;
        l.args = next(flags & HAS_ARGUMENTS != 0)?;
        l.icon = next(flags & HAS_ICON != 0)?;
        Some(l)
    }

    /// The target in the LinkInfo block: a local path (`C:\…`) or a share and the rest of the path (`\\server\share` + `…`).
    fn link_info(info: &[u8]) -> Option<String> {
        let header = u32_at(info, 4)? as usize;
        let flags = u32_at(info, 8)?;
        let unicode_offsets = header >= 0x24;
        let suffix = if unicode_offsets && u32_at(info, 0x20)? != 0 {
            wide_z(info, u32_at(info, 0x20)? as usize)?
        } else {
            ansi_z(info, u32_at(info, 0x18)? as usize).unwrap_or_default()
        };
        if flags & 0x1 != 0 {
            let base = if unicode_offsets && u32_at(info, 0x1C)? != 0 {
                wide_z(info, u32_at(info, 0x1C)? as usize)?
            } else {
                ansi_z(info, u32_at(info, 0x10)? as usize)?
            };
            return Some(base + &suffix);
        }
        if flags & 0x2 != 0 {
            let net = u32_at(info, 0x14)? as usize;
            let name = ansi_z(info, net.checked_add(u32_at(info, net + 8)? as usize)?)?;
            return Some(if suffix.is_empty() { name } else { format!("{name}\\{suffix}") });
        }
        None
    }

    #[cfg(test)]
    pub(super) mod build {
        //! A `.lnk` written by hand, for the tests: Unicode strings, a LinkInfo with a local path.
        pub fn lnk(target: &str, relative: &str, args: &str, working_dir: &str, run_as_admin: bool) -> Vec<u8> {
            let mut b = vec![0u8; super::HEADER];
            b[0] = 0x4C;
            b[4..20].copy_from_slice(&super::CLSID);
            let mut flags = super::HAS_LINK_INFO | super::IS_UNICODE | super::HAS_RELATIVE_PATH | super::HAS_WORKING_DIR | super::HAS_ARGUMENTS;
            if run_as_admin {
                flags |= super::RUN_AS_USER;
            }
            b[0x14..0x18].copy_from_slice(&flags.to_le_bytes());
            b[0x3C..0x40].copy_from_slice(&3u32.to_le_bytes());
            b[0x40..0x42].copy_from_slice(&0x0646u16.to_le_bytes());
            // LinkInfo: 0x1C header, a VolumeID of 0x10 bytes, then the ANSI base path and an empty suffix
            let mut info = vec![0u8; 0x1C];
            let volume = 0x1Cu32;
            let base = volume + 0x10;
            let path = target.as_bytes();
            let suffix = base + path.len() as u32 + 1;
            info[4..8].copy_from_slice(&0x1Cu32.to_le_bytes());
            info[8..12].copy_from_slice(&1u32.to_le_bytes());
            info[12..16].copy_from_slice(&volume.to_le_bytes());
            info[16..20].copy_from_slice(&base.to_le_bytes());
            info[24..28].copy_from_slice(&suffix.to_le_bytes());
            let mut vol = vec![0u8; 0x10];
            vol[0..4].copy_from_slice(&0x10u32.to_le_bytes());
            info.extend_from_slice(&vol);
            info.extend_from_slice(path);
            info.extend_from_slice(&[0, 0]);
            let n = info.len() as u32;
            info[0..4].copy_from_slice(&n.to_le_bytes());
            b.extend_from_slice(&info);
            for s in [relative, working_dir, args] {
                let w: Vec<u16> = s.encode_utf16().collect();
                b.extend_from_slice(&(w.len() as u16).to_le_bytes());
                for u in w {
                    b.extend_from_slice(&u.to_le_bytes());
                }
            }
            b
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-shortcut-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_shortcut_is_a_symbolic_link_and_can_be_pointed_elsewhere() {
        let d = temp("link");
        std::fs::create_dir_all(d.join("docs")).unwrap();
        std::fs::write(d.join("a.txt"), b"x").unwrap();
        let link = d.join(file_name("a.txt - Shortcut"));
        create(&link, &d.join("a.txt")).unwrap();
        let i = resolve(&link).unwrap();
        assert_eq!(i.target, d.join("a.txt"));
        assert_eq!(i.working_dir, d);
        // created again over itself: replaced, and no passing name is left behind
        create(&link, &d.join("docs")).unwrap();
        assert_eq!(resolve(&link).unwrap().working_dir, d.join("docs"));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 3);
        let mut det = details(&link).unwrap();
        assert_eq!(det.show, 1);
        det.target = d.join("a.txt").to_string_lossy().into_owned();
        save(&link, &det).unwrap();
        assert_eq!(resolve(&link).unwrap().target, d.join("a.txt"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_named_pipe_called_lnk_is_not_waited_for() {
        let d = temp("pipe");
        let pipe = d.join("a.lnk");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(resolve(&pipe).is_err()));
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(true));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_windows_shortcut_is_read_and_its_relative_target_found_next_to_it() {
        let d = temp("lnk");
        std::fs::create_dir_all(d.join("docs")).unwrap();
        std::fs::write(d.join("docs/report.txt"), b"x").unwrap();
        let lnk = d.join("Report.lnk");
        std::fs::write(&lnk, lnk::build::lnk(r"E:\docs\report.txt", r".\docs\report.txt", "--open \"a b\"", r"E:\docs", true)).unwrap();
        let i = resolve(&lnk).unwrap();
        assert_eq!(i.target, d.join("./docs/report.txt"));
        assert_eq!(i.args, "--open \"a b\"");
        let det = details(&lnk).unwrap();
        assert_eq!(det.target, r"E:\docs\report.txt");
        assert_eq!(det.working_dir, r"E:\docs");
        assert_eq!((det.show, det.run_as_admin), (3, true));
        assert_eq!(hotkey_text(det.hotkey), "Ctrl + Alt + F");
        assert!(save(&lnk, &det).is_err(), "a .lnk is never written");
        // its relative target gone: the stored Windows path, which is not there
        std::fs::remove_file(d.join("docs/report.txt")).unwrap();
        assert_eq!(resolve(&lnk).unwrap().target, PathBuf::from(r"E:\docs\report.txt"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn broken_shortcuts_are_errors() {
        let good = lnk::build::lnk(r"C:\a.txt", "", "", "", false);
        assert!(lnk::parse(&good).is_some());
        for cut in [0, 10, 0x4C, 0x60, good.len() - 1] {
            assert!(lnk::parse(&good[..cut]).is_none(), "cut at {cut}");
        }
        let mut wrong = good.clone();
        wrong[4] = 9;
        assert!(lnk::parse(&wrong).is_none(), "not the shortcut class");
        // a LinkInfo that claims to be huge
        let mut huge = good.clone();
        huge[0x4C..0x50].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(lnk::parse(&huge).is_none());
        let d = temp("broken");
        std::fs::write(d.join("x.lnk"), b"hello").unwrap();
        assert!(resolve(&d.join("x.lnk")).is_err());
        assert!(resolve(&d.join("missing.lnk")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A `.lnk` comes from anywhere: a USB stick, a download.
    #[test]
    fn fuzz_a_changed_windows_shortcut() {
        let whole = lnk::build::lnk(r"C:\a\b.txt", r"..\b.txt", "--x", r"C:\a", true);
        crate::fuzz::changed(&[&whole], 20_000, |b| {
            if let Some(l) = lnk::parse(b) {
                let read = l.target.len() + l.name.len() + l.relative.len() + l.working_dir.len() + l.args.len() + l.icon.len();
                assert!(read <= b.len() * 8, "{read} bytes of text out of {}", b.len());
            }
        });
    }
}
