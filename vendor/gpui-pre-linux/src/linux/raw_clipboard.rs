//! Rusty Explorer's addition (see VENDORED.md): the clipboard by its formats (MIME types), for what GPUI's own clipboard does not
//! carry, such as the files of a file manager.
//!
//! [`sequence`] and [`formats`] answer from memory and may be asked for every frame. [`read`] and [`write`] wait (for the program that
//! copied, and for the interface thread) and belong on a thread of the app's own, never on the interface thread.

use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use std::os::fd::AsRawFd;

/// What is on the clipboard as its formats and their bytes.
pub type Formats = Vec<(String, Vec<u8>)>;
type Reader = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// More than this is not taken from another program.
const MAX_READ: usize = 256 << 20;
/// How long another program may take over its answer: between two pieces, and in all.
const READ_STEP: Duration = Duration::from_secs(4);
const READ_ALL: Duration = Duration::from_secs(60);
/// How long the interface thread may take to put something on the clipboard.
const WRITE_WAIT: Duration = Duration::from_secs(5);

enum Content {
    Nothing,
    Own(Arc<Formats>),
    Foreign { formats: Vec<String>, read: Reader },
}

struct State {
    /// The number of what is there now, and the highest one given so far.
    now: u32,
    last: u32,
    /// What this program put there last, with its number: the display server tells us about our own offers too, and a second time
    /// each time the window gets the keyboard back.
    own: Option<(u32, Arc<Formats>)>,
    content: Content,
}

impl State {
    const fn new() -> Self {
        Self { now: 0, last: 0, own: None, content: Content::Nothing }
    }

    fn change(&mut self, content: Content) {
        self.last = self.last.wrapping_add(1);
        self.now = self.last;
        self.content = content;
    }

    fn own(&mut self, formats: Formats) {
        let formats = Arc::new(formats);
        self.change(Content::Own(formats.clone()));
        self.own = Some((self.now, formats));
    }

    fn own_again(&mut self) {
        if let Some((number, formats)) = self.own.clone() {
            self.now = number;
            self.content = Content::Own(formats);
        }
    }

    fn foreign(&mut self, formats: Vec<String>, read: Reader) {
        self.change(Content::Foreign { formats, read });
    }

    fn nothing(&mut self) {
        if !matches!(self.content, Content::Nothing) {
            self.change(Content::Nothing);
        }
    }

