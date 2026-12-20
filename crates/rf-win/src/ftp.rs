//! FTP browsing and transfers. The connection itself is `ftp_os`: WinINet on Windows, rf-linux's own on Linux, where this file is
//! compiled too. Locations are `ftp://[user[:pass]@]host[:port]/path` strings;
//! inside the app they travel as `PathBuf`s, so backslashes that `Path::join` adds are
//! normalized here. Blocking: call off the UI thread.

use std::path::Path;

use rf_core::Entry;

use crate::ftp_os::Conn;

/// The port of an address that names none.
const DEFAULT_PORT: u16 = 21;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtpUrl {
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    pub pass: Option<String>,
    /// Always starts with '/', no trailing '/' except for the root.
    pub path: String,
}

pub fn is_ftp(p: &Path) -> bool {
    // byte-safe: never slice inside a multi-byte character (C:\Öğrenci)
    p.to_str().is_some_and(|s| s.len() > 6 && s.as_bytes()[..6].eq_ignore_ascii_case(b"ftp://"))
}

impl FtpUrl {
    pub fn parse(s: &str) -> Option<FtpUrl> {
        let s = s.replace('\\', "/");
        let rest = s.get(..6).filter(|p| p.eq_ignore_ascii_case("ftp://")).map(|_| &s[6..])?;
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (cred, hostport) = match authority.rfind('@') {
            Some(i) => (Some(&authority[..i]), &authority[i + 1..]),
            None => (None, authority),
        };
        let (user, pass) = match cred {
            Some(c) => match c.split_once(':') {
                Some((u, p)) => (Some(u.to_string()), Some(p.to_string())),
                None => (Some(c.to_string()), None),
            },
            None => (None, None),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => (h, p.parse().ok()?),
            _ => (hostport, DEFAULT_PORT),
        };
        if host.is_empty() {
            return None;
        }
        let mut path = path.replace("//", "/");
        while path.len() > 1 && path.ends_with('/') {
            path.pop();
        }
        Some(FtpUrl { host: host.to_string(), port, user, pass, path })
    }
}

/// Lists a remote directory.
pub fn list(url: &str) -> std::io::Result<Vec<Entry>> {
    let u = parsed(url)?;
    let mut conn = Conn::open(&u)?;
    conn.list(&u.path)
}

fn parsed(url: &str) -> std::io::Result<FtpUrl> {
    FtpUrl::parse(url).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, crate::tr::tr("invalid FTP address")))
}

/// `name` inside the remote directory `dir` (a path on the server).
fn join(dir: &str, name: &str) -> String {
    if dir == "/" { format!("/{name}") } else { format!("{dir}/{name}") }
}

/// The address of `name` inside the directory at `dir_url`, with slashes whatever `dir_url` had (`Path::join` adds backslashes).
pub fn child_url(dir_url: &str, name: &str) -> String {
    format!("{}/{name}", dir_url.replace('\\', "/").trim_end_matches('/'))
}

fn failed(what: &str, reason: String) -> std::io::Error {
    std::io::Error::other(format!("{what}: {reason}"))
}

/// Deletes `url`: a file, or a directory with all it holds (the server's own delete; Windows' FTP folder cannot be asked: its delete
/// through the shell's engine answers "No such interface supported", issue 223).
///
/// Only what the listing said is a directory is emptied: a server that answers a file's listing with its folder's must not have the
/// file's neighbours deleted.
pub fn delete(url: &str, is_dir: bool) -> std::io::Result<()> {
    let u = parsed(url)?;
    let mut conn = Conn::open(&u)?;
    delete_on(&mut conn, &u.path, is_dir, 0)
}

fn delete_on(conn: &mut Conn, path: &str, is_dir: bool, depth: u32) -> std::io::Result<()> {
    if !is_dir {
        return conn.delete_file(path).map_err(|e| failed(crate::tr::tr("FTP delete"), e));
    }
    // emptied first (the listing is read whole before anything is deleted: one search at a time on a connection)
    if depth > 64 {
        return Err(std::io::Error::other(crate::tr::tr("FTP delete: folders are too deep")));
    }
    if conn.remove_link(path) {
        return Ok(());
    }
    for e in conn.list(path)? {
        delete_on(conn, &join(path, &e.name), e.is_dir(), depth + 1)?;
    }
    conn.remove_dir(path).map_err(|e| failed(crate::tr::tr("FTP delete"), e))
}

