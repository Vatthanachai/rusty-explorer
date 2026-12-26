//! Network locations, with rf-win's names. The servers opened in the desktop's own Files are folders here (gvfs mounts them), and the
//! link of this computer is read from the kernel. A server's shares are asked for in `smb`. Blocking.

use std::path::{Path, PathBuf};

/// `\\server` or `\\server\` (no share part), or `smb://server`: `Some("server")`.
pub fn server_root(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    let rest = match s.get(..6) {
        Some(p) if p.eq_ignore_ascii_case("smb://") => &s[6..],
        _ => s.strip_prefix(r"\\")?,
    };
    if rest.starts_with(['?', '.']) {
        return None;
    }
    let rest = rest.trim_end_matches(['\\', '/']);
    (!rest.is_empty() && !rest.contains(['\\', '/'])).then(|| rest.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    pub remark: String,
}

/// (rf-app opens a server through `smb` itself, which also says whether it wants a password)
pub fn shares(server: &str) -> std::io::Result<Vec<Share>> {
    crate::smb::shares(server).map_err(|e| std::io::Error::other(format!("{e:?}")))
}

/// A folder gvfs shows a server's place at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// The folder itself, and what to call it: the share, else the server.
    pub root: PathBuf,
    pub name: String,
    /// The place of a Windows server (`\\nas`), whose shares can be listed.
    pub server: Option<PathBuf>,
}

/// The opened place `path` is in, by its name alone. Pure.
pub fn opened(path: &Path) -> Option<Opened> {
    let root = path.ancestors().find(|a| a.parent().and_then(Path::file_name).is_some_and(|n| n == "gvfs"))?;
    let folder = root.file_name()?.to_str()?;
    gvfs_name(folder)?;
    let share = fact(folder, "share");
    let server = fact(folder, "server").filter(|_| folder.starts_with("smb-share:")).and_then(|s| crate::smb::place(&format!(r"\\{s}")));
    Some(Opened { root: root.to_path_buf(), name: share.or_else(|| gvfs_name(folder))?, server })
}

/// One fact of a gvfs folder's name (`smb-share:server=nas,share=media`). Pure.
fn fact(folder: &str, key: &str) -> Option<String> {
    let (_, facts) = folder.split_once(':')?;
    facts.split(',').filter_map(|f| f.split_once('=')).find(|(k, v)| *k == key && !v.is_empty()).map(|(_, v)| unescape(v))
}

/// The servers the user opened in the desktop's Files: (display name, folder).
pub fn network_shortcuts() -> Vec<(String, PathBuf)> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| opened_in(&PathBuf::from(d).join("gvfs"))).unwrap_or_default()
}

fn opened_in(gvfs: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(gvfs) else { return Vec::new() };
    let mut out: Vec<(String, PathBuf)> = rd.flatten().filter_map(|e| Some((gvfs_name(e.file_name().to_str()?)?, e.path()))).collect();
    out.sort_by(|a, b| rf_core::sort::natural_cmp(&a.0, &b.0));
    out
}

/// `smb-share:server=nas,share=media` → `media (nas)`, `sftp:host=example.com,user=me` → `example.com`. `None` for what is not on the
/// network (a phone, a camera). Pure.
fn gvfs_name(folder: &str) -> Option<String> {
    let (kind, _) = folder.split_once(':')?;
    if !matches!(kind, "smb-share" | "sftp" | "ftp" | "ftps" | "dav" | "davs" | "nfs" | "afp-volume" | "google-drive" | "onedrive") {
        return None;
    }
    let fact = |key: &str| fact(folder, key);
    let host = fact("server").or_else(|| fact("host"))?;
    Some(match fact("share").or_else(|| fact("volume")) {
        Some(share) => format!("{share} ({host})"),
        None => host,
    })
}

