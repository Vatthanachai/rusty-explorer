//! Windows' own file readers (the PDF engine first; pictures and fonts later) run in a helper process of their own, and this is the
//! file manager's side of it: `rusty-explorer.exe --look-helper` (see `look_proc_helper`).
//!
//! WHY A PROCESS (hardening plan, item 3; docs/look-helper-progress.th.md). Windows.Data.Pdf, WIC and DirectWrite are not our code:
//! a damaged or hostile file that makes one of them crash (an access violation), recurse until the stack is gone or ask for more memory
//! than there is ends the whole process, and no `catch_unwind` holds any of that. These readers run on files that are merely shown
//! (the thumbnail of an Illustrator file in a folder that is browsed), so the file manager must not be what dies.
//!
//! PROTOCOL (the child's stdin and stdout, which no other process can reach; little endian, one request at a time per helper):
//!   request: `RFL1`, op u8, a u32, b u32, n u32 (UTF-16 units of the path; 0 for the ops on the open document), n x u16
//!   answer:  `RFM1`, status u8, then by status: 0 a picture (width u32, height u32, width x height x 4 bytes of BGRA), 1 nothing,
//!            2 numbers (n u32, n x u32), 3 failed (why u8), 4 a sized picture (the file's own width u32 and height u32, then a
//!            picture as for 0)
//! Anything that does not fit (bad magic, an unknown op, a length over the limits, a cut) is an error on the reading side, never a
//! panic. The ops are [`Op`]; the tasks that move the other readers add theirs.
//!
//! TWO WAYS OF USING A HELPER. Thumbnails share one helper (`Pool`, below): a short job a file. A document that is being looked at has
//! a helper of its own (`Session`): the PDF viewer opens its file there once and asks for pages as they scroll into view; the helper
//! keeps the open document between requests and ends when the viewer closes.
//!
//! LIFETIME AND LIMITS. The shared helper is started when the first file needs one and kept. One at a time (the readers are one per
//! kind of file, and a thumbnail is a short job). A helper idle for `RECYCLE_AFTER` is closed from here, one idle for its own
//! `IDLE_EXIT` ends by itself, and one whose stdin closes (this process gone) ends at once.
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
use std::sync::{Condvar, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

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
/// The largest side of a picture the protocol carries. A PDF page is drawn up to 4096 wide (`rf_win::look::pdf::MAX_WIDTH`), and a
/// tall page (a receipt, a long web page printed) is several times taller than wide.
pub const MAX_SIDE: u32 = 65_536;
/// The most pixels of a picture the protocol carries (256 MB of BGRA): DirectLook's largest picture (8192 on its long side), so that
/// the tasks that move the picture readers need no other protocol. A thumbnail asks for a few hundred pixels a side.
pub const MAX_PIXELS: u64 = 8192 * 8192;
/// The most numbers in one answer (the sizes of 64 pages are 128).
pub const MAX_NUMBERS: usize = 1024;
const REQUEST_MAGIC: &[u8; 4] = b"RFL1";
const REPLY_MAGIC: &[u8; 4] = b"RFM1";

/// What the helper is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// The first page of the PDF `path` (an Illustrator file without a saved preview), its long side `a` pixels.
    PdfThumbnail = 1,
    /// Opens the PDF `path` as this helper's document: numbers [page count, first page's width, its height] (the sizes as `f32` bits,
    /// in DIPs), or failed with a [`PdfFailure`].
    PdfOpen = 2,
    /// The sizes of `b` pages (at most `MAX_PAGE_SIZES`) from page `a` of the open document: numbers [width, height, ...] as `f32`
    /// bits; 0 x 0 for a page whose size could not be read.
    PdfSizes = 3,
    /// Page `a` of the open document drawn `b` pixels wide: a picture, or nothing.
    PdfRender = 4,
    /// The picture file `path` (a JPEG, PNG and the other kinds `rf_win::pane_picture` reads with WIC) for the preview pane, upright,
    /// its long side `a` pixels at most: a picture, or nothing when WIC cannot read it.
    Picture = 5,
    /// The first frame of the picture file `path` read with WIC for viewing (DirectLook: HEIC, JPEG XR, camera RAW and what else the
    /// image crate does not read), its long side `a` pixels at most and as the codec has it (not turned): a sized picture (the
    /// picture's own size and the pixels), or nothing when WIC cannot read it.
    WicFrame = 6,
    /// The font file `path` loaded and drawn with DirectWrite as DirectLook's font viewer will draw it (`rf_win::font_probe`), before
    /// the viewer hands it to its text system: numbers [faces, the file's `content_hash` low and high half], or nothing when
    /// DirectWrite does not take it as a font.
    FontProbe = 7,
    /// The shell's own thumbnail of the file `path`, its long side about `a` pixels, for a type whose thumbnail handler the shell would
    /// load into the file manager (`rf_win::inproc_thumbs`): a picture, or nothing when the shell has none.
    ShellThumbnail = 8,
    /// The shell's own icon of the file `path`, about `a` pixels big, for a type whose icon handler is another program's
    /// (`rf_win::inproc_thumbs::icon_by_others`), which the shell would load into the file manager: a picture, or nothing.
    ShellIcon = 9,
}