/// Renames `url` to `new_name` in the same directory.
pub fn rename(url: &str, new_name: &str) -> std::io::Result<()> {
    let u = parsed(url)?;
    let mut conn = Conn::open(&u)?;
    let parent = u.path.rsplit_once('/').map_or("/", |(p, _)| if p.is_empty() { "/" } else { p }).to_string();
    conn.rename(&u.path, &join(&parent, new_name)).map_err(|e| failed(crate::tr::tr("FTP rename"), e))
}

/// Makes the directory `name` inside `dir_url`.
pub fn make_dir(dir_url: &str, name: &str) -> std::io::Result<()> {
    let u = parsed(dir_url)?;
    let mut conn = Conn::open(&u)?;
    conn.make_dir(&join(&u.path, name)).map_err(|e| failed(crate::tr::tr("FTP create folder"), e))
}

/// A name from a server that may be made in a local folder: one that cannot step out of it, and that the system can make.
fn safe_leaf_name(name: &str) -> std::io::Result<&str> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.chars().any(|c| matches!(c, '/' | '\\') || c.is_control())
        || (cfg!(windows) && (name.ends_with(['.', ' ']) || name.contains(':')))
    {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("unsafe FTP entry name: {name:?}")));
    }
    let stem = name.split('.').next().unwrap_or(name);
    if cfg!(windows) && matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    ) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("reserved FTP entry name: {name:?}")));
    }
    Ok(name)
}

/// Downloads `url` into the local folder `dest_dir` under its own name: a file, or a directory with all it holds. Returns what was made.
pub fn download_into(url: &str, is_dir: bool, dest_dir: &Path) -> std::io::Result<std::path::PathBuf> {
    let u = parsed(url)?;
    let raw_name = u.path.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("ftp");
    let name = safe_leaf_name(raw_name)?.to_string();
    let mut conn = Conn::open(&u)?;
    let local = dest_dir.join(&name);
    fetch(&mut conn, &u.path, is_dir, &local, 0)?;
    Ok(local)
}

fn fetch(conn: &mut Conn, path: &str, is_dir: bool, local: &Path, depth: u32) -> std::io::Result<()> {
    if !is_dir {
        return conn.get(path, local).map_err(|e| failed(crate::tr::tr("FTP download"), e));
    }
    if depth > 64 {
        return Err(std::io::Error::other(crate::tr::tr("FTP download: folders are too deep")));
    }
    std::fs::create_dir_all(local)?;
    for e in conn.list(path)? {
        // a name that could step out of the folder or that Windows cannot make is left out, the rest is still downloaded
        // (one odd name on a Linux server, like "notes:1" or "aux.c", used to stop the whole download)
        let Ok(leaf) = safe_leaf_name(&e.name) else {
            log::warn!("ftp download: left out {:?} in {path}", e.name);
            continue;
        };
        fetch(conn, &join(path, leaf), e.is_dir(), &local.join(leaf), depth + 1)?;
    }
    Ok(())
}

/// Uploads the local file or folder `local` into the remote directory `dir_url` (a folder with all it holds; one that is already
/// there is written into).
pub fn upload_tree(local: &Path, dir_url: &str) -> std::io::Result<()> {
    if !local.is_dir() {
        return upload(local, dir_url);
    }
    let name = local.file_name().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, crate::tr::tr("no file name")))?.to_string_lossy().into_owned();
    if let Err(e) = make_dir(dir_url, &name) {
        // (already there: written into; anything else shows when its files fail)
        log::debug!("ftp mkdir {name}: {e}");
    }
    let inner = child_url(dir_url, &name);
    for e in std::fs::read_dir(local)? {
        upload_tree(&e?.path(), &inner)?;
    }
    Ok(())
}

