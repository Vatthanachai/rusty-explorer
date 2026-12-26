use super::*;
use std::collections::BTreeMap;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn at(y: i64, mo: i64, d: i64, h: i64, m: i64) -> i64 {
    time_ms(y, mo, d, h, m, 0).unwrap()
}

#[test]
fn times() {
    assert_eq!(time_ms(1970, 1, 1, 0, 0, 0), Some(0));
    assert_eq!(time_ms(2000, 2, 29, 0, 0, 0), Some(951_782_400_000));
    assert_eq!(time_ms(2026, 12, 20, 12, 34, 56), Some(1_797_770_096_000));
    assert_eq!(time_ms(2026, 2, 29, 0, 0, 0), None);
    assert_eq!(time_ms(2026, 13, 1, 0, 0, 0), None);
    assert_eq!(time_ms(i64::MAX, 1, 1, 0, 0, 0), None);
    for y in [1970, 1999, 2000, 2024, 2026] {
        assert_eq!((year_of(at(y, 1, 1, 0, 0)), year_of(at(y, 12, 31, 23, 59))), (y, y));
    }
}

#[test]
fn unix_lines() {
    let now = at(2026, 3, 10, 12, 0);
    let e = list_entry("-rw-r--r--   1 me   staff     1234 Mar 01 09:05 a  b.txt", now).unwrap();
    assert_eq!((&*e.name, e.size, e.is_dir(), e.modified_ms), ("a  b.txt", 1234, false, at(2026, 3, 1, 9, 5)));
    let e = list_entry("drwxr-xr-x 2 me staff 4096 Dec 24  2019 Jan 5 2020", now).unwrap();
    assert_eq!((&*e.name, e.size, e.is_dir(), e.modified_ms), ("Jan 5 2020", 0, true, at(2019, 12, 24, 0, 0)), "a name like a date");
    let e = list_entry("-rw-r--r-- 1 me 7 Nov 30 23:59 no group", now).unwrap();
    assert_eq!((&*e.name, e.size, e.modified_ms), ("no group", 7, at(2025, 11, 30, 23, 59)), "a month ahead is last year's");
    assert_eq!(list_entry("-rw-r--r-- 1 a b 7 Feb 29 10:00 x", now).unwrap().modified_ms, at(2024, 2, 29, 10, 0));
    let e = list_entry("lrwxrwxrwx 1 me staff 9 Mar 1 2020 www -> /srv/www", now).unwrap();
    assert_eq!((&*e.name, e.is_dir(), e.link), ("www", false, true), "never emptied as a folder");
    for bad in [
        "",
        "total 12",
        "-",
        "d",
        "-rw-r--r-- 1",
        "-rw-r--r-- 1 a b x Mar 1 2020 n",
        "-rw-r--r-- 1 a b 1 Mar 99 2020 n",
        "-rw-r--r-- 1 a b 1 Mar 1 2020",
        "drwxr-xr-x 2 a b 1 Mar 1 2020 ..",
        "-rw-r--r-- 1 a b 1 Mar 1 2020 ../../x",
        "ı",
        "-ğğğğğğğğğ 1 2",
    ] {
        assert!(list_entry(bad, now).is_none(), "{bad:?}");
    }
}

#[test]
fn windows_servers_lines() {
    let e = list_entry("01-31-26  12:05PM       <DIR>          My folder", 0).unwrap();
    assert_eq!((&*e.name, e.is_dir(), e.modified_ms), ("My folder", true, at(2026, 1, 31, 12, 5)));
    let e = list_entry("12-01-1999  12:00AM               345 a.txt", 0).unwrap();
    assert_eq!((&*e.name, e.size, e.modified_ms), ("a.txt", 345, at(1999, 12, 1, 0, 0)));
    for bad in ["01-31-26", "01-31-26  12:05PM  <DIR>", "99-99-26 12:05PM 1 x", "01-31-26 99:05PM 1 x", "01-31-26 1:ğ 1 x", "a b c d"] {
        assert!(list_entry(bad, 0).is_none(), "{bad:?}");
    }
}