/// How many page sizes one `PdfSizes` asks for at most.
pub const MAX_PAGE_SIZES: u32 = 64;

impl Op {
    fn from_u8(b: u8) -> Option<Op> {
        match b {
            1 => Some(Op::PdfThumbnail),
            2 => Some(Op::PdfOpen),
            3 => Some(Op::PdfSizes),
            4 => Some(Op::PdfRender),
            5 => Some(Op::Picture),
            6 => Some(Op::WicFrame),
            7 => Some(Op::FontProbe),
            8 => Some(Op::ShellThumbnail),
            9 => Some(Op::ShellIcon),
            _ => None,
        }
    }

    /// Whether the op is about a file named in the request (the others are about the document the helper has open).
    pub fn names_a_file(self) -> bool {
        matches!(self, Op::PdfThumbnail | Op::PdfOpen | Op::Picture | Op::WicFrame | Op::FontProbe | Op::ShellThumbnail | Op::ShellIcon)
    }
}

/// Why `PdfOpen` failed (the `failed` answer's byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfFailure {
    Password = 1,
    Unreadable = 2,
}

/// One request as the helper reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub op: Op,
    /// Empty for an op that names no file.
    pub path: PathBuf,
    pub a: u32,
    pub b: u32,
}

/// One answer.
pub enum Reply {
    Picture(Bgra),
    Nothing,
    Numbers(Vec<u32>),
    Failed(u8),
    /// A picture made smaller than the file's own picture, with that size (width, height).
    Sized(u32, u32, Bgra),
}

// (by hand: `Bgra` is rf-win's and has neither; a picture is told by its size, its pixels compared only for equality)
impl std::fmt::Debug for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reply::Picture(p) => write!(f, "Picture({}x{})", p.width, p.height),
            Reply::Nothing => f.write_str("Nothing"),
            Reply::Numbers(v) => write!(f, "Numbers({v:?})"),
            Reply::Failed(why) => write!(f, "Failed({why})"),
            Reply::Sized(w, h, p) => write!(f, "Sized({w}x{h}, {}x{})", p.width, p.height),
        }
    }
}

impl PartialEq for Reply {
    fn eq(&self, other: &Reply) -> bool {
        match (self, other) {
            (Reply::Picture(a), Reply::Picture(b)) => (a.width, a.height) == (b.width, b.height) && a.data == b.data,
            (Reply::Nothing, Reply::Nothing) => true,
            (Reply::Numbers(a), Reply::Numbers(b)) => a == b,
            (Reply::Failed(a), Reply::Failed(b)) => a == b,
            (Reply::Sized(aw, ah, a), Reply::Sized(bw, bh, b)) => (aw, ah) == (bw, bh) && (a.width, a.height) == (b.width, b.height) && a.data == b.data,
            _ => false,
        }
    }
}

/// Whether the protocol carries a picture of this size.
pub fn picture_fits(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= MAX_SIDE && height <= MAX_SIDE && width as u64 * height as u64 <= MAX_PIXELS
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

pub fn write_request(w: &mut impl Write, req: &Request) -> io::Result<()> {
    #[cfg(windows)]
    use std::os::windows::ffi::OsStrExt;
    #[cfg(not(windows))]
    use rf_win::os_ext::ffi::OsStrExt;
    let wide: Vec<u16> = req.path.as_os_str().encode_wide().collect();
    if wide.is_empty() == req.op.names_a_file() || wide.len() > MAX_PATH_UNITS {
        return Err(bad("path length"));
    }
    let mut buf = Vec::with_capacity(17 + wide.len() * 2);
    buf.extend_from_slice(REQUEST_MAGIC);
    buf.push(req.op as u8);
    buf.extend_from_slice(&req.a.to_le_bytes());
    buf.extend_from_slice(&req.b.to_le_bytes());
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
    #[cfg(windows)]
    use std::os::windows::ffi::OsStringExt;
    #[cfg(not(windows))]
    use rf_win::os_ext::ffi::OsStringExt;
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
    let (a, b) = (read_u32(r)?, read_u32(r)?);
    let n = read_u32(r)? as usize;
    if (n == 0) == op.names_a_file() || n > MAX_PATH_UNITS {
        return Err(bad("path length"));
    }
    let mut raw = Vec::new();
    r.take(n as u64 * 2).read_to_end(&mut raw)?;
    if raw.len() != n * 2 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let wide: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Ok(Some(Request { op, path: PathBuf::from(std::ffi::OsString::from_wide(&wide)), a, b }))
}

pub fn write_reply(w: &mut impl Write, reply: &Reply) -> io::Result<()> {
    let mut buf = Vec::with_capacity(5 + match reply {
        Reply::Picture(p) => 8 + p.data.len(),
        Reply::Sized(_, _, p) => 16 + p.data.len(),
        _ => 8,
    });
    buf.extend_from_slice(REPLY_MAGIC);
    match reply {
        Reply::Picture(p) => {
            buf.push(0);
            put_picture(&mut buf, p)?;
        }
        Reply::Sized(w, h, p) => {
            buf.push(4);
            buf.extend_from_slice(&w.to_le_bytes());
            buf.extend_from_slice(&h.to_le_bytes());
            put_picture(&mut buf, p)?;
        }
        Reply::Nothing => buf.push(1),
        Reply::Numbers(v) => {
            if v.len() > MAX_NUMBERS {
                return Err(bad("numbers"));
            }
            buf.push(2);
            buf.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                buf.extend_from_slice(&x.to_le_bytes());
            }
        }
        Reply::Failed(why) => {
            buf.push(3);
            buf.push(*why);
        }
    }
    w.write_all(&buf)?;
    w.flush()
}

