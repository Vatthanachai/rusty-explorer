//! Windows' own file readers (the PDF engine first; pictures and fonts later) run in a helper process of their own, and this is the
//! file manager's side of it: `rusty-explorer.exe --look-helper` (see `look_proc_helper`).
//!
//! WHY A PROCESS (hardening plan, item 3; docs/look-helper-progress.th.md). Windows.Data.Pdf, WIC and DirectWrite are not our code:
//! a damaged or hostile file that makes one of them crash (an access violation), recurse until the stack is gone or ask for more memory
//! than there is ends the whole process, and no `catch_unwind` holds any of that. These readers run on files that are merely shown
//! (the thumbnail of an Illustrator file in a folder that is browsed), so the file manager must not be what dies.
//!
//! PROTOCOL (the child's stdin and stdout, which no other process can reach; little endian, one request at a time per helper):
//!   request: `RFL1`, op u8, size u32, n u32 (UTF-16 units of the path), n x u16
//!   answer:  `RFM1`, status u8 (0 a picture, 1 nothing), and for 0: width u32, height u32, width x height x 4 bytes of BGRA
//! Anything that does not fit (bad magic, an unknown op, a length over the limits, a cut) is an error on the reading side, never a
//! panic. The ops are [`Op`]; the tasks that move the other readers add theirs.
//!
//! LIFETIME AND LIMITS. A helper is started when the first file needs one and kept. One at a time (the readers are one per kind of
//! file, and a thumbnail is a short job). A helper idle for `RECYCLE_AFTER` is closed from here, one idle for its own `IDLE_EXIT` ends
//! by itself, and one whose stdin closes (this process gone) ends at once.
//!
//! FALLBACK. A helper that cannot be started, dies, answers garbage or takes over `LIMIT` (it is killed then) costs that file its
//! picture (the shell's is shown) and the next request starts a new helper. After `GIVE_UP_AFTER` failures in a row the helper is not
//! used for the rest of the run (logged), and a file that took a helper down is not tried again in this run. An answer of "nothing"
//! (the file could not be read) is a normal answer, not a failure.

use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rf_win::thumbs::Bgra;

/// How long a caller waits for a helper's answer. Measured (T0): a PDF's first page takes 170 to 230 ms cold and about 45 ms after;
/// a big Illustrator file on a slow share takes longer, a hung engine is killed here.
const LIMIT: Duration = Duration::from_secs(10);
/// How many helpers (so how many files read at once).
const PERMITS: usize = 1;
/// After this many failures in a row the helper is not used until the program is started again.
const GIVE_UP_AFTER: u32 = 3;
/// A helper not used for this long is closed from here (the helper's own `IDLE_EXIT` is longer: only a backstop).
const RECYCLE_AFTER: Duration = Duration::from_secs(4 * 60);
/// Files left to the shell after a helper died on them, at most this many remembered.
const BAD_FILES: usize = 256;

/// The longest path the protocol carries (UTF-16 units; the system's own limit is 32767).
pub const MAX_PATH_UNITS: usize = 32_768;
/// The largest side of a picture the protocol carries: DirectLook's largest (`MAX_SIDE` of its picture viewer), so that the tasks
/// that move the picture readers need no other protocol. A thumbnail asks for a few hundred pixels.
pub const MAX_SIDE: u32 = 8192;
const REQUEST_MAGIC: &[u8; 4] = b"RFL1";
const REPLY_MAGIC: &[u8; 4] = b"RFM1";

/// What the helper is asked to do with the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// The first page of a PDF (an Illustrator file without a saved preview), its long side `size`.
    PdfThumbnail = 1,
}

impl Op {
    fn from_u8(b: u8) -> Option<Op> {
        match b {
            1 => Some(Op::PdfThumbnail),
            _ => None,
        }
    }
}

/// One request as the helper reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub op: Op,
    pub path: PathBuf,
    pub size: u32,
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

pub fn write_request(w: &mut impl Write, op: Op, path: &Path, size: u32) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.is_empty() || wide.len() > MAX_PATH_UNITS {
        return Err(bad("path length"));
    }
    let mut buf = Vec::with_capacity(13 + wide.len() * 2);
    buf.extend_from_slice(REQUEST_MAGIC);
    buf.push(op as u8);
    buf.extend_from_slice(&size.to_le_bytes());
    buf.extend_from_slice(&(wide.len() as u32).to_le_bytes());
    for u in &wide {
        buf.extend_from_slice(&u.to_le_bytes());
    }
    // (one write: a request is never seen half sent by a reader that looks at the pipe in between)
    w.write_all(&buf)?;
    w.flush()
}

