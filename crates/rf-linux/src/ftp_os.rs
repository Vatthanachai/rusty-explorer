//! FTP's connection on Linux, where the system has none to lend: the protocol itself (RFC 959, passive, with RFC 2428's `EPSV` and
//! RFC 3659's `MLSD`) over std's sockets. What is done with it is `ftp`, rf-win's own file. Blocking.
//!
//! What a server sends is bounded (a line, an answer, a listing) and never trusted with a path: a listed name that holds a "/" is left
//! out, and the data connection always goes to the server itself, whatever address its answer names.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Error, ErrorKind, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rf_core::{Entry, EntryKind, attrs};

use crate::ftp::FtpUrl;
use crate::tr::tr;

const CONNECT_WAIT: Duration = Duration::from_secs(20);
const ANSWER_WAIT: Duration = Duration::from_secs(60);
/// The longest line of an answer, the most lines of one, and the longest listing.
const LINE_MAX: u64 = 8 * 1024;
const LINES_MAX: usize = 1000;
const LISTING_MAX: u64 = 64 * 1024 * 1024;

const DAY_MS: i64 = 86_400_000;

#[derive(Debug)]
struct Answer {
    code: u16,
    text: String,
}

pub(crate) struct Conn {
    control: BufReader<TcpStream>,
    server: IpAddr,
    /// Set once the server said it does not know the command.
    no_epsv: bool,
    no_mlsd: bool,
}

impl Drop for Conn {
    fn drop(&mut self) {
        // (the answer is not waited for)
        let _ = self.control.get_mut().write_all(b"QUIT\r\n");
    }
}

impl Conn {
    pub(crate) fn open(u: &FtpUrl) -> std::io::Result<Conn> {
        Conn::log_in(u).map_err(|e| Error::new(e.kind(), format!("{}: {}", tr("FTP connection"), reason(e))))
    }

    fn log_in(u: &FtpUrl) -> std::io::Result<Conn> {
        let stream = connect(&u.host, u.port)?;
        let server = stream.peer_addr()?.ip();
        let mut c = Conn { control: BufReader::new(stream), server, no_epsv: false, no_mlsd: false };
        let mut hello = c.answer()?;
        // (120: ready in a while, the real greeting follows)
        if hello.code == 120 {
            hello = c.answer()?;
        }
        if hello.code / 100 != 2 {
            return Err(refused(&hello));
        }
        let mut a = c.ask("USER", u.user.as_deref().unwrap_or("anonymous"))?;
        if a.code == 331 {
            let nobody = if u.user.is_none() { "anonymous@" } else { "" };
            a = c.ask("PASS", u.pass.as_deref().unwrap_or(nobody))?;
        }
        if a.code / 100 != 2 {
            return Err(Error::new(ErrorKind::PermissionDenied, format!("{} ({} {})", tr("could not log in"), a.code, a.text)));
        }
        // names in UTF-8 (a server that does not know it answers so, and is left to its own)
        c.ask("OPTS", "UTF8 ON")?;
        c.done("TYPE", "I")?;
        Ok(c)
    }

    pub(crate) fn list(&mut self, path: &str) -> std::io::Result<Vec<Entry>> {
        self.listing(path).map_err(|e| Error::new(e.kind(), tr("FTP listing: {error}").replace("{error}", &reason(e))))
    }