/// gvfs writes a character that would end a fact as `%2C`. Pure.
pub(crate) fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    let hex = |at: usize| b.get(at).and_then(|c| (*c as char).to_digit(16));
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Windows' "Map network drive" window; there is none here.
pub fn map_drive_dialog(_owner: isize) {
    log::info!("network: no window to map a drive on Linux");
}

/// Windows' "Disconnect network drive" window; there is none here.
pub fn disconnect_drive_dialog(_owner: isize) {
    log::info!("network: no window to disconnect a drive on Linux");
}

/// What a network link is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkType {
    Wifi,
    Ethernet,
    Other,
}

/// The link this machine reaches the network over: its kind and rate in Mbit/s. `None` without a route or a rate: most Wi-Fi drivers
/// tell no rate in `/sys`, so a computer on Wi-Fi may have none.
pub fn lan_link() -> Option<(LinkType, u32)> {
    let name = default_interface(&std::fs::read_to_string("/proc/net/route").ok()?)?;
    link_at(&Path::new("/sys/class/net").join(name))
}

/// The interface of the default route with the lowest metric. Pure.
fn default_interface(routes: &str) -> Option<String> {
    let route = |line: &str| {
        // Iface Destination Gateway Flags RefCnt Use Metric Mask
        let f: Vec<&str> = line.split_whitespace().collect();
        let up = u32::from_str_radix(f.get(3)?, 16).ok()? & 1 != 0;
        let everywhere = *f.get(1)? == "00000000" && *f.get(7)? == "00000000";
        // (the name becomes part of a path)
        if !up || !everywhere || f[0].contains('/') || f[0] == ".." {
            return None;
        }
        Some((f[6].parse::<u32>().ok()?, f[0].to_string()))
    };
    routes.lines().skip(1).filter_map(route).min_by_key(|(metric, _)| *metric).map(|(_, name)| name)
}