/// Downloads `url` (a file) to `dest`.
pub fn download(url: &str, dest: &Path) -> std::io::Result<()> {
    let u = FtpUrl::parse(url).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, crate::tr::tr("invalid FTP address")))?;
    let mut conn = Conn::open(&u)?;
    conn.get(&u.path, dest).map_err(|e| std::io::Error::other(format!("FTP indirme: {e}")))
}

/// Uploads a local file into the remote directory `dir_url`.
pub fn upload(local: &Path, dir_url: &str) -> std::io::Result<()> {
    let u = FtpUrl::parse(dir_url).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, crate::tr::tr("invalid FTP address")))?;
    let name = local.file_name().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, crate::tr::tr("no file name")))?;
    let mut conn = Conn::open(&u)?;
    let remote_path = if u.path == "/" { format!("/{}", name.to_string_lossy()) } else { format!("{}/{}", u.path, name.to_string_lossy()) };
    conn.put(local, &remote_path).map_err(|e| std::io::Error::other(crate::tr::tr("FTP upload: {error}").replace("{error}", &e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_address_has_slashes_whatever_the_folder_had() {
        assert_eq!(child_url(r"ftp://h:21\DCIM", "a b.jpg"), "ftp://h:21/DCIM/a b.jpg");
        assert_eq!(child_url("ftp://h/", "x"), "ftp://h/x");
        assert_eq!(join("/", "x"), "/x");
        assert_eq!(join("/a", "x"), "/a/x");
    }

    #[test]
    fn parse_urls() {
        let u = FtpUrl::parse("ftp://user:pw@example.com:2121/pub/dir/").unwrap();
        assert_eq!((u.host.as_str(), u.port, u.user.as_deref(), u.pass.as_deref(), u.path.as_str()), ("example.com", 2121, Some("user"), Some("pw"), "/pub/dir"));
        let u = FtpUrl::parse(r"ftp://example.com\pub\x").unwrap();
        assert_eq!((u.port, u.path.as_str(), u.user), (21, "/pub/x", None));
        assert_eq!(FtpUrl::parse("ftp://h").unwrap().path, "/");
        assert!(FtpUrl::parse("http://h").is_none());
        assert!(is_ftp(Path::new("FTP://h/x")));
        assert!(!is_ftp(Path::new(r"C:\Öğrenci")));
        assert!(!is_ftp(Path::new(r"C:\aaç")));
    }

    #[test]
    fn safe_leaf_name_rejects_traversal_and_reserved_names() {
        assert_eq!(safe_leaf_name("report.pdf").unwrap(), "report.pdf");
        assert_eq!(safe_leaf_name("my folder").unwrap(), "my folder");
        for bad in ["", ".", "..", "a/b", r"a\b", r"..\..\evil", "a\0b"] {
            assert!(safe_leaf_name(bad).is_err(), "expected {bad:?} to be rejected");
        }
        for windows in ["C:evil", "CON", "nul.txt", "foo.", "foo "] {
            assert_eq!(safe_leaf_name(windows).is_err(), cfg!(windows), "{windows:?} is a name like any other elsewhere");
        }
    }

    /// Needs a local server: `python -m pyftpdlib -p 2121 -d <dir>` and RF_FTP_TEST=ftp://127.0.0.1:2121
    #[test]
    fn live_server() {
        let Ok(base) = std::env::var("RF_FTP_TEST") else { return };
        let entries = list(&base).expect("list");
        eprintln!("{:?}", entries.iter().map(|e| e.name.to_string()).collect::<Vec<_>>());
        assert!(!entries.is_empty());
        let file = entries.iter().find(|e| !e.is_dir()).expect("a file");
        let dest = std::env::temp_dir().join(format!("rf-ftp-{}", file.name));
        download(&format!("{base}/{}", file.name), &dest).expect("download");
        assert_eq!(std::fs::metadata(&dest).unwrap().len(), file.size);
        let _ = std::fs::remove_file(dest);
    }
}