fn put_picture(buf: &mut Vec<u8>, p: &Bgra) -> io::Result<()> {
    if !picture_fits(p.width, p.height) || p.data.len() as u64 != p.width as u64 * p.height as u64 * 4 {
        return Err(bad("picture"));
    }
    buf.extend_from_slice(&p.width.to_le_bytes());
    buf.extend_from_slice(&p.height.to_le_bytes());
    buf.extend_from_slice(&p.data);
    Ok(())
}

/// Reads a picture's size and pixels.
fn read_picture(r: &mut impl Read) -> io::Result<Bgra> {
    let (width, height) = (read_u32(r)?, read_u32(r)?);
    if !picture_fits(width, height) {
        return Err(bad("picture size"));
    }
    let want = width as usize * height as usize * 4;
    let mut data = Vec::new();
    r.take(want as u64).read_to_end(&mut data)?;
    if data.len() != want {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(Bgra { width, height, data })
}

/// Reads one answer; a cut or a wrong one is an error. The pixels are read as they come (`take`): a size within the limits that the
/// helper then does not send costs no allocation of that size.
pub fn read_reply(r: &mut impl Read) -> io::Result<Reply> {
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)?;
    if &magic != REPLY_MAGIC {
        return Err(bad("answer magic"));
    }
    let mut status = [0u8; 1];
    r.read_exact(&mut status)?;
    match status[0] {
        0 => read_picture(r).map(Reply::Picture),
        1 => Ok(Reply::Nothing),
        2 => {
            let n = read_u32(r)? as usize;
            if n > MAX_NUMBERS {
                return Err(bad("numbers"));
            }
            (0..n).map(|_| read_u32(r)).collect::<io::Result<Vec<u32>>>().map(Reply::Numbers)
        }
        3 => {
            let mut why = [0u8; 1];
            r.read_exact(&mut why)?;
            Ok(Reply::Failed(why[0]))
        }
        4 => {
            let (w, h) = (read_u32(r)?, read_u32(r)?);
            // (the file's own size: any, but never smaller than the picture made of it)
            let p = read_picture(r)?;
            if w < p.width || h < p.height {
                return Err(bad("sized picture"));
            }
            Ok(Reply::Sized(w, h, p))
        }
        _ => Err(bad("answer status")),
    }
}

/// One live helper as the pool sees it: where requests go, where answers arrive (from a thread that reads the helper's output and
/// ends with it), and how to end it.
struct Conn {
    tx: Box<dyn Write + Send>,
    rx: Receiver<io::Result<Reply>>,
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

    /// The helper's picture for `req` (an op that names a file), or `None` when there is none (see the notes at the top).
    fn ask(&self, req: &Request) -> Option<Bgra> {
        match self.ask_for(req) {
            Asked::Answer(Reply::Picture(p)) => Some(p),
            _ => None,
        }
    }

    /// What became of `req`: the helper's answer, a file that took a helper down (now or earlier in this run), or no helper to ask.
    fn ask_for(&self, req: &Request) -> Asked {
        let path = req.path.as_path();
        if self.bad_files.lock().unwrap_or_else(|e| e.into_inner()).contains(path) {
            return Asked::FileAtFault;
        }
        if self.off() {
            return Asked::NoHelper;
        }
        let Some(taken) = self.take() else { return Asked::NoHelper };
        // again now that it is this request's turn: the ones that waited behind the failure that switched the helper off must not
        // start a helper each (found on a real window: a folder of files that crash the reader started five helpers, not three)
        if self.off() {
            self.give_back(taken);
            return Asked::NoHelper;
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
                    return Asked::NoHelper;
                }
            }
        }
        let Some(mut c) = conn else { return Asked::NoHelper };
        if let Err(e) = write_request(&mut c.tx, req) {
            c.end();
            self.fail(path, &format!("could not be written to ({e})"), false);
            self.give_back(None);
            return Asked::NoHelper;
        }
        let why = match c.rx.recv_timeout(self.limit) {
            Ok(Ok(answer)) => {
                self.failures.store(0, Ordering::Relaxed);
                c.last_used = Instant::now();
                self.give_back(Some(c));
                return Asked::Answer(answer);
            }
            Ok(Err(e)) => format!("died or answered wrongly ({e})"),
            Err(RecvTimeoutError::Timeout) => format!("took over {:?}", self.limit),
            Err(RecvTimeoutError::Disconnected) => "ended without an answer".to_string(),
        };
        c.end();
        self.fail(path, &why, true);
        self.give_back(None);
        Asked::FileAtFault
    }
}