    fn formats(&self) -> Vec<String> {
        match &self.content {
            Content::Nothing => Vec::new(),
            Content::Own(all) => all.iter().map(|(f, _)| f.clone()).collect(),
            Content::Foreign { formats, .. } => formats.clone(),
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State::new());

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A request to put something on the clipboard (nothing at all for no formats), carried out on the interface thread.
pub(crate) struct Write {
    pub formats: Formats,
    answer: SyncSender<anyhow::Result<()>>,
}

impl Write {
    pub fn answer(self, result: anyhow::Result<()>) {
        let _ = self.answer.try_send(result);
    }
}

static WRITER: Mutex<Option<calloop::channel::Sender<Write>>> = Mutex::new(None);

/// The requests of [`write`], for the display connection that now carries them out.
pub(crate) fn connect() -> calloop::channel::Channel<Write> {
    let (tx, rx) = calloop::channel::channel();
    *WRITER.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    rx
}

pub(crate) fn own(formats: Formats) {
    state().own(formats);
}

pub(crate) fn own_again() {
    state().own_again();
}

pub(crate) fn foreign(formats: Vec<String>, read: Reader) {
    state().foreign(formats, read);
}

pub(crate) fn nothing() {
    state().nothing();
}

/// A number that changes whenever the clipboard holds something else.
pub fn sequence() -> u32 {
    state().now
}

/// The formats the clipboard can be read in now.
pub fn formats() -> Vec<String> {
    state().formats()
}

/// The clipboard's content in one of its [`formats`]. Blocking: the program that copied it is asked for it.
pub fn read(format: &str) -> Option<Vec<u8>> {
    let reader = match &state().content {
        Content::Nothing => return None,
        Content::Own(all) => return all.iter().find(|(f, _)| f == format).map(|(_, bytes)| bytes.clone()),
        Content::Foreign { formats, read } => {
            if !formats.iter().any(|f| f == format) {
                return None;
            }
            read.clone()
        }
    };
    // (asked with nothing locked: the other program may take its time)
    reader(format).filter(|bytes| !bytes.is_empty() && bytes.len() <= MAX_READ)
}

/// Puts `formats` on the clipboard in the place of what is there; none at all empties it. Blocking, and an error on the interface
/// thread, which carries it out. On Wayland only a program whose window the user is working in may do this.
pub fn write(formats: Formats) -> anyhow::Result<()> {
    let (answer, result) = sync_channel(1);
    let sender = WRITER.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(sender) = sender else { anyhow::bail!("no display to copy on") };
    sender.send(Write { formats, answer }).map_err(|_| anyhow::anyhow!("the display is gone"))?;
    result.recv_timeout(WRITE_WAIT).map_err(|_| anyhow::anyhow!("the interface did not answer"))?
}

/// The text of `formats` (for GPUI's own clipboard, which reads what the app itself copied from its memory).
pub(crate) fn text_of(formats: &Formats) -> String {
    let text = formats.iter().find(|(f, _)| f == "text/plain;charset=utf-8");
    text.map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned()).unwrap_or_default()
}

/// All that comes out of a pipe another program writes into, within the limits above.
pub(crate) fn read_pipe(mut pipe: filedescriptor::FileDescriptor) -> Option<Vec<u8>> {
    use std::io::Read;
    let end = Instant::now() + READ_ALL;
    pipe.set_non_blocking(true).ok()?;
    let mut all = Vec::new();
    let mut piece = [0u8; 64 << 10];
    loop {
        let wait = READ_STEP.min(end.saturating_duration_since(Instant::now()));
        let mut fds = [filedescriptor::pollfd { fd: pipe.as_raw_fd(), events: filedescriptor::POLLIN, revents: 0 }];
        match filedescriptor::poll(&mut fds, Some(wait)) {
            Ok(0) => {
                log::info!("clipboard: the program that copied did not answer in time");
                return None;
            }
            Ok(_) => {}
            Err(filedescriptor::Error::Poll(e)) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
        match pipe.read(&mut piece) {
            Ok(0) => return Some(all),
            Ok(n) if all.len() + n > MAX_READ => return None,
            Ok(n) => all.extend_from_slice(&piece[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) => {}
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(format: &str, bytes: &[u8]) -> Formats {
        vec![(format.to_string(), bytes.to_vec())]
    }

    /// The number is what a cut's marks and a late copy go by: it stays while the same thing is there.
    #[test]
    fn the_number_follows_what_is_there() {
        let mut s = State::new();
        s.nothing();
        assert_eq!(s.now, 0, "empty from the start");
        s.own(one("a", b"1"));
        let ours = s.now;
        s.own_again();
        assert_eq!(s.now, ours, "our own offer coming back is no change");
        s.foreign(vec!["b".into()], Arc::new(|_| None));
        assert_ne!(s.now, ours);
        assert_eq!(s.formats(), ["b"]);
        // an offer of ours that was on its way while another program's arrived
        s.own_again();
        assert_eq!((s.now, s.formats()), (ours, vec!["a".to_string()]));
        s.nothing();
        let empty = s.now;
        assert_ne!(empty, ours);
        s.nothing();
        assert_eq!(s.now, empty, "still empty");
        s.own(one("a", b"1"));
        assert!(s.now != ours && s.now != empty, "a number is never given twice");
    }

    #[test]
    fn a_pipe_is_read_to_its_end() {
        use std::io::Write as _;
        let mut pipe = filedescriptor::Pipe::new().unwrap();
        let writer = std::thread::spawn(move || {
            pipe.write.write_all(&vec![7u8; 300_000]).unwrap();
        });
        assert_eq!(read_pipe(pipe.read).unwrap().len(), 300_000);
        writer.join().unwrap();
    }
}