    fn listing(&mut self, path: &str) -> std::io::Result<Vec<Entry>> {
        // (stepped into first: several servers take a space or a "*" in LIST's own argument for something else, and a file's path must
        // not be answered with its folder's entries)
        self.done("CWD", path)?;
        if !self.no_mlsd {
            match self.listing_by("MLSD")? {
                Ok(text) => return Ok(text.lines().filter_map(mlsd_entry).collect()),
                // (not known here)
                Err(a) if matches!(a.code, 500..=504) => self.no_mlsd = true,
                Err(a) => return Err(refused(&a)),
            }
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        match self.listing_by("LIST")? {
            Ok(text) => Ok(text.lines().filter_map(|l| list_entry(l, now)).collect()),
            Err(a) => Err(refused(&a)),
        }
    }

    /// The text `command` answers with, or the server's refusal of it.
    fn listing_by(&mut self, command: &str) -> std::io::Result<Result<String, Answer>> {
        let data = self.data()?;
        let a = self.ask(command, "")?;
        if a.code / 100 != 1 {
            return Ok(Err(a));
        }
        let mut raw = Vec::new();
        data.take(LISTING_MAX + 1).read_to_end(&mut raw)?;
        if raw.len() as u64 > LISTING_MAX {
            return Err(Error::new(ErrorKind::InvalidData, "the listing is too long"));
        }
        self.finished()?;
        Ok(Ok(String::from_utf8_lossy(&raw).into_owned()))
    }

    pub(crate) fn delete_file(&mut self, path: &str) -> Result<(), String> {
        self.done("DELE", path).map_err(reason)
    }

    /// Whether `path`, listed as a directory, was a link and is gone now. MLSD of some servers (pyftpdlib) calls a link to a folder a
    /// folder, and emptying it would delete what it leads to. DELE takes a link away and refuses a real folder, so it is asked first.
    pub(crate) fn remove_link(&mut self, path: &str) -> bool {
        self.done("DELE", path).is_ok()
    }

    pub(crate) fn remove_dir(&mut self, path: &str) -> Result<(), String> {
        // (out of it first: the listing stepped into it, and a server may keep a folder somebody is in)
        self.done("CWD", "/").and_then(|()| self.done("RMD", path)).map_err(reason)
    }

    pub(crate) fn make_dir(&mut self, path: &str) -> Result<(), String> {
        self.done("MKD", path).map_err(reason)
    }

    pub(crate) fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        let a = self.ask("RNFR", from).map_err(reason)?;
        if a.code != 350 {
            return Err(reason(refused(&a)));
        }
        self.done("RNTO", to).map_err(reason)
    }

    /// The server's file `remote` as `local`, replacing what is there once all of it has come: a connection that breaks leaves the
    /// file that was there, and no half of the new one.
    pub(crate) fn get(&mut self, remote: &str, local: &Path) -> Result<(), String> {
        let part = local.with_file_name(format!(".rusty-explorer-ftp-{}-{}", std::process::id(), next()));
        let file = OpenOptions::new().write(true).create_new(true).open(&part).map_err(reason)?;
        let r = self.receive(remote, file).and_then(|()| std::fs::rename(&part, local));
        if r.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        r.map_err(reason)
    }

    fn receive(&mut self, remote: &str, mut file: File) -> std::io::Result<()> {
        let mut data = self.data()?;
        self.started("RETR", remote)?;
        std::io::copy(&mut data, &mut file)?;
        drop(data);
        self.finished()
    }

    pub(crate) fn put(&mut self, local: &Path, remote: &str) -> Result<(), String> {
        self.send(local, remote).map_err(reason)
    }

    fn send(&mut self, local: &Path, remote: &str) -> std::io::Result<()> {
        let mut file = File::open(local)?;
        let mut data = self.data()?;
        self.started("STOR", remote)?;
        let sent = std::io::copy(&mut file, &mut data);
        // (the end of the connection is the end of the file)
        let _ = data.shutdown(Shutdown::Write);
        drop(data);
        // a server whose disk is full closes the connection, and its answer says why
        self.finished()?;
        sent.map(|_| ())
    }

    // ------------------------------------------------------------ the protocol

    /// Sends `command` and reads its answer.
    fn ask(&mut self, command: &str, arg: &str) -> std::io::Result<Answer> {
        // (a line break in a name would be a second command)
        if arg.contains(['\r', '\n', '\0']) {
            return Err(Error::new(ErrorKind::InvalidInput, tr("invalid FTP address")));
        }
        let line = if arg.is_empty() && command != "PASS" { format!("{command}\r\n") } else { format!("{command} {arg}\r\n") };
        self.control.get_mut().write_all(line.as_bytes())?;
        self.answer()
    }

    /// Sends `command`, which the server has to carry out.
    fn done(&mut self, command: &str, arg: &str) -> std::io::Result<()> {
        let a = self.ask(command, arg)?;
        if a.code / 100 == 2 { Ok(()) } else { Err(refused(&a)) }
    }