/// What became of a request to the pool.
#[derive(Debug, PartialEq)]
enum Asked {
    /// The helper's answer ("nothing" included: the reader could not read the file, an ordinary outcome).
    Answer(Reply),
    /// The file made a helper die or hang, now or before in this run: not to be read in this process either.
    FileAtFault,
    /// No helper to ask (it could not be started, its turn did not come within the limit, or it was given up on after failing too
    /// often): the caller does what it did before there were helpers.
    NoHelper,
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
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    #[cfg(not(windows))]
    use rf_win::os_ext::CommandExt;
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

/// The preview pane's pictures have helpers of their own, so that a picture never waits behind an Illustrator file's thumbnail; as
/// many as the thumbnail pool's urgent lane has threads (the pane's picture and Quick Look's are made at the same time, and one file
/// that hangs must not hold up the other).
const PICTURE_PERMITS: usize = 2;

fn picture_pool() -> &'static Pool {
    static P: OnceLock<Pool> = OnceLock::new();
    P.get_or_init(|| Pool::new(Box::new(spawn_helper), PICTURE_PERMITS, LIMIT, RECYCLE_AFTER))
}

/// Pictures read with WIC for viewing (DirectLook's HEIC, JPEG XR, camera RAW) have helpers of their own and a longer limit: a camera
/// RAW file's whole picture through Windows' RAW codec, or a big file on a slow share, takes seconds, and a helper killed for being
/// slow marks its file as one that hangs the reader.
const VIEW_LIMIT: Duration = Duration::from_secs(60);

fn view_pool() -> &'static Pool {
    static P: OnceLock<Pool> = OnceLock::new();
    P.get_or_init(|| Pool::new(Box::new(spawn_helper), PICTURE_PERMITS, VIEW_LIMIT, RECYCLE_AFTER))
}

/// Hands the makers to rf-win (once).
pub fn register() {
    rf_win::thumbs::set_pdf_page_thumbnail(pdf_thumbnail);
    rf_win::thumbs::set_pane_picture(pane_picture);
    rf_win::thumbs::set_font_check(font_gate);
    rf_win::thumbs::set_shell_elsewhere(shell_thumbnail);
    rf_win::thumbs::set_icon_elsewhere(shell_icon);
    rf_win::look::decode::set_wic_reader(wic_frame);
}

/// The shell's thumbnail of `path`, a file whose type's thumbnail handler the shell would load into this process (rf-win has checked),
/// made by a helper. Called from the thumbnail workers, never the interface thread.
pub fn shell_thumbnail(path: &Path, size: u32) -> rf_win::thumbs::Elsewhere {
    use rf_win::thumbs::Elsewhere;
    match pool().ask_for(&Request { op: Op::ShellThumbnail, path: path.to_path_buf(), a: size.clamp(16, MAX_SHELL_THUMBNAIL), b: 0 }) {
        Asked::Answer(Reply::Picture(p)) => Elsewhere::Made(p),
        Asked::Answer(_) => Elsewhere::Nothing,
        Asked::FileAtFault => Elsewhere::Refused,
        Asked::NoHelper => Elsewhere::NotThere,
    }
}

/// The shell's icon of `path`, a file whose type's icon handler is another program's (rf-win has checked), asked by a helper. Called
/// from the thumbnail workers, never the interface thread.
pub fn shell_icon(path: &Path, size: u32) -> rf_win::thumbs::Elsewhere {
    use rf_win::thumbs::Elsewhere;
    match pool().ask_for(&Request { op: Op::ShellIcon, path: path.to_path_buf(), a: size.clamp(16, MAX_SHELL_ICON), b: 0 }) {
        Asked::Answer(Reply::Picture(p)) => Elsewhere::Made(p),
        Asked::Answer(_) => Elsewhere::Nothing,
        Asked::FileAtFault => Elsewhere::Refused,
        Asked::NoHelper => Elsewhere::NotThere,
    }
}

/// The largest icon asked of a helper (Windows' largest icons).
const MAX_SHELL_ICON: u32 = 256;