fn link_at(dir: &Path) -> Option<(LinkType, u32)> {
    let number = |file: &str| std::fs::read_to_string(dir.join(file)).ok()?.trim().parse::<i64>().ok();
    let kind = if dir.join("wireless").exists() || dir.join("phy80211").exists() {
        LinkType::Wifi
    } else if number("type") == Some(1) && dir.join("device").exists() {
        // (ARPHRD_ETHER with hardware behind it: a bridge or a tunnel also says 1)
        LinkType::Ethernet
    } else {
        LinkType::Other
    };
    // (-1: not known)
    let mbps = number("speed").and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0)?;
    Some((kind, mbps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_root_parsing() {
        for (path, server) in [(r"\\nas", "nas"), (r"\\nas\", "nas"), ("smb://nas", "nas"), ("SMB://nas.local/", "nas.local")] {
            assert_eq!(server_root(Path::new(path)).as_deref(), Some(server), "{path}");
        }
        for path in [r"\\nas\share", r"\\?\C:\x", "smb://nas/share", "smb://", r"\\", "/home/me", "/", "ğğğğ", "ftp://nas"] {
            assert_eq!(server_root(Path::new(path)), None, "{path}");
        }
    }

    #[test]
    fn the_names_of_opened_servers() {
        assert_eq!(gvfs_name("smb-share:server=nas,share=media").as_deref(), Some("media (nas)"));
        assert_eq!(gvfs_name("smb-share:server=nas,share=a%2Cb%20c,user=me").as_deref(), Some("a,b c (nas)"));
        assert_eq!(gvfs_name("sftp:host=example.com,user=me").as_deref(), Some("example.com"));
        assert_eq!(gvfs_name("ftp:host=h%").as_deref(), Some("h%"), "an escape cut short stays");
        for other in ["", "mtp:host=Phone", "smb-share:", "smb-share:share=x", "sftp:host=", "notes"] {
            assert_eq!(gvfs_name(other), None, "{other}");
        }
        let d = std::env::temp_dir().join(format!("rf-linux-gvfs-{}", std::process::id()));
        for f in ["sftp:host=z", "smb-share:server=nas,share=media", "mtp:host=Phone"] {
            std::fs::create_dir_all(d.join(f)).unwrap();
        }
        let got = opened_in(&d);
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(got, [("media (nas)".to_string(), d.join("smb-share:server=nas,share=media")), ("z".to_string(), d.join("sftp:host=z"))]);
        assert!(opened_in(&d).is_empty(), "no gvfs");
    }

    #[test]
    fn the_opened_place_of_a_path() {
        let at = "/run/user/1000/gvfs/smb-share:server=nas,share=my%20files,user=me";
        let o = opened(Path::new(&format!("{at}/a/b"))).unwrap();
        assert_eq!((o.root.as_path(), o.name.as_str(), o.server.as_deref()), (Path::new(at), "my files", Some(Path::new(r"\\nas"))));
        let sftp = opened(Path::new("/run/user/1000/gvfs/sftp:host=pi")).unwrap();
        assert_eq!((sftp.name.as_str(), sftp.server), ("pi", None));
        for other in ["/run/user/1000/gvfs", "/run/user/1000/gvfs/mtp:host=Phone/a", "/home/me/smb-share:server=nas,share=x", "/", ""] {
            assert_eq!(opened(Path::new(other)), None, "{other}");
        }
    }

    #[test]
    fn the_default_route() {
        let head = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n";
        let line = |name: &str, to: &str, flags: &str, metric: u32, mask: &str| format!("{name}\t{to}\t0101A8C0\t{flags}\t0\t0\t{metric}\t{mask}\t0\t0\t0\n");
        let routes = [
            head.to_string(),
            line("wlan0", "00000000", "0003", 600, "00000000"),
            line("eth0", "00000000", "0003", 100, "00000000"),
            line("eth1", "0001A8C0", "0001", 0, "00FFFFFF"),
            line("down0", "00000000", "0002", 1, "00000000"),
            line("../x", "00000000", "0003", 1, "00000000"),
        ]
        .concat();
        assert_eq!(default_interface(&routes).as_deref(), Some("eth0"));
        for none in ["", head, "x\ny\n", "h\neth0 00000000 0 zz 0 0 0 00000000\n", "h\neth0 00000000 0 0003 0 0 x 00000000\n"] {
            assert_eq!(default_interface(none), None, "{none:?}");
        }
    }

    #[test]
    fn the_rate_of_a_link() {
        let d = std::env::temp_dir().join(format!("rf-linux-link-{}", std::process::id()));
        std::fs::create_dir_all(d.join("device")).unwrap();
        std::fs::write(d.join("type"), "1\n").unwrap();
        std::fs::write(d.join("speed"), "2500\n").unwrap();
        let wired = link_at(&d);
        std::fs::create_dir(d.join("wireless")).unwrap();
        let wifi = link_at(&d);
        std::fs::write(d.join("speed"), "-1\n").unwrap();
        let unknown = link_at(&d);
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!((wired, wifi, unknown), (Some((LinkType::Ethernet, 2500)), Some((LinkType::Wifi, 2500)), None));
        assert_eq!(link_at(&d), None);
        // the real one: whatever it is, reading it does not fail
        let _ = lan_link();
    }

    #[test]
    fn fuzz_changed_names_and_routes() {
        crate::fuzz::changed_text(&["smb-share:server=nas,share=a%2Cb,user=me", "sftp:host=example.com,user=me"], 5000, |t| {
            gvfs_name(t);
            fact(t, "server");
        });
        let routes = "Iface Destination Gateway Flags RefCnt Use Metric Mask MTU Window IRTT\neth0 00000000 0100A8C0 0003 0 0 100 00000000 0 0 0\nwlan0 00000000 0100A8C0 0003 0 0 600 00000000 0 0 0\n";
        crate::fuzz::changed_text(&[routes], 5000, |t| assert!(default_interface(t).is_none_or(|n| !n.contains('/') && n != "..")));
    }
}