/// Reads one request; `Ok(None)` when the input ended cleanly before a request began.
pub fn read_request(r: &mut impl Read) -> io::Result<Option<Request>> {
    use std::os::windows::ffi::OsStringExt;
    let mut magic = [0u8; 4];
    // (a clean end is no byte at all; a cut inside the magic is an error)
    let mut got = 0;
    while got < 4 {
        match r.read(&mut magic[got..])? {
            0 if got == 0 => return Ok(None),
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => got += n,
        }
    }
    if &magic != REQUEST_MAGIC {
        return Err(bad("request magic"));
    }
    let mut op = [0u8; 1];
    r.read_exact(&mut op)?;
    let op = Op::from_u8(op[0]).ok_or_else(|| bad("request op"))?;
    let size = read_u32(r)?;
    let n = read_u32(r)? as usize;
    if n == 0 || n > MAX_PATH_UNITS {
        return Err(bad("path length"));
    }
    let mut raw = Vec::new();
    r.take(n as u64 * 2).read_to_end(&mut raw)?;
    if raw.len() != n * 2 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let wide: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Ok(Some(Request { op, path: PathBuf::from(std::ffi::OsString::from_wide(&wide)), size }))
}

pub fn write_reply(w: &mut impl Write, pic: Option<&Bgra>) -> io::Result<()> {
    let mut buf = Vec::with_capacity(5 + pic.map_or(0, |p| 8 + p.data.len()));
    buf.extend_from_slice(REPLY_MAGIC);
    match pic {
        None => buf.push(1),
        Some(p) => {
            if p.width == 0 || p.height == 0 || p.width > MAX_SIDE || p.height > MAX_SIDE || p.data.len() != p.width as usize * p.height as usize * 4 {
                return Err(bad("picture"));
            }
            buf.push(0);
            buf.extend_from_slice(&p.width.to_le_bytes());
            buf.extend_from_slice(&p.height.to_le_bytes());
            buf.extend_from_slice(&p.data);
        }
    }
    w.write_all(&buf)?;
    w.flush()
}

/// Reads one answer; a cut or a wrong one is an error. The pixels are read as they come (`take`): a size within the limits that the
/// helper then does not send costs no allocation of that size.
pub fn read_reply(r: &mut impl Read) -> io::Result<Option<Bgra>> {
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)?;
    if &magic != REPLY_MAGIC {
        return Err(bad("answer magic"));
    }
    let mut status = [0u8; 1];
    r.read_exact(&mut status)?;
    match status[0] {
        1 => Ok(None),
        0 => {
            let (width, height) = (read_u32(r)?, read_u32(r)?);
            if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
                return Err(bad("picture size"));
            }
            let want = width as usize * height as usize * 4;
            let mut data = Vec::new();
            r.take(want as u64).read_to_end(&mut data)?;
            if data.len() != want {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            Ok(Some(Bgra { width, height, data }))
        }
        _ => Err(bad("answer status")),
    }
}

/// One live helper as the pool sees it: where requests go, where answers arrive (from a thread that reads the helper's output and
/// ends with it), and how to end it.
struct Conn {
    tx: Box<dyn Write + Send>,
    rx: Receiver<io::Result<Option<Bgra>>>,
    kill: Box<dyn FnMut() + Send>,
    last_used: Instant,
}

impl Conn {
    fn end(mut self) {
        (self.kill)();
    }
}

type Spawner = dyn Fn() -> io::Result<Conn> + Send + Sync;

/// The helpers and the rules for them. Generic over how a helper is started so that the fallbacks can be tried against fakes.
struct Pool {
    spawn: Box<Spawner>,
    /// One entry per permit: a helper, or `None` when none is running in that place. A taken entry is out of the list.
    free: Mutex<Vec<Option<Conn>>>,
    turn: Condvar,
    failures: AtomicU32,
    limit: Duration,
    recycle_after: Duration,
    bad_files: Mutex<HashSet<PathBuf>>,
}