    /// Sends `command`, which starts a transfer.
    fn started(&mut self, command: &str, arg: &str) -> std::io::Result<()> {
        let a = self.ask(command, arg)?;
        if a.code / 100 == 1 { Ok(()) } else { Err(refused(&a)) }
    }

    /// The answer after a transfer: whether all of it went over.
    fn finished(&mut self) -> std::io::Result<()> {
        let a = self.answer()?;
        if a.code / 100 == 2 { Ok(()) } else { Err(refused(&a)) }
    }

    fn answer(&mut self) -> std::io::Result<Answer> {
        read_answer(&mut self.control)
    }

    /// A data connection, made before the command that uses it.
    fn data(&mut self) -> std::io::Result<TcpStream> {
        let mut port = None;
        if !self.no_epsv {
            let a = self.ask("EPSV", "")?;
            port = (a.code == 229).then(|| epsv_port(&a.text)).flatten();
            self.no_epsv = port.is_none();
        }
        let port = match port {
            Some(p) => p,
            None => {
                let a = self.ask("PASV", "")?;
                if a.code != 227 {
                    return Err(refused(&a));
                }
                // only its port is used: behind a router a server names an address nobody outside can reach, and a hostile one could
                // name somebody else's
                pasv_port(&a.text).ok_or_else(|| Error::new(ErrorKind::InvalidData, format!("PASV: {}", a.text)))?
            }
        };
        let s = TcpStream::connect_timeout(&SocketAddr::new(self.server, port), CONNECT_WAIT)?;
        wait_at_most(&s)?;
        Ok(s)
    }
}

/// A number no other download of this process has.
fn next() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn wait_at_most(s: &TcpStream) -> std::io::Result<()> {
    s.set_read_timeout(Some(ANSWER_WAIT))?;
    s.set_write_timeout(Some(ANSWER_WAIT))
}

fn connect(host: &str, port: u16) -> std::io::Result<TcpStream> {
    // (an IPv6 address stands in brackets)
    let name = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    let unknown = || Error::new(ErrorKind::NotFound, tr("server name not resolved"));
    let mut last = unknown();
    for addr in (name, port).to_socket_addrs().map_err(|_| unknown())? {
        match TcpStream::connect_timeout(&addr, CONNECT_WAIT) {
            Ok(s) => {
                wait_at_most(&s)?;
                return Ok(s);
            }
            Err(e) if e.kind() == ErrorKind::TimedOut => last = e,
            Err(e) => last = Error::new(e.kind(), tr("couldn't connect to the server")),
        }
    }
    Err(last)
}

/// What the interface says of an error, in the words WinINet's get on Windows.
fn reason(e: Error) -> String {
    match e.kind() {
        // (a socket's time limit is reported as either)
        ErrorKind::TimedOut | ErrorKind::WouldBlock => tr("timed out").to_string(),
        ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe => tr("the connection was lost").to_string(),
        _ => e.to_string(),
    }
}

/// A refusal with the server's own words, which say more than any of ours ("550 Permission denied").
fn refused(a: &Answer) -> Error {
    Error::other(format!("{} ({} {})", tr("the server refused the request"), a.code, a.text))
}

/// One answer: `250 text`, or `250-text`, any lines, and `250 text`. Its text is the first line's.
fn read_answer(r: &mut impl BufRead) -> std::io::Result<Answer> {
    let bad = || Error::new(ErrorKind::InvalidData, "not an FTP server's answer");
    let (code, mut more, text) = split_answer(&read_line(r)?).ok_or_else(bad)?;
    let mut lines = 1;
    while more {
        if lines == LINES_MAX {
            return Err(bad());
        }
        lines += 1;
        more = !split_answer(&read_line(r)?).is_some_and(|(c, more, _)| c == code && !more);
    }
    Ok(Answer { code, text })
}

/// (code, whether more lines follow, the text). Pure.
fn split_answer(line: &str) -> Option<(u16, bool, String)> {
    let code = line.get(..3).filter(|c| c.bytes().all(|b| b.is_ascii_digit()))?.parse().ok()?;
    let more = match line.as_bytes().get(3) {
        None | Some(b' ') => false,
        Some(b'-') => true,
        _ => return None,
    };
    // (shown to the user: no control characters, and not a page of it)
    let text = line.get(4..).unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect();
    Some((code, more, text))
}