/// The largest shell thumbnail asked of a helper (the grid's largest tiles at 200%).
const MAX_SHELL_THUMBNAIL: u32 = 1024;

/// The fonts a helper has passed in this run, by path, size and time of change: a folder of fonts shown again (scrolled back, a
/// second tab) is not checked again. Bounded: emptied when full.
static FONTS_PASSED: LazyLock<Mutex<HashSet<(PathBuf, u64, Option<SystemTime>)>>> = LazyLock::new(Default::default);
const FONTS_PASSED_MAX: usize = 4096;

/// Whether the shell may make the thumbnail of the font at `path` in this process (rf-win has checked that it is a font file): a
/// helper loads and draws it with DirectWrite first, as DirectLook's font viewer does (`font_check`). Called from the thumbnail
/// workers, never the interface thread.
pub fn font_gate(path: &Path) -> rf_win::thumbs::FontGate {
    use rf_win::thumbs::FontGate;
    let Ok(meta) = std::fs::metadata(path) else { return FontGate::Refused };
    let key = (path.to_path_buf(), meta.len(), meta.modified().ok());
    let passed = || FONTS_PASSED.lock().unwrap_or_else(|e| e.into_inner());
    if passed().contains(&key) {
        return FontGate::Passed;
    }
    match pool().ask_for(&Request { op: Op::FontProbe, path: path.to_path_buf(), a: 0, b: 0 }) {
        Asked::Answer(Reply::Numbers(v)) if v.len() == 3 => {
            let mut set = passed();
            if set.len() >= FONTS_PASSED_MAX {
                set.clear();
            }
            set.insert(key);
            FontGate::Passed
        }
        Asked::Answer(_) | Asked::FileAtFault => FontGate::Refused,
        Asked::NoHelper => FontGate::NotThere,
    }
}

/// The first frame of `path` read with WIC by a helper, its long side `max_side` at most (rf-win asks only up to
/// `WIC_READER_MAX_SIDE`). Called from background work (the viewer's decoding, the thumbnail workers), never the interface thread.
pub fn wic_frame(path: &Path, max_side: u32) -> rf_win::look::decode::WicRead {
    use rf_win::look::decode::{WIC_READER_MAX_SIDE, WicRead};
    let req = Request { op: Op::WicFrame, path: path.to_path_buf(), a: max_side.clamp(1, WIC_READER_MAX_SIDE), b: 0 };
    match view_pool().ask_for(&req) {
        Asked::Answer(Reply::Sized(width, height, picture)) => WicRead::Made { picture, width, height },
        Asked::Answer(_) => WicRead::Unreadable,
        Asked::FileAtFault => WicRead::Refused,
        Asked::NoHelper => WicRead::NotThere,
    }
}

/// The preview pane's picture of the picture file at `path` (rf-win has checked its kind), its long side `size` at most, read with WIC
/// by a helper. Called from the thumbnail pool's urgent lane, never from the interface thread.
pub fn pane_picture(path: &Path, size: u32) -> rf_win::thumbs::PanePicture {
    use rf_win::thumbs::PanePicture;
    match picture_pool().ask_for(&Request { op: Op::Picture, path: path.to_path_buf(), a: size.clamp(16, MAX_PICTURE_SIDE), b: 0 }) {
        Asked::Answer(Reply::Picture(p)) => PanePicture::Made(p),
        Asked::Answer(_) => PanePicture::Unreadable,
        Asked::FileAtFault => PanePicture::Refused,
        Asked::NoHelper => PanePicture::NotThere,
    }
}

/// The longest side of a pane picture asked of the helper (the protocol carries 8192 x 8192).
pub const MAX_PICTURE_SIDE: u32 = 8192;

/// The first page of the PDF at `path` (rf-win has checked that it is one), its long side `size`, drawn by the helper; `None` when
/// the shell is to make the thumbnail. Called from the thumbnail workers, never from the interface thread: it waits for the helper's
/// turn and its answer, at most `LIMIT` each.
pub fn pdf_thumbnail(path: &Path, size: u32) -> Option<Bgra> {
    pool().ask(&Request { op: Op::PdfThumbnail, path: path.to_path_buf(), a: size.clamp(16, 1024), b: 0 })
}

/// The hash of a file's bytes both sides compute (the same program on both): the font the helper checked is the one the viewer
/// loads, not a file changed in between.
pub fn content_hash(data: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    data.hash(&mut h);
    h.finish()
}

/// What the helper made of a font file (`font_check`).
#[derive(Debug, PartialEq)]
pub enum FontCheck {
    /// DirectWrite loaded and drew it: the viewer may hand it to its text system.
    Passed,
    /// DirectWrite does not take it as a font, or the file changed since the viewer read it.
    Unreadable,
    /// The font made a helper die or hang (now or before in this run): not to be loaded in this process.
    Refused,
    /// No helper to ask: the viewer loads the font as before there were helpers.
    NoHelper,
}