#[test]
fn mlsd_lines() {
    let e = mlsd_entry("Type=file;Size=12;Modify=20260131120000.5;UNIX.mode=0644; a; b = c").unwrap();
    assert_eq!((&*e.name, e.size, e.is_dir(), e.modified_ms), ("a; b = c", 12, false, at(2026, 1, 31, 12, 0)));
    assert!(mlsd_entry("type=dir; d").unwrap().is_dir());
    let e = mlsd_entry("type=OS.unix=slink:/srv; www").unwrap();
    assert!(e.link && !e.is_dir());
    let e = mlsd_entry("type=file;size=-1;modify=ğğğğğğğ; x").unwrap();
    assert_eq!((e.size, e.modified_ms), (0, 0), "facts that make no sense are not known");
    for bad in ["", "type=cdir; /pub", "type=pdir; /", "type=dir; ..", "type=file; a/b", "type=file; ", "type=file;"] {
        assert!(mlsd_entry(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn ports() {
    assert_eq!(epsv_port("Entering Extended Passive Mode (|||6446|)"), Some(6446));
    assert_eq!(pasv_port("Entering Passive Mode (10,0,0,2,25,46)."), Some(25 * 256 + 46));
    assert_eq!(pasv_port("=10,0,0,2,0,21"), Some(21));
    for bad in ["", "(", "()", "(|||)", "(|||0|)", "(|||70000|)"] {
        assert_eq!(epsv_port(bad), None, "{bad:?}");
    }
    for bad in ["", "(1,2,3,4,5)", "(1,2,3,4,999,1)", "(1,2,3,4,0,0)", "(,,,,,)"] {
        assert_eq!(pasv_port(bad), None, "{bad:?}");
    }
}

#[test]
fn answers() {
    let read = |t: &[u8]| read_answer(&mut std::io::Cursor::new(t.to_vec()));
    let a = read(b"220-Hel\x07lo\r\n220 not yet\r\n").unwrap();
    assert_eq!((a.code, a.text.as_str()), (220, "Hello"));
    let mut two = std::io::Cursor::new(b"211-x\r\n 211 y\r\n212 z\r\n211 end\r\n200 next\r\n".to_vec());
    assert_eq!(read_answer(&mut two).unwrap().code, 211);
    assert_eq!(read_answer(&mut two).unwrap().code, 200, "the answer ends at its own code");
    assert_eq!(read(b"").unwrap_err().kind(), ErrorKind::UnexpectedEof);
    assert_eq!(read(b"220 cut").unwrap_err().kind(), ErrorKind::UnexpectedEof);
    assert_eq!(read(b"HTTP/1.1 400\r\n").unwrap_err().kind(), ErrorKind::InvalidData);
    assert_eq!(read(&vec![b'2'; 100_000]).unwrap_err().kind(), ErrorKind::InvalidData, "a line without an end");
    assert_eq!(read(&b"220-x\r\n".repeat(5000)).unwrap_err().kind(), ErrorKind::InvalidData, "an answer without an end");
}

// ---------------------------------------------------------------- against a server

/// What the test's server holds: a path and its content, `None` for a folder.
type Files = Arc<Mutex<BTreeMap<String, Option<Vec<u8>>>>>;

#[derive(Clone, Copy, PartialEq)]
enum Manner {
    Modern,
    /// Knows neither EPSV nor MLSD, and names an address in PASV that is not its own.
    Old,
    /// Breaks off in the middle of every file it sends.
    Breaks,
}

/// A small FTP server on this computer; the address to it, and what it holds.
fn server(manner: Manner) -> (String, Files) {
    let files: Files = Arc::new(Mutex::new(BTreeMap::from([
        ("/pub".to_string(), None),
        ("/pub/a b.txt".to_string(), Some(b"hello".to_vec())),
        ("/pub/sub".to_string(), None),
        ("/pub/sub/deep".to_string(), Some(vec![7; 300_000])),
    ])));
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ftp://me:p@ss@{}", l.local_addr().unwrap());
    let held = files.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let held = held.clone();
            std::thread::spawn(move || serve(s, &held, manner));
        }
    });
    (url, files)
}

fn serve(s: TcpStream, files: &Files, manner: Manner) -> Option<()> {
    let mut out = s.try_clone().ok()?;
    let mut say = move |t: &str| out.write_all(format!("{t}\r\n").as_bytes()).ok();
    let mut lines = BufReader::new(s).lines();
    let (mut cwd, mut from, mut data) = (String::from("/"), String::new(), None::<TcpListener>);
    let is_file = |p: &str| files.lock().unwrap().get(p).is_some_and(|f| f.is_some());
    let is_dir = |p: &str| p == "/" || files.lock().unwrap().get(p).is_some_and(|f| f.is_none());
    say("220-Welcome\r\n220 ready")?;
    while let Some(Ok(line)) = lines.next() {
        let (cmd, arg) = line.split_once(' ').unwrap_or((&line, ""));
        match cmd {
            "USER" => say("331 password")?,
            "PASS" if arg == "p@ss" => say("230 in")?,
            "PASS" => say("530 Login incorrect.")?,
            "TYPE" => say("200 ok")?,
            "EPSV" | "PASV" if manner != Manner::Old || cmd == "PASV" => {
                let l = TcpListener::bind("127.0.0.1:0").ok()?;
                let p = l.local_addr().ok()?.port();
                data = Some(l);
                match cmd {
                    "EPSV" => say(&format!("229 Extended (|||{p}|)"))?,
                    _ => say(&format!("227 Passive (192,0,2,1,{},{})", p >> 8, p & 255))?,
                }
            }
            "CWD" if is_dir(arg) => {
                cwd = arg.to_string();
                say("250 ok")?
            }
            "MLSD" | "LIST" if manner != Manner::Old || cmd == "LIST" => {
                let inside = format!("{}/", cwd.trim_end_matches('/'));
                let mut text = String::from(if cmd == "MLSD" { "type=cdir; .\r\n" } else { "total 1\r\n" });
                for (p, f) in files.lock().unwrap().iter() {
                    let Some(name) = p.strip_prefix(&inside).filter(|n| !n.contains('/')) else { continue };
                    let (dir, n) = (f.is_none(), f.as_ref().map_or(0, Vec::len));
                    text += &match cmd {
                        "MLSD" => format!("type={};size={n};modify=20260131120000; {name}\r\n", if dir { "dir" } else { "file" }),
                        _ => format!("{}rw-r--r-- 1 a b {n} Jan 31 2026 {name}\r\n", if dir { 'd' } else { '-' }),
                    };
                }
                say("150 here")?;
                data.take()?.accept().ok()?.0.write_all(text.as_bytes()).ok()?;
                say("226 done")?
            }
            "RETR" if is_file(arg) => {
                let mut c = files.lock().unwrap().get(arg).cloned()??;
                say("150 here")?;
                if manner == Manner::Breaks {
                    c.truncate(c.len() / 2);
                }
                data.take()?.accept().ok()?.0.write_all(&c).ok()?;
                say(if manner == Manner::Breaks { "426 broken off" } else { "226 done" })?
            }
            "STOR" => {
                say("150 send")?;
                let mut c = Vec::new();
                data.take()?.accept().ok()?.0.read_to_end(&mut c).ok()?;
                files.lock().unwrap().insert(arg.to_string(), Some(c));
                say("226 done")?
            }
            "MKD" if !is_dir(arg) && !is_file(arg) => {
                files.lock().unwrap().insert(arg.to_string(), None);
                say("257 made")?
            }
            // (a folder named "link" stands for a link to one, which MLSD does not tell apart)
            "DELE" if is_file(arg) || arg.ends_with("/link") => {
                files.lock().unwrap().remove(arg);
                say("250 gone")?
            }
            "RMD" if is_dir(arg) && cwd != arg && !files.lock().unwrap().keys().any(|k| k.starts_with(&format!("{arg}/"))) => {
                files.lock().unwrap().remove(arg);
                say("250 gone")?
            }
            "RNFR" if is_dir(arg) || is_file(arg) => {
                from = arg.to_string();
                say("350 to?")?
            }
            "RNTO" => {
                let f = files.lock().unwrap().remove(&from)?;
                files.lock().unwrap().insert(arg.to_string(), f);
                say("250 ok")?
            }
            "QUIT" => return say("221 bye"),
            "CWD" | "RETR" | "MKD" | "DELE" | "RMD" | "RNFR" => say("550 No such thing.")?,
            _ => say("500 Unknown.")?,
        };
    }
    None
}

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        let d = std::env::temp_dir().join(format!("rf-linux-ftp-{}-{}", std::process::id(), next()));
        std::fs::create_dir_all(&d).unwrap();
        Temp(d)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_folder_is_listed_fetched_sent_renamed_and_deleted() {
    for manner in [Manner::Modern, Manner::Old] {
        let (url, files) = server(manner);
        let names = |u: &str| crate::ftp::list(u).unwrap().iter().map(|e| (e.name.to_string(), e.is_dir(), e.size)).collect::<Vec<_>>();
        assert_eq!(names(&url), [("pub".to_string(), true, 0)]);
        assert_eq!(names(&format!("{url}/pub")), [("a b.txt".to_string(), false, 5), ("sub".to_string(), true, 0)]);

        let t = Temp::new();
        let got = crate::ftp::download_into(&format!("{url}/pub"), true, &t.0).unwrap();
        assert_eq!(std::fs::read(got.join("a b.txt")).unwrap(), b"hello");
        assert_eq!(std::fs::read(got.join("sub/deep")).unwrap(), vec![7; 300_000]);
        assert_eq!(std::fs::read_dir(&got).unwrap().count(), 2, "no part files left");

        crate::ftp::make_dir(&url, "new").unwrap();
        crate::ftp::upload_tree(&got, &format!("{url}/new")).unwrap();
        assert_eq!(files.lock().unwrap().get("/new/pub/sub/deep"), Some(&Some(vec![7; 300_000])));

        crate::ftp::rename(&format!("{url}/pub/a b.txt"), "c.txt").unwrap();
        assert!(files.lock().unwrap().contains_key("/pub/c.txt"));

        crate::ftp::delete(&format!("{url}/pub"), true).unwrap();
        let left: Vec<String> = files.lock().unwrap().keys().cloned().collect();
        assert_eq!(left, ["/new", "/new/pub", "/new/pub/a b.txt", "/new/pub/sub", "/new/pub/sub/deep"]);
    }
}

#[test]
fn a_link_that_is_listed_as_a_folder_is_deleted_without_what_it_leads_to() {
    let (url, files) = server(Manner::Modern);
    files.lock().unwrap().extend([("/pub/link".to_string(), None), ("/pub/link/precious".to_string(), Some(vec![1]))]);
    crate::ftp::delete(&format!("{url}/pub/link"), true).unwrap();
    let held = files.lock().unwrap();
    assert!(!held.contains_key("/pub/link") && held.contains_key("/pub/link/precious"));
}

#[test]
fn a_refusal_says_the_servers_words() {
    let (url, files) = server(Manner::Modern);
    let e = crate::ftp::list(&url.replace("p@ss", "wrong")).unwrap_err();
    assert!(e.to_string().contains("could not log in (530 Login incorrect.)"), "{e}");
    let e = crate::ftp::list(&format!("{url}/none")).unwrap_err();
    assert!(e.to_string().contains("550 No such thing."), "{e}");
    assert!(crate::ftp::list(&format!("{url}/pub/a b.txt")).is_err(), "a file has no listing");
    // a line break in a name is not a second command
    assert!(crate::ftp::make_dir(&url, "x\r\nDELE /pub/a b.txt").is_err());
    assert!(files.lock().unwrap().contains_key("/pub/a b.txt"));
}

#[test]
fn a_broken_download_leaves_the_file_that_was_there() {
    let (url, _) = server(Manner::Breaks);
    let t = Temp::new();
    let mine = t.0.join("a b.txt");
    std::fs::write(&mine, "mine").unwrap();
    assert!(crate::ftp::download_into(&format!("{url}/pub/a b.txt"), false, &t.0).is_err());
    assert_eq!(std::fs::read(&mine).unwrap(), b"mine");
    assert_eq!(std::fs::read_dir(&t.0).unwrap().count(), 1, "no half of the new one");
}

#[test]
fn a_server_that_is_not_there() {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let e = crate::ftp::list(&format!("ftp://127.0.0.1:{port}/")).unwrap_err();
    assert!(e.to_string().contains("couldn't connect to the server"), "{e}");
}

/// Against a real server, as `live_server` of `ftp` is: RF_FTP_TEST is the address of a folder the user may write in, which holds
/// "a file.txt", "folder", "link" (a link to a folder), "precious/keep" and "linked/inner" (a link to "precious").
#[test]
fn live_round_trip() {
    let Ok(base) = std::env::var("RF_FTP_TEST") else { return };
    let list = |u: &str| crate::ftp::list(u).unwrap();
    let all = list(&base);
    let named = |n: &str| all.iter().find(|e| &*e.name == n).unwrap_or_else(|| panic!("{n} is not in {all:?}"));
    assert!(!named("a file.txt").is_dir() && named("a file.txt").modified_ms > 0 && named("folder").is_dir());
    eprintln!("link: {:?}", named("link"));

    let t = Temp::new();
    let mine = t.0.join("tree ğ ไทย");
    std::fs::create_dir_all(mine.join("in * side/empty")).unwrap();
    std::fs::write(mine.join("in * side/big"), vec![9; 3_000_000]).unwrap();
    std::fs::write(mine.join("-l a.txt"), "x").unwrap();
    crate::ftp::upload_tree(&mine, &base).unwrap();
    let there = format!("{base}/tree ğ ไทย");
    assert_eq!(list(&there).len(), 2);
    assert!(list(&format!("{there}/in * side/empty")).is_empty());
    crate::ftp::rename(&format!("{there}/-l a.txt"), "b.txt").unwrap();
    let back = t.0.join("back");
    std::fs::create_dir(&back).unwrap();
    let got = crate::ftp::download_into(&there, true, &back).unwrap();
    assert_eq!(std::fs::read(got.join("in * side/big")).unwrap(), vec![9; 3_000_000]);
    assert_eq!(std::fs::read(got.join("b.txt")).unwrap(), b"x");
    assert!(got.join("in * side/empty").is_dir());
    crate::ftp::delete(&there, true).unwrap();
    assert_eq!(list(&base).len(), all.len(), "only what was sent is gone");
    let e = crate::ftp::list(&there).unwrap_err();
    eprintln!("gone: {e}");
    crate::ftp::delete(&format!("{base}/linked"), true).unwrap();
    assert_eq!(list(&format!("{base}/precious")).len(), 1, "what a link led to is still there");
}

/// The server says what it likes.
#[test]
fn fuzz_a_changed_answer_or_listing() {
    crate::fuzz::changed(&[&b"250-Hello\r\n more\r\n250 done\r\n"[..], b"227 Entering Passive Mode (192,168,1,2,25,46)\r\n", b"229 Extended (|||6446|)\r\n"], 10_000, |b| {
        if let Ok(a) = read_answer(&mut std::io::Cursor::new(b)) {
            assert!(a.text.chars().count() <= 200 && !a.text.contains(char::is_control));
            assert!(epsv_port(&a.text) != Some(0) && pasv_port(&a.text) != Some(0));
        }
    });
    let now = 1_798_000_000_000;
    let lines = ["type=file;size=12;modify=20260131120000.5; a name", "drwxr-xr-x   1 me us  1234 Feb 29 12:00 a -> b", "lrwxrwxrwx 1 me 12 Jan 31 2025 ก -> b", "01-31-26  12:00PM       <DIR>          a name", "01-31-1999  01:00 123 x"];
    crate::fuzz::changed_text(&lines, 30_000, |t| {
        for e in [mlsd_entry(t), list_entry(t, now)].into_iter().flatten() {
            assert!(!e.name.is_empty() && !matches!(&*e.name, "." | "..") && !e.name.contains(['/', '\0']), "{:?}", e.name);
            assert!(e.modified_ms.unsigned_abs() < 300_000_000_000_000, "{}", e.modified_ms);
        }
    });
}