fn read_line(r: &mut impl BufRead) -> std::io::Result<String> {
    let mut raw = Vec::new();
    r.take(LINE_MAX).read_until(b'\n', &mut raw)?;
    if raw.last() != Some(&b'\n') {
        let kind = if raw.len() as u64 == LINE_MAX { ErrorKind::InvalidData } else { ErrorKind::UnexpectedEof };
        return Err(Error::new(kind, "the server's answer is cut short"));
    }
    Ok(String::from_utf8_lossy(&raw).trim_end().to_string())
}

/// `Entering Extended Passive Mode (|||6446|)`. Pure.
fn epsv_port(text: &str) -> Option<u16> {
    let inside = text.split_once('(')?.1.split_once(')')?.0;
    let mark = inside.chars().next()?;
    inside.split(mark).nth(3)?.parse().ok().filter(|p| *p != 0)
}

/// `Entering Passive Mode (192,168,1,2,25,46)`, with or without the brackets: the port is the last two. Pure.
fn pasv_port(text: &str) -> Option<u16> {
    let numbers = text.split(|c: char| !c.is_ascii_digit() && c != ',').find(|w| w.split(',').count() == 6)?;
    let mut n = numbers.split(',').map(|n| n.parse::<u8>().ok());
    let (high, low) = (n.nth(4)??, n.next()??);
    Some(u16::from_be_bytes([high, low])).filter(|p| *p != 0)
}

// ---------------------------------------------------------------- listings

/// An entry, unless its name is one no file in a folder can have.
fn entry(name: &str, dir: bool, link: bool, size: u64, modified: i64) -> Option<Entry> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return None;
    }
    let mut a = if dir { attrs::DIRECTORY } else { 0 };
    if name.starts_with('.') {
        a |= attrs::HIDDEN;
    }
    if link {
        a |= attrs::REPARSE_POINT;
    }
    let mut e = Entry::new(name, if dir { EntryKind::Dir } else { EntryKind::File }, if dir { 0 } else { size }, modified, 0, a);
    e.link = link;
    Some(e)
}

/// A line of MLSD: `type=file;size=12;modify=20260131120000; a name`. Pure.
///
/// A link is a file here, and in LIST's lines: deleting a folder must remove the link and not what it leads to.
fn mlsd_entry(line: &str) -> Option<Entry> {
    let (facts, name) = line.split_once(' ')?;
    let (mut dir, mut link, mut size, mut modified) = (false, false, 0, 0);
    for (key, value) in facts.split(';').filter_map(|f| f.split_once('=')) {
        match key.to_ascii_lowercase().as_str() {
            "type" => match value.to_ascii_lowercase().as_str() {
                "dir" => dir = true,
                // the folder itself and the one above it
                "cdir" | "pdir" => return None,
                v => link = v.starts_with("os.unix=slink") || v.starts_with("os.unix=symlink"),
            },
            "size" => size = value.parse().unwrap_or(0),
            "modify" => modified = mlsd_time(value).unwrap_or(0),
            _ => {}
        }
    }
    entry(name, dir, link, size, modified)
}

/// `20260131120000` or `20260131120000.123`, in UTC. Pure.
fn mlsd_time(v: &str) -> Option<i64> {
    let d = v.get(..14).filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
    let n = |from: usize, to: usize| d[from..to].parse::<i64>().ok();
    time_ms(n(0, 4)?, n(4, 6)?, n(6, 8)?, n(8, 10)?, n(10, 12)?, n(12, 14)?)
}

/// A line of LIST, which has no standard: `ls -l`'s, or the one of Windows' own server. A line that is neither ("total 12") is left
/// out. Pure.
fn list_entry(line: &str, now: i64) -> Option<Entry> {
    unix_entry(line, now).or_else(|| dos_entry(line))
}

/// The next word of `s` and what follows it.
fn word(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    let end = s.find(' ').unwrap_or(s.len());
    (end > 0).then(|| s.split_at(end))
}