/// Has a helper load and draw the font at `path`, whose bytes the viewer has read as `data`, the way the viewer will. Called from
/// the viewer's background work, never the interface thread.
pub fn font_check(path: &Path, data: &[u8]) -> FontCheck {
    let req = Request { op: Op::FontProbe, path: path.to_path_buf(), a: 0, b: 0 };
    match view_pool().ask_for(&req) {
        Asked::Answer(Reply::Numbers(v)) if v.len() == 3 => {
            let theirs = u64::from(v[1]) | (u64::from(v[2]) << 32);
            if theirs == content_hash(data) {
                FontCheck::Passed
            } else {
                log::warn!("look helper: {} changed while it was checked", path.display());
                FontCheck::Unreadable
            }
        }
        Asked::Answer(_) => FontCheck::Unreadable,
        Asked::FileAtFault => FontCheck::Refused,
        Asked::NoHelper => FontCheck::NoHelper,
    }
}

/// A helper of one's own, for a document that is being looked at (the PDF viewer): the helper keeps the document open between
/// requests, and ends when this is dropped. Once it has failed (died, answered wrongly, took over the limit) it is gone for good: every
/// later request is refused at once, and the viewer says the file can no longer be shown.
pub struct Session {
    conn: Option<Conn>,
}

impl Session {
    /// Starts a helper.
    pub fn start() -> io::Result<Session> {
        spawn_helper().map(|c| Session { conn: Some(c) })
    }

    /// The helper's answer to `req`, waiting at most `limit`; the reason when the helper failed (it is ended then).
    pub fn ask(&mut self, req: &Request, limit: Duration) -> Result<Reply, String> {
        let Some(c) = self.conn.as_mut() else { return Err("the helper has already failed".to_string()) };
        let answer = match write_request(&mut c.tx, req) {
            Err(e) => Err(format!("could not be written to ({e})")),
            Ok(()) => match c.rx.recv_timeout(limit) {
                Ok(Ok(a)) => Ok(a),
                Ok(Err(e)) => Err(format!("died or answered wrongly ({e})")),
                Err(RecvTimeoutError::Timeout) => Err(format!("took over {limit:?}")),
                Err(RecvTimeoutError::Disconnected) => Err("ended without an answer".to_string()),
            },
        };
        if let Err(why) = &answer {
            log::warn!("look helper ({:?}): {why}", req.op);
            if let Some(c) = self.conn.take() {
                c.end();
            }
        }
        answer
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(c) = self.conn.take() {
            c.end();
        }
    }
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

    fn thumb(path: &str, size: u32) -> Request {
        Request { op: Op::PdfThumbnail, path: PathBuf::from(path), a: size, b: 0 }
    }

    fn page_op(op: Op, a: u32, b: u32) -> Request {
        Request { op, path: PathBuf::new(), a, b }
    }

    #[test]
    fn a_request_and_an_answer_make_the_round_trip() {
        let mut buf = Vec::new();
        let reqs = [
            thumb("C:\\Designs\\logo \u{1F3A8} 1.ai", 256),
            Request { op: Op::PdfOpen, path: PathBuf::from("C:\\Docs\\a.pdf"), a: 0, b: 0 },
            page_op(Op::PdfSizes, 1, 64),
            page_op(Op::PdfRender, 7, 1200),
            Request { op: Op::Picture, path: PathBuf::from("D:\\Foto\\IMG_0001.JPG"), a: 1000, b: 0 },
            Request { op: Op::WicFrame, path: PathBuf::from("D:\\Foto\\IMG_0002.HEIC"), a: 8192, b: 0 },
            Request { op: Op::FontProbe, path: PathBuf::from("C:\\Fonts\\Yazı Tipi.otf"), a: 0, b: 0 },
            Request { op: Op::ShellThumbnail, path: PathBuf::from("D:\\Belgeler\\çizim.odg"), a: 256, b: 0 },
            Request { op: Op::ShellIcon, path: PathBuf::from("D:\\Projeler\\uygulama.sln"), a: 48, b: 0 },
        ];
        for q in &reqs {
            write_request(&mut buf, q).unwrap();
        }
        let mut r = &buf[..];
        for q in &reqs {
            assert_eq!(read_request(&mut r).unwrap().as_ref(), Some(q));
        }
        assert_eq!(read_request(&mut r).unwrap(), None, "a clean end");

        let mut buf = Vec::new();
        let replies = [
            Reply::Picture(pic(5, 3)),
            Reply::Nothing,
            Reply::Numbers(vec![3, 1.5f32.to_bits(), 0]),
            Reply::Numbers(Vec::new()),
            Reply::Failed(1),
            Reply::Sized(6000, 4000, pic(6, 4)),
        ];
        for a in &replies {
            write_reply(&mut buf, a).unwrap();
        }
        let mut r = &buf[..];
        for a in &replies {
            assert_eq!(&read_reply(&mut r).unwrap(), a);
        }
        // a tall page: within the pixels, over the old 8192 a side
        let mut buf = Vec::new();
        write_reply(&mut buf, &Reply::Picture(Bgra { width: 4, height: 9000, data: vec![7; 4 * 9000 * 4] })).unwrap();
        assert!(matches!(read_reply(&mut &buf[..]).unwrap(), Reply::Picture(p) if p.height == 9000));
    }