impl Pool {
    fn new(spawn: Box<Spawner>, permits: usize, limit: Duration, recycle_after: Duration) -> Pool {
        Pool {
            spawn,
            free: Mutex::new((0..permits).map(|_| None).collect()),
            turn: Condvar::new(),
            failures: AtomicU32::new(0),
            limit,
            recycle_after,
            bad_files: Mutex::new(HashSet::new()),
        }
    }

    fn off(&self) -> bool {
        self.failures.load(Ordering::Relaxed) >= GIVE_UP_AFTER
    }

    /// Waits up to the limit for a place.
    fn take(&self) -> Option<Option<Conn>> {
        let list = self.free.lock().unwrap_or_else(|e| e.into_inner());
        let (mut list, t) = self.turn.wait_timeout_while(list, self.limit, |l| l.is_empty()).unwrap_or_else(|e| e.into_inner());
        if t.timed_out() && list.is_empty() {
            return None;
        }
        list.pop()
    }

    fn give_back(&self, c: Option<Conn>) {
        self.free.lock().unwrap_or_else(|e| e.into_inner()).push(c);
        self.turn.notify_one();
    }

    fn fail(&self, path: &Path, why: &str, file_at_fault: bool) {
        let n = self.failures.fetch_add(1, Ordering::Relaxed) + 1;
        log::warn!("look helper: {why} on {} ({n} in a row)", path.display());
        if n == GIVE_UP_AFTER {
            log::warn!("look helper: {GIVE_UP_AFTER} failures in a row, not used until the next start");
        }
        if file_at_fault {
            let mut bad = self.bad_files.lock().unwrap_or_else(|e| e.into_inner());
            if bad.len() < BAD_FILES {
                bad.insert(path.to_path_buf());
            }
        }
    }

    /// The helper's answer to `op` on `path`, or `None` when there is none (see the notes at the top).
    fn ask(&self, op: Op, path: &Path, size: u32) -> Option<Bgra> {
        if self.off() || self.bad_files.lock().unwrap_or_else(|e| e.into_inner()).contains(path) {
            return None;
        }
        let taken = self.take()?;
        // again now that it is this request's turn: the ones that waited behind the failure that switched the helper off must not
        // start a helper each (found on a real window: a folder of files that crash the reader started five helpers, not three)
        if self.off() {
            self.give_back(taken);
            return None;
        }
        let mut conn = match taken {
            Some(c) if c.last_used.elapsed() < self.recycle_after => Some(c),
            Some(c) => {
                c.end();
                None
            }
            None => None,
        };
        if conn.is_none() {
            match (self.spawn)() {
                Ok(c) => conn = Some(c),
                Err(e) => {
                    self.fail(path, &format!("could not be started ({e})"), false);
                    self.give_back(None);
                    return None;
                }
            }
        }
        let mut c = conn?;
        if let Err(e) = write_request(&mut c.tx, op, path, size) {
            c.end();
            self.fail(path, &format!("could not be written to ({e})"), false);
            self.give_back(None);
            return None;
        }
        match c.rx.recv_timeout(self.limit) {
            Ok(Ok(answer)) => {
                self.failures.store(0, Ordering::Relaxed);
                c.last_used = Instant::now();
                self.give_back(Some(c));
                answer
            }
            Ok(Err(e)) => {
                c.end();
                self.fail(path, &format!("died or answered wrongly ({e})"), true);
                self.give_back(None);
                None
            }
            Err(RecvTimeoutError::Timeout) => {
                c.end();
                self.fail(path, &format!("took over {:?}", self.limit), true);
                self.give_back(None);
                None
            }
            Err(RecvTimeoutError::Disconnected) => {
                c.end();
                self.fail(path, "ended without an answer", true);
                self.give_back(None);
                None
            }
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        for c in self.free.get_mut().unwrap_or_else(|e| e.into_inner()).drain(..).flatten() {
            c.end();
        }
    }
}

/// Starts `rusty-explorer.exe --look-helper` with its input and output piped to us.
fn spawn_helper() -> io::Result<Conn> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(std::env::current_exe()?)
        .arg(crate::look_proc_helper::ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let (stdin, stdout) = match (child.stdin.take(), child.stdout.take()) {
        (Some(i), Some(o)) => (i, o),
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("no pipes"));
        }
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("rf-look-helper-reader".into()).spawn(move || {
        // ends with the helper: a read error or its end is the last thing sent
        let mut out = io::BufReader::new(stdout);
        loop {
            let r = read_reply(&mut out);
            let stop = r.is_err();
            if tx.send(r).is_err() || stop {
                break;
            }
        }
    })?;
    Ok(Conn {
        tx: Box::new(stdin),
        rx,
        kill: Box::new(move || {
            let _ = child.kill();
            let _ = child.wait();
        }),
        last_used: Instant::now(),
    })
}