/// `-rw-r--r--   1 owner group  1234 Jan 31 12:00 a name`; some servers leave the group out.
fn unix_entry(line: &str, now: i64) -> Option<Entry> {
    let kind = line.chars().next().filter(|c| "-dlbcps".contains(*c))?;
    let (mode, mut rest) = word(line)?;
    if mode.len() < 10 {
        return None;
    }
    // the size is the number before the month, whatever number of words stands before it
    let mut before = "";
    for _ in 0..8 {
        let (w, after) = word(rest)?;
        if let (Some(month), Ok(size)) = (month(w), before.parse::<u64>()) {
            let (day, after) = word(after)?;
            let (when, after) = word(after)?;
            if let Some(modified) = unix_time(month, day, when, now) {
                // (one space ends the date; more belong to the name)
                let name = after.strip_prefix(' ')?;
                let name = if kind == 'l' { name.split_once(" -> ").map_or(name, |(n, _)| n) } else { name };
                return entry(name, kind == 'd', kind == 'l', size, modified);
            }
        }
        (before, rest) = (w, after);
    }
    None
}

fn month(w: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    MONTHS.iter().position(|m| m.eq_ignore_ascii_case(w)).map(|i| i as i64 + 1)
}

/// `31 2025`, or `31 12:00` for a date of the last months. The server's clock zone is not known: read as UTC.
fn unix_time(month: i64, day: &str, when: &str, now: i64) -> Option<i64> {
    let day = day.parse().ok()?;
    let Some((h, m)) = when.split_once(':') else { return time_ms(when.parse().ok()?, month, day, 0, 0, 0) };
    let (h, m) = (h.parse().ok()?, m.parse().ok()?);
    let next_year = year_of(now) + 1;
    // the latest such day that is not ahead (by more than a zone's difference); February 29 may lie some years back
    (0..9).filter_map(|back| time_ms(next_year - back, month, day, h, m, 0)).find(|t| *t <= now + DAY_MS)
}

/// `01-31-26  12:00PM       <DIR>          a name`
fn dos_entry(line: &str) -> Option<Entry> {
    let (date, rest) = word(line)?;
    let (clock, rest) = word(rest)?;
    let (size, rest) = word(rest)?;
    let mut d = date.split('-').map(|n| n.parse::<i64>().ok());
    let (month, day, year) = (d.next()??, d.next()??, d.next()??);
    let year = match year {
        0..=69 => 2000 + year,
        70..=99 => 1900 + year,
        _ => year,
    };
    let (h, m) = clock.split_once(':')?;
    let h: i64 = h.parse().ok()?;
    let h = match m.get(2..)?.to_ascii_uppercase().as_str() {
        "PM" if (1..=12).contains(&h) => h % 12 + 12,
        "AM" if (1..=12).contains(&h) => h % 12,
        "" => h,
        _ => return None,
    };
    let modified = time_ms(year, month, day, h, m.get(..2)?.parse().ok()?, 0)?;
    let dir = size == "<DIR>";
    let size = if dir { 0 } else { size.parse().ok()? };
    // a folder's name stands ten columns after its mark, a file's one space after its size
    let name = if dir { rest.trim_start() } else { rest.strip_prefix(' ')? };
    entry(name, dir, false, size, modified)
}

/// Milliseconds since 1970 of a UTC time; `None` when there is no such time. Pure.
fn time_ms(year: i64, month: i64, day: i64, h: i64, m: i64, s: i64) -> Option<i64> {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    // (a leap second is 60)
    if !(1600..=9999).contains(&year) || !(1..=days).contains(&day) || !(0..24).contains(&h) || !(0..60).contains(&m) || !(0..=60).contains(&s) {
        return None;
    }
    // days since 1970, counted from March so that the leap day ends the year
    let (y, mp) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let day_number = 365 * y + y / 4 - y / 100 + y / 400 + (153 * mp + 2) / 5 + day - 1 - 719_468;
    Some(day_number * DAY_MS + ((h * 60 + m) * 60 + s) * 1000)
}

fn year_of(ms: i64) -> i64 {
    let mut y = 1970 + ms / (DAY_MS * 366);
    while time_ms(y + 1, 1, 1, 0, 0, 0).is_some_and(|t| t <= ms) {
        y += 1;
    }
    y
}

#[cfg(test)]
#[path = "ftp_os_tests.rs"]
mod tests;