    /// Every cut of a good message and a heap of bad ones are errors: never a panic, never a huge allocation that is believed.
    #[test]
    fn cut_and_garbage_input_is_an_error() {
        let mut req = Vec::new();
        write_request(&mut req, &thumb("C:\\a\\b.ai", 128)).unwrap();
        for n in 1..req.len() {
            assert!(read_request(&mut &req[..n]).is_err(), "request cut at {n}");
        }
        for a in [Reply::Picture(pic(4, 4)), Reply::Numbers(vec![1, 2, 3]), Reply::Failed(2), Reply::Sized(40, 30, pic(4, 3))] {
            let mut rep = Vec::new();
            write_reply(&mut rep, &a).unwrap();
            for n in 0..rep.len() {
                assert!(read_reply(&mut &rep[..n]).is_err(), "{a:?} cut at {n}");
            }
        }
        // a file named for an op on the open document, and none for an op on a file
        let mut named = Vec::new();
        write_request(&mut named, &thumb("C:\\a\\b.ai", 128)).unwrap();
        named[4] = Op::PdfRender as u8;
        assert!(read_request(&mut &named[..]).is_err(), "a path where none belongs");
        let mut none = Vec::new();
        write_request(&mut none, &page_op(Op::PdfRender, 0, 100)).unwrap();
        none[4] = Op::PdfOpen as u8;
        assert!(read_request(&mut &none[..]).is_err(), "no path where one belongs");
        let mut many = REPLY_MAGIC.to_vec();
        many.push(2);
        many.extend_from_slice(&(MAX_NUMBERS as u32 + 1).to_le_bytes());
        many.extend_from_slice(&vec![0u8; (MAX_NUMBERS + 1) * 4]);
        assert!(read_reply(&mut &many[..]).is_err(), "too many numbers");
        // a sized picture whose file is said to be smaller than the picture made of it
        let mut small = REPLY_MAGIC.to_vec();
        small.push(4);
        for x in [3u32, 3, 4, 3] {
            small.extend_from_slice(&x.to_le_bytes());
        }
        small.extend_from_slice(&[0u8; 4 * 3 * 4]);
        assert!(read_reply(&mut &small[..]).is_err(), "a file smaller than its picture");
        // a wrong magic, an unknown op, a zero or oversized length, an unknown status, an oversized picture
        assert!(read_request(&mut &b"XXXX\x01\0\0\0\0\0\0\0\0\0\0\0\0"[..]).is_err());
        let mut unknown = req.clone();
        unknown[4] = 0;
        assert!(read_request(&mut &unknown[..]).is_err(), "op 0");
        unknown[4] = 200;
        assert!(read_request(&mut &unknown[..]).is_err(), "op 200");
        let mut z = REQUEST_MAGIC.to_vec();
        z.extend_from_slice(&[1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(read_request(&mut &z[..]).is_err(), "no path");
        let mut huge = REQUEST_MAGIC.to_vec();
        huge.push(1);
        huge.extend_from_slice(&256u32.to_le_bytes());
        huge.extend_from_slice(&0u32.to_le_bytes());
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
        let mut pixels = REPLY_MAGIC.to_vec();
        pixels.push(0);
        pixels.extend_from_slice(&MAX_SIDE.to_le_bytes());
        pixels.extend_from_slice(&MAX_SIDE.to_le_bytes());
        assert!(read_reply(&mut &pixels[..]).is_err(), "each side within the limit, the pixels over it");
        let mut promised = REPLY_MAGIC.to_vec();
        promised.push(0);
        promised.extend_from_slice(&8192u32.to_le_bytes());
        promised.extend_from_slice(&8192u32.to_le_bytes());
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
        assert!(write_reply(&mut Vec::new(), &Reply::Picture(Bgra { width: 2, height: 2, data: vec![0; 3] })).is_err());
        assert!(write_reply(&mut Vec::new(), &Reply::Picture(Bgra { width: MAX_SIDE + 1, height: 1, data: vec![0; (MAX_SIDE as usize + 1) * 4] })).is_err());
        assert!(write_reply(&mut Vec::new(), &Reply::Numbers(vec![0; MAX_NUMBERS + 1])).is_err());
        assert!(write_request(&mut Vec::new(), &thumb("", 1)).is_err());
        assert!(write_request(&mut Vec::new(), &Request { op: Op::PdfSizes, path: PathBuf::from("C:\\a.pdf"), a: 0, b: 1 }).is_err());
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
        answers: Sender<io::Result<Reply>>,
    }

    impl Write for Fake {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            let d = *self.does.lock().unwrap();
            match d {
                Does::Picture => self.answers.send(Ok(Reply::Picture(pic(2, 2)))).ok(),
                Does::Nothing => self.answers.send(Ok(Reply::Nothing)).ok(),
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
        r.pool.ask(&thumb(&format!("C:\\d\\{name}.ai"), 256))
    }

    fn fake_conn(does: Arc<Mutex<Does>>, killed: Arc<AtomicUsize>) -> Conn {
        let (tx, rx) = channel();
        Conn {
            tx: Box::new(Fake { does, answers: tx }),
            rx,
            kill: Box::new(move || {
                killed.fetch_add(1, Ordering::Relaxed);
            }),
            last_used: Instant::now(),
        }
    }

    /// A session's helper answers until it fails; then it is ended once and every later request is refused without waiting.
    #[test]
    fn a_session_that_failed_is_gone_for_good() {
        let does = Arc::new(Mutex::new(Does::Picture));
        let killed = Arc::new(AtomicUsize::new(0));
        let mut s = Session { conn: Some(fake_conn(does.clone(), killed.clone())) };
        let render = page_op(Op::PdfRender, 0, 100);
        assert!(matches!(s.ask(&render, Duration::from_millis(500)), Ok(Reply::Picture(_))));
        *does.lock().unwrap() = Does::Nothing;
        assert_eq!(s.ask(&render, Duration::from_millis(500)), Ok(Reply::Nothing));
        *does.lock().unwrap() = Does::Hang;
        let t = Instant::now();
        assert!(s.ask(&render, Duration::from_millis(80)).is_err());
        assert!(t.elapsed() < Duration::from_millis(1500));
        assert_eq!(killed.load(Ordering::Relaxed), 1);
        *does.lock().unwrap() = Does::Picture;
        let t = Instant::now();
        assert!(s.ask(&render, Duration::from_secs(5)).is_err(), "gone");
        assert!(t.elapsed() < Duration::from_millis(100), "refused at once");
        drop(s);
        assert_eq!(killed.load(Ordering::Relaxed), 1, "ended once");
    }

    /// A session ends its helper when it is dropped (the viewer closed), and one whose helper died is ended too.
    #[test]
    fn a_session_ends_its_helper() {
        let does = Arc::new(Mutex::new(Does::Picture));
        let killed = Arc::new(AtomicUsize::new(0));
        drop(Session { conn: Some(fake_conn(does.clone(), killed.clone())) });
        assert_eq!(killed.load(Ordering::Relaxed), 1);
        *does.lock().unwrap() = Does::Die;
        let mut s = Session { conn: Some(fake_conn(does, killed.clone())) };
        assert!(s.ask(&page_op(Op::PdfSizes, 0, 4), Duration::from_millis(500)).is_err());
        assert_eq!(killed.load(Ordering::Relaxed), 2);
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

    /// The pane tells three outcomes apart: an answer (read or not), a file that took a helper down (its icon, and never read in the
    /// file manager itself), and no helper at all (read in the file manager, as before there were helpers).
    #[test]
    fn a_failed_file_is_told_from_a_missing_helper() {
        let r = rig(500, 60_000);
        let pic = |name: &str| Request { op: Op::Picture, path: PathBuf::from(format!("C:\\p\\{name}.jpg")), a: 800, b: 0 };
        assert!(matches!(r.pool.ask_for(&pic("ok")), Asked::Answer(Reply::Picture(_))));
        set(&r, Does::Nothing);
        assert_eq!(r.pool.ask_for(&pic("unreadable")), Asked::Answer(Reply::Nothing));
        set(&r, Does::Die);
        assert_eq!(r.pool.ask_for(&pic("crashes")), Asked::FileAtFault);
        set(&r, Does::Picture);
        assert_eq!(r.pool.ask_for(&pic("crashes")), Asked::FileAtFault, "and stays so for the run, without a helper being asked");
        assert_eq!(r.spawned.load(Ordering::Relaxed), 1, "no new helper was started for the refused file");
        set(&r, Does::Hang);
        assert_eq!(r.pool.ask_for(&pic("hangs")), Asked::FileAtFault);
        *r.cannot_start.lock().unwrap() = true;
        assert_eq!(r.pool.ask_for(&pic("other")), Asked::NoHelper, "a helper that cannot be started is no fault of the file");
        assert!(r.pool.off(), "three failures in a row");
        *r.cannot_start.lock().unwrap() = false;
        assert_eq!(r.pool.ask_for(&pic("later")), Asked::NoHelper, "off for the run");
        assert_eq!(r.pool.ask_for(&pic("crashes")), Asked::FileAtFault, "a file at fault stays refused when the helper is off too");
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