fn pool() -> &'static Pool {
    static P: OnceLock<Pool> = OnceLock::new();
    P.get_or_init(|| Pool::new(Box::new(spawn_helper), PERMITS, LIMIT, RECYCLE_AFTER))
}

/// Hands the makers to rf-win (once).
pub fn register() {
    rf_win::thumbs::set_pdf_page_thumbnail(pdf_thumbnail);
}

/// The first page of the PDF at `path` (rf-win has checked that it is one), its long side `size`, drawn by the helper; `None` when
/// the shell is to make the thumbnail. Called from the thumbnail workers, never from the interface thread: it waits for the helper's
/// turn and its answer, at most `LIMIT` each.
pub fn pdf_thumbnail(path: &Path, size: u32) -> Option<Bgra> {
    pool().ask(Op::PdfThumbnail, path, size.clamp(16, 1024))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::{Sender, channel};
    use std::sync::Arc;

    fn pic(w: u32, h: u32) -> Bgra {
        Bgra { width: w, height: h, data: (0..w * h * 4).map(|i| i as u8).collect() }
    }

    #[test]
    fn a_request_and_an_answer_make_the_round_trip() {
        let mut buf = Vec::new();
        let p = PathBuf::from("C:\\Designs\\logo \u{1F3A8} 1.ai");
        write_request(&mut buf, Op::PdfThumbnail, &p, 256).unwrap();
        let mut r = &buf[..];
        assert_eq!(read_request(&mut r).unwrap(), Some(Request { op: Op::PdfThumbnail, path: p, size: 256 }));
        assert_eq!(read_request(&mut r).unwrap(), None, "a clean end");

        let mut buf = Vec::new();
        write_reply(&mut buf, Some(&pic(5, 3))).unwrap();
        write_reply(&mut buf, None).unwrap();
        let mut r = &buf[..];
        let got = read_reply(&mut r).unwrap().unwrap();
        assert_eq!((got.width, got.height, got.data), (5, 3, pic(5, 3).data));
        assert!(read_reply(&mut r).unwrap().is_none());
    }

    /// Every cut of a good message and a heap of bad ones are errors: never a panic, never a huge allocation that is believed.
    #[test]
    fn cut_and_garbage_input_is_an_error() {
        let mut req = Vec::new();
        write_request(&mut req, Op::PdfThumbnail, Path::new("C:\\a\\b.ai"), 128).unwrap();
        for n in 1..req.len() {
            assert!(read_request(&mut &req[..n]).is_err(), "request cut at {n}");
        }
        let mut rep = Vec::new();
        write_reply(&mut rep, Some(&pic(4, 4))).unwrap();
        for n in 0..rep.len() {
            assert!(read_reply(&mut &rep[..n]).is_err(), "answer cut at {n}");
        }
        // a wrong magic, an unknown op, a zero or oversized length, an unknown status, an oversized picture
        assert!(read_request(&mut &b"XXXX\x01\0\0\0\0\0\0\0\0"[..]).is_err());
        let mut unknown = req.clone();
        unknown[4] = 0;
        assert!(read_request(&mut &unknown[..]).is_err(), "op 0");
        unknown[4] = 200;
        assert!(read_request(&mut &unknown[..]).is_err(), "op 200");
        let mut z = REQUEST_MAGIC.to_vec();
        z.extend_from_slice(&[1, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert!(read_request(&mut &z[..]).is_err(), "no path");
        let mut huge = REQUEST_MAGIC.to_vec();
        huge.push(1);
        huge.extend_from_slice(&256u32.to_le_bytes());
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(read_request(&mut &huge[..]).is_err(), "path too long");
        assert!(read_reply(&mut &b"RFM1\x07"[..]).is_err());
        let mut big = REPLY_MAGIC.to_vec();
        big.push(0);
        big.extend_from_slice(&u32::MAX.to_le_bytes());
        big.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(read_reply(&mut &big[..]).is_err(), "picture too big");
        let mut side = REPLY_MAGIC.to_vec();
        side.push(0);
        side.extend_from_slice(&(MAX_SIDE + 1).to_le_bytes());
        side.extend_from_slice(&1u32.to_le_bytes());
        assert!(read_reply(&mut &side[..]).is_err(), "a side over the limit");
        let mut promised = REPLY_MAGIC.to_vec();
        promised.push(0);
        promised.extend_from_slice(&MAX_SIDE.to_le_bytes());
        promised.extend_from_slice(&MAX_SIDE.to_le_bytes());
        promised.extend_from_slice(&[0; 64]);
        assert!(read_reply(&mut &promised[..]).is_err(), "the largest picture announced, a few bytes sent");
        let mut zero = REPLY_MAGIC.to_vec();
        zero.push(0);
        zero.extend_from_slice(&[0; 8]);
        assert!(read_reply(&mut &zero[..]).is_err(), "empty picture");
        // pseudo-random bytes, and random bytes after a good magic
        let mut x = 0x2545F491u32;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        };
        for i in 0..2000 {
            let mut junk: Vec<u8> = (0..64).map(|_| next()).collect();
            if i % 2 == 0 {
                junk[..4].copy_from_slice(REQUEST_MAGIC);
            }
            let _ = read_request(&mut &junk[..]);
            if i % 2 == 0 {
                junk[..4].copy_from_slice(REPLY_MAGIC);
            }
            let _ = read_reply(&mut &junk[..]);
        }
        // and a writer refuses what a reader would
        assert!(write_reply(&mut Vec::new(), Some(&Bgra { width: 2, height: 2, data: vec![0; 3] })).is_err());
        assert!(write_reply(&mut Vec::new(), Some(&Bgra { width: MAX_SIDE + 1, height: 1, data: vec![0; (MAX_SIDE as usize + 1) * 4] })).is_err());
        assert!(write_request(&mut Vec::new(), Op::PdfThumbnail, Path::new(""), 1).is_err());
    }

    #[derive(Clone, Copy)]
    enum Does {
        Picture,
        Nothing,
        Die,
        Hang,
    }

    /// A pretend helper: it answers each request as `does` says.
    struct Fake {
        does: Arc<Mutex<Does>>,
        answers: Sender<io::Result<Option<Bgra>>>,
    }

    impl Write for Fake {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            let d = *self.does.lock().unwrap();
            match d {
                Does::Picture => self.answers.send(Ok(Some(pic(2, 2)))).ok(),
                Does::Nothing => self.answers.send(Ok(None)).ok(),
                Does::Die => self.answers.send(Err(io::ErrorKind::UnexpectedEof.into())).ok(),
                Does::Hang => None,
            };
            Ok(())
        }
    }

    struct Rig {
        pool: Pool,
        does: Arc<Mutex<Does>>,
        spawned: Arc<AtomicUsize>,
        killed: Arc<AtomicUsize>,
        cannot_start: Arc<Mutex<bool>>,
    }

    fn rig(limit_ms: u64, recycle_ms: u64) -> Rig {
        let does = Arc::new(Mutex::new(Does::Picture));
        let (spawned, killed) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let cannot_start = Arc::new(Mutex::new(false));
        let (d, s, k, c) = (does.clone(), spawned.clone(), killed.clone(), cannot_start.clone());
        let spawn = move || {
            if *c.lock().unwrap() {
                return Err(io::Error::other("no such exe"));
            }
            s.fetch_add(1, Ordering::Relaxed);
            let (tx, rx) = channel();
            let k = k.clone();
            Ok(Conn {
                tx: Box::new(Fake { does: d.clone(), answers: tx }),
                rx,
                kill: Box::new(move || {
                    k.fetch_add(1, Ordering::Relaxed);
                }),
                last_used: Instant::now(),
            })
        };
        Rig { pool: Pool::new(Box::new(spawn), 1, Duration::from_millis(limit_ms), Duration::from_millis(recycle_ms)), does, spawned, killed, cannot_start }
    }

    fn set(r: &Rig, d: Does) {
        *r.does.lock().unwrap() = d;
    }

    fn ask(r: &Rig, name: &str) -> Option<Bgra> {
        r.pool.ask(Op::PdfThumbnail, Path::new(&format!("C:\\d\\{name}.ai")), 256)
    }

    #[test]
    fn a_helper_is_started_once_and_kept() {
        let r = rig(500, 60_000);
        for i in 0..4 {
            assert!(ask(&r, &i.to_string()).is_some());
        }
        assert_eq!(r.spawned.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn nothing_as_the_answer_is_no_failure() {
        let r = rig(500, 60_000);
        set(&r, Does::Nothing);
        for i in 0..10 {
            assert!(ask(&r, &i.to_string()).is_none());
        }
        assert!(!r.pool.off());
        set(&r, Does::Picture);
        assert!(ask(&r, "x").is_some(), "still working after ten no's");
        assert_eq!(r.spawned.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_dying_helper_costs_that_file_and_the_next_one_starts_afresh() {
        let r = rig(500, 60_000);
        assert!(ask(&r, "a").is_some());
        set(&r, Does::Die);
        assert!(ask(&r, "b").is_none());
        assert_eq!(r.killed.load(Ordering::Relaxed), 1);
        set(&r, Does::Picture);
        assert!(ask(&r, "c").is_some());
        assert_eq!(r.spawned.load(Ordering::Relaxed), 2);
        assert!(ask(&r, "b").is_none(), "the file that took a helper down is left to the shell");
    }

    #[test]
    fn three_failures_in_a_row_switch_the_helper_off_but_a_success_in_between_does_not() {
        let r = rig(500, 60_000);
        set(&r, Does::Die);
        assert!(ask(&r, "1").is_none());
        assert!(ask(&r, "2").is_none());
        set(&r, Does::Picture);
        assert!(ask(&r, "3").is_some());
        set(&r, Does::Die);
        assert!(ask(&r, "4").is_none());
        assert!(ask(&r, "5").is_none());
        assert!(!r.pool.off(), "the success reset the count");
        assert!(ask(&r, "6").is_none());
        assert!(r.pool.off());
        let spawned = r.spawned.load(Ordering::Relaxed);
        set(&r, Does::Picture);
        assert!(ask(&r, "7").is_none(), "off for the run");
        assert_eq!(r.spawned.load(Ordering::Relaxed), spawned, "and no helper is started for it");
    }

    /// Requests already waiting for their turn when the helper is switched off start no helper of their own.
    #[test]
    fn requests_waiting_behind_the_last_failure_start_no_helper() {
        let r = Arc::new(rig(2000, 60_000));
        set(&r, Does::Die);
        let hs: Vec<_> = (0..8)
            .map(|i| {
                let r = r.clone();
                std::thread::spawn(move || ask(&r, &i.to_string()).is_none())
            })
            .collect();
        for h in hs {
            assert!(h.join().unwrap());
        }
        assert!(r.pool.off());
        assert_eq!(r.spawned.load(Ordering::Relaxed), GIVE_UP_AFTER as usize);
    }

    #[test]
    fn a_hanging_helper_is_killed_at_the_limit() {
        let r = rig(80, 60_000);
        set(&r, Does::Hang);
        let t = Instant::now();
        assert!(ask(&r, "a").is_none());
        assert!(t.elapsed() < Duration::from_millis(1500));
        assert_eq!(r.killed.load(Ordering::Relaxed), 1);
        set(&r, Does::Picture);
        assert!(ask(&r, "b").is_some());
    }

    #[test]
    fn a_helper_that_cannot_be_started_is_a_failure_too() {
        let r = rig(500, 60_000);
        *r.cannot_start.lock().unwrap() = true;
        for i in 0..3 {
            assert!(ask(&r, &i.to_string()).is_none());
        }
        assert!(r.pool.off());
    }

    #[test]
    fn a_helper_idle_for_long_is_closed_and_replaced() {
        let r = rig(500, 30);
        assert!(ask(&r, "a").is_some());
        std::thread::sleep(Duration::from_millis(80));
        assert!(ask(&r, "b").is_some());
        assert_eq!(r.spawned.load(Ordering::Relaxed), 2);
        assert_eq!(r.killed.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn one_runs_at_a_time_and_the_others_wait_for_their_turn() {
        let r = Arc::new(rig(2000, 60_000));
        let hs: Vec<_> = (0..6)
            .map(|i| {
                let r = r.clone();
                std::thread::spawn(move || ask(&r, &i.to_string()).is_some())
            })
            .collect();
        for h in hs {
            assert!(h.join().unwrap());
        }
        assert_eq!(r.spawned.load(Ordering::Relaxed), 1);
    }
}
