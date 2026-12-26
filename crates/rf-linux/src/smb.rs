//! Windows shares on Linux. The desktop's gvfs signs in and mounts, and shows what it mounted as a folder; it is asked through its `gio`
//! program, as a user would in a terminal. An address is held as Windows writes it, `\\server`, with the parts below it as folders of
//! that: `\\server/share/folder`. Everything here waits for a server: never on the interface thread.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::network::{Share, unescape};

/// The longest one question may take. gvfs itself gives a server that does not answer some seconds.
const WAIT: Duration = Duration::from_secs(40);

/// More than any list of shares or computers.
const MOST_BYTES: usize = 1 << 20;

/// Why a place could not be opened.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The server wants a name and a password; `wrong`: it did not take the ones it was given.
    SignIn { wrong: bool },
    Other(String),
}

/// `smb://server/share/a%20b`, `\\server\share\a b` or `\\server/share/a b` as `\\server/share/a b`; `None` for anything else. A
/// password in the address is left out: the address is shown and kept.
pub fn place(text: &str) -> Option<PathBuf> {
    let url = text.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("smb://"));
    let parts: Vec<String> = if url {
        text[6..].split('/').map(unescape).collect()
    } else {
        text.strip_prefix(r"\\")?.split(['\\', '/']).map(str::to_string).collect()
    };
    let mut parts = parts.into_iter().filter(|p| !p.is_empty());
    let server = parts.next()?;
    let server = match server.rsplit_once('@') {
        Some((who, host)) => format!("{}@{host}", who.split(':').next().unwrap_or_default()),
        None => server,
    };
    let odd = |c: char| c.is_control() || c.is_whitespace() || matches!(c, '/' | '\\' | '?' | '#' | '%');
    if server.starts_with(['.', '?', '@']) || server.ends_with('@') || server.contains(odd) {
        return None;
    }
    let mut out = format!(r"\\{server}");
    for p in parts {
        if p == "." || p == ".." || p.contains(['/', '\\', '\0', '\n']) {
            return None;
        }
        out.push('/');
        out.push_str(&p);
    }
    Some(out.into())
}

/// A place taken apart: the server, the share and what is below it. `None` for a server alone.
fn parts(place: &Path) -> Option<(&str, &str, &str)> {
    let (server, rest) = place.to_str()?.strip_prefix(r"\\")?.split_once('/')?;
    let (share, below) = rest.split_once('/').unwrap_or((rest, ""));
    (!server.is_empty() && !share.is_empty()).then_some((server, share, below))
}

/// Whether `p` is a share of a server or a folder in one, by its address. Pure.
pub fn is_share(p: &Path) -> bool {
    parts(p).is_some()
}

fn uri(server: &str, share: &str) -> String {
    let mut out = format!("smb://{server}/");
    for &b in share.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The names and passwords given while the app runs, by server. The desktop stays signed in until the user logs out, so they are asked
/// for once a session, and are written nowhere.
static SIGN_INS: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);

/// The server of a place, as its sign-in is kept under.
pub fn server(place: &Path) -> Option<String> {
    let rest = place.to_str()?.strip_prefix(r"\\")?;
    Some(rest.split(['/', '\\']).next()?.to_lowercase()).filter(|s| !s.is_empty())
}

pub fn set_sign_in(server: &str, user: &str, password: &str) {
    SIGN_INS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(server.to_lowercase(), (user.to_string(), password.to_string()));
}

fn sign_in(server: &str) -> Option<(String, String)> {
    SIGN_INS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&server.to_lowercase()).cloned()
}

fn forget_sign_in(server: &str) {
    if let Some(m) = SIGN_INS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(&server.to_lowercase());
    }
}

/// Opens a share, or a folder in one: the folder of this computer that shows it.
pub fn open(place: &Path) -> Result<PathBuf, Refused> {
    let (server, share, below) = parts(place).ok_or_else(|| Refused::Other("not a share".into()))?;
    let uri = uri(server, share);
    let root = match local_path(&uri) {
        Some(p) => p,
        None => {
            mount(server, &uri)?;
            local_path(&uri).ok_or_else(|| Refused::Other(crate::tr::tr("The desktop opened the share but shows it to its own programs only (gvfs-fuse is missing).").into()))?
        }
    };
    Ok(if below.is_empty() { root } else { root.join(below) })
}

/// Signs out of the share mounted at `root`.
pub fn close(root: &Path) -> anyhow::Result<()> {
    let out = gio(&["mount".as_ref(), "-u".as_ref(), root.as_os_str()], None).map_err(|e| anyhow::anyhow!(e))?;
    anyhow::ensure!(out.ok, "{}", out.said());
    Ok(())
}

/// The shares of a server, without the hidden ones.
pub fn shares(server: &str) -> Result<Vec<Share>, Refused> {
    let uri = format!("smb://{server}/");
    let args = ["list", "-u", "-a", "standard::target-uri", &uri].map(std::ffi::OsStr::new);
    let mut out = gio(&args, None).map_err(Refused::Other)?;
    if !out.ok {
        mount(server, &uri)?;
        out = gio(&args, None).map_err(Refused::Other)?;
    }
    if !out.ok {
        return Err(Refused::Other(out.said()));
    }
    Ok(shares_in(&out.text))
}

/// The shares among the lines of `gio list`. Pure.
fn shares_in(text: &str) -> Vec<Share> {
    let mut out: Vec<Share> = text
        .lines()
        .filter_map(|l| {
            let name = unescape(attribute(l, "standard::target-uri")?.trim_end_matches('/').rsplit('/').next()?);
            // (a name is joined to the server's address)
            let plain = !name.is_empty() && !name.ends_with('$') && !name.contains(['/', '\\', '\0']) && name != "." && name != "..";
            plain.then(|| Share { name, remark: String::new() })
        })
        .collect();
    out.sort_by(|a, b| rf_core::sort::natural_cmp(&a.name, &b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// The computers that announce themselves on the network as sharing folders: the name to show and the server.
pub fn computers() -> Result<Vec<(String, String)>, String> {
    let out = gio(&["list", "-u", "-a", "standard::display-name,standard::target-uri", "network:///"].map(std::ffi::OsStr::new), None)?;
    if !out.ok {
        return Err(out.said());
    }
    Ok(computers_in(&out.text))
}

fn computers_in(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = text
        .lines()
        .filter_map(|l| {
            let place = place(attribute(l, "standard::target-uri")?)?;
            let server = crate::network::server_root(&place)?;
            // (the port every such server has)
            let server = server.strip_suffix(":445").unwrap_or(&server).to_string();
            let name = attribute(l, "standard::display-name").filter(|n| !n.is_empty()).unwrap_or(&server).to_string();
            Some((name, server))
        })
        .collect();
    out.sort_by(|a, b| rf_core::sort::natural_cmp(&a.0, &b.0));
    out.dedup_by(|a, b| a.1 == b.1);
    out
}

/// A fact of a line of `gio list -a`: `address⇥size⇥(type)⇥standard::a=one standard::b=two`. Pure.
fn attribute<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let facts = line.rsplit('\t').next()?;
    let from = facts.find(&format!("{key}="))? + key.len() + 1;
    let rest = &facts[from..];
    Some(rest.find(" standard::").map_or(rest, |to| &rest[..to]))
}

/// The folder gvfs shows a mounted place at.
fn local_path(uri: &str) -> Option<PathBuf> {
    let out = gio(&["info", "-a", "standard::name", uri].map(std::ffi::OsStr::new), None).ok()?;
    let path = out.text.lines().find_map(|l| l.strip_prefix("local path: ")).map(PathBuf::from)?;
    (out.ok && path.is_absolute()).then_some(path)
}

/// Mounts a place: with the name and password given for the server, else as gvfs can by itself (a ticket, or its keyring), else as a
/// guest.
fn mount(server: &str, uri: &str) -> Result<(), Refused> {
    let args = ["mount", uri].map(std::ffi::OsStr::new);
    if let Some((user, password)) = sign_in(server) {
        let out = gio(&args, Some((&user, &password))).map_err(Refused::Other)?;
        if out.mounted() {
            return Ok(());
        }
        if out.asked_again || out.errors.contains("denied") {
            forget_sign_in(server);
            return Err(Refused::SignIn { wrong: true });
        }
        return Err(Refused::Other(out.said()));
    }
    let out = gio(&args, None).map_err(Refused::Other)?;
    if out.mounted() {
        return Ok(());
    }
    if !out.asked {
        return Err(Refused::Other(out.said()));
    }
    let guest = gio(&["mount", "-a", uri].map(std::ffi::OsStr::new), None).map_err(Refused::Other)?;
    if guest.mounted() {
        return Ok(());
    }
    if guest.asked || guest.errors.contains("denied") {
        return Err(Refused::SignIn { wrong: false });
    }
    Err(Refused::Other(guest.said()))
}

struct Answer {
    ok: bool,
    /// It asked for a name or a password.
    asked: bool,
    /// It asked once more after a password: it did not take that one.
    asked_again: bool,
    text: String,
    errors: String,
}

impl Answer {
    fn mounted(&self) -> bool {
        self.ok || self.errors.contains("already mounted")
    }

    /// What it said went wrong, without "gio: smb://server/: " before it.
    fn said(&self) -> String {
        let line = self.errors.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("gio failed");
        line.rsplit_once("/: ").map_or(line, |(_, why)| why).to_string()
    }
}

/// What a line without an end is asking for.
#[derive(Debug, PartialEq, Eq)]
enum Asks {
    User,
    Domain,
    Password,
}

/// The question at the end of what was printed so far (`User [me]: `). Pure.
fn asks(text: &str) -> Option<Asks> {
    let line = text.rsplit('\n').next()?;
    // (the questions come one after the other on one line when the answers are no terminal's)
    let last = line.strip_suffix(": ")?;
    let last = last.rsplit_once(": ").map_or(last, |(_, l)| l);
    match last.split(' ').next()? {
        "User" => Some(Asks::User),
        "Domain" => Some(Asks::Domain),
        "Password" => Some(Asks::Password),
        _ => None,
    }
}

/// Runs the desktop's `gio` in English, answering its questions with `who` once; asked again, it is ended.
fn gio(args: &[&std::ffi::OsStr], who: Option<(&str, &str)>) -> Result<Answer, String> {
    let exe = crate::shell::find_program("gio".as_ref()).ok_or_else(|| crate::tr::tr("Opening a server needs the desktop's gio program (glib2), which is not installed.").to_string())?;
    let mut c = Command::new(exe);
    c.args(args).env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE").stdout(Stdio::piped()).stderr(Stdio::piped());
    c.stdin(if who.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let mut to = child.stdin.take();
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else { return Err("gio: no pipes".into()) };
    let (tx, rx) = std::sync::mpsc::channel();
    let pump = |mut from: Box<dyn Read + Send>, is_err: bool| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n @ 1..) = from.read(&mut buf) {
                if tx.send((is_err, buf[..n].to_vec())).is_err() {
                    break;
                }
            }
        });
    };
    pump(Box::new(out), false);
    pump(Box::new(err), true);
    drop(tx);
    let (user, domain) = match who.map(|w| w.0.split_once('\\').unwrap_or(("", w.0))) {
        Some((domain, user)) => (user, domain),
        None => ("", ""),
    };
    let password = who.map_or("", |w| w.1);
    let until = Instant::now() + WAIT;
    let (mut text, mut errors, mut asked, mut answered) = (Vec::new(), Vec::new(), false, false);
    let (mut asked_again, mut too_much) = (false, false);
    loop {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok((true, b)) => errors.extend(b),
            Ok((false, b)) => {
                text.extend(b);
                let Some(q) = asks(&String::from_utf8_lossy(&text[text.len().saturating_sub(4096)..])) else { continue };
                asked = true;
                let Some(to) = to.as_mut() else { continue };
                if answered {
                    asked_again = true;
                    break;
                }
                let answer = match q {
                    Asks::User => user,
                    Asks::Domain => domain,
                    Asks::Password => {
                        answered = true;
                        password
                    }
                };
                // (a line's end in it would answer the next question too)
                let line = answer.split(['\n', '\r']).next().unwrap_or_default();
                // (closed already: it ended, and says why)
                let _ = to.write_all(format!("{line}\n").as_bytes());
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(crate::tr::tr("The server did not answer").into());
            }
        }
        if text.len() + errors.len() > MOST_BYTES {
            too_much = true;
            break;
        }
    }
    drop(to);
    if asked_again || too_much {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let said = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    // (with nobody to answer it ends the line of its question and goes)
    asked |= said(&text).lines().any(|l| l == "Authentication Required");
    Ok(Answer { ok: status.success(), asked, asked_again, text: said(&text), errors: said(&errors) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_have_one_form() {
        for (typed, held) in [
            ("smb://nas", r"\\nas"),
            ("SMB://nas.local/", r"\\nas.local"),
            ("smb://nas/My%20Files/a%C3%A9/", r"\\nas/My Files/aé"),
            ("smb://me:secret@nas/x", r"\\me@nas/x"),
            (r"\\nas\share\a b", r"\\nas/share/a b"),
            (r"\\nas/share", r"\\nas/share"),
            ("smb://[fe80::1]:445/x", r"\\[fe80::1]:445/x"),
        ] {
            assert_eq!(place(typed).as_deref(), Some(Path::new(held)), "{typed}");
        }
        for other in ["", "smb://", r"\\", r"\\?\C:\x", r"\\.\pipe", "/home", "ftp://nas", "smb://nas/../x", "smb://nas/a%2Fb", "smb://a b/x", "smb://nas/a%00", "smb://me@/x", "smb://@nas/x"] {
            assert_eq!(place(other), None, "{other}");
        }
        assert_eq!(parts(Path::new(r"\\nas/a/b/c")), Some(("nas", "a", "b/c")));
        assert!(is_share(Path::new(r"\\nas/a")) && !is_share(Path::new(r"\\nas")) && !is_share(Path::new("/nas/a")));
        assert_eq!(uri("nas", "My Files é"), "smb://nas/My%20Files%20%C3%A9");
        assert_eq!(server(Path::new(r"\\NAS/a")).as_deref(), Some("nas"));
    }

    #[test]
    fn the_shares_of_a_list() {
        let text = "smb://nas/._print$\t0\t(mountable)\tstandard::target-uri=smb://nas/print%24\n\
                    smb://nas/._open\t0\t(mountable)\tstandard::target-uri=smb://nas/open\n\
                    smb://nas/._My%20Files\t0\t(mountable)\tstandard::target-uri=smb://nas/My%20Files\n\
                    smb://nas/x\t0\t(mountable)\tstandard::target-uri=smb://nas/a%2Fb\n\
                    broken\n\t\t\t\nstandard::target-uri=\n";
        let names: Vec<String> = shares_in(text).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["My Files", "open"]);
    }

    #[test]
    fn the_computers_of_a_list() {
        let text = "network:///a\t0\t(shortcut)\tstandard::display-name=The NAS standard::target-uri=smb://nas.local:445/\n\
                    network:///b\t0\t(shortcut)\tstandard::target-uri=sftp://pi.local:22/\n\
                    network:///c\t0\t(shortcut)\tstandard::display-name=Windows Network standard::target-uri=smb:///\n\
                    network:///d\t0\t(shortcut)\tstandard::target-uri=smb://box/\n";
        let two = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(computers_in(text), [two("box", "box"), two("The NAS", "nas.local")]);
    }

    #[test]
    fn what_gio_asks_for() {
        assert_eq!(asks("Authentication Required\nEnter user and password for “x”:\nUser [ai]: "), Some(Asks::User));
        assert_eq!(asks("User [ai]: Domain [WORKGROUP]: "), Some(Asks::Domain));
        assert_eq!(asks("User [ai]: Domain [WORKGROUP]: Password: "), Some(Asks::Password));
        for no in ["", "Authentication Required\n", "User [ai]:", "Something else: ", "Password: \n"] {
            assert_eq!(asks(no), None, "{no:?}");
        }
    }

    #[test]
    fn what_went_wrong_in_short() {
        let a = |errors: &str| Answer { ok: false, asked: false, asked_again: false, text: String::new(), errors: errors.into() };
        assert_eq!(a("gio: smb://nas/none/: Failed to mount Windows share: No such file or directory\n").said(), "Failed to mount Windows share: No such file or directory");
        assert_eq!(a("").said(), "gio failed");
        assert!(a("gio: smb://nas/x/: Location is already mounted").mounted());
    }

    #[test]
    fn a_sign_in_is_kept_by_server() {
        set_sign_in("Test-Nas", "me", "pw");
        assert_eq!(sign_in("test-nas"), Some(("me".into(), "pw".into())));
        forget_sign_in("TEST-NAS");
        assert_eq!(sign_in("test-nas"), None);
    }

    #[test]
    fn fuzz_changed_addresses_and_answers() {
        crate::fuzz::changed_text(&["smb://me:secret@nas/a%20b/c", r"\\nas\share\a b", r"\\me@nas:4450/share/x"], 10_000, |t| {
            let Some(p) = place(t) else { return };
            let s = p.to_str().unwrap();
            let mut names = s.strip_prefix(r"\\").unwrap().split('/');
            assert!(!names.next().unwrap().contains(['\\', '%', ' ', '\n']), "{s:?}");
            assert!(names.all(|n| !n.is_empty() && n != "." && n != ".." && !n.contains(['\\', '\n', '\0'])), "{s:?}");
            assert_eq!(place(s), Some(p.clone()), "a place is its own address");
            if let Some((server, share, _)) = parts(&p) {
                assert!(uri(server, share).is_ascii() || !server.is_ascii());
            }
        });
        let list = "smb://nas/a%20b/\t0\t(shortcut)\tstandard::display-name=a b standard::target-uri=smb://nas/a%20b/\nsmb://x/\t0\t(x)\tstandard::target-uri=smb://NAS:445/ standard::display-name=The NAS\n";
        crate::fuzz::changed_text(&[list], 5000, |t| {
            assert!(shares_in(t).iter().all(|s| !s.name.is_empty() && s.name != ".." && !s.name.contains(['/', '\\', '\0'])));
            computers_in(t);
            asks(t);
        });
        crate::fuzz::changed_text(&["Authentication Required\nUser [me]: ", "User [me]: Domain [WORKGROUP]: Password: "], 3000, |t| drop(asks(t)));
    }
}
