//! One running copy per user, with rf-win's names: the first process holds a lock on a file and serves a socket beside it; later
//! launches send their arguments through the socket and exit.
//!
//! The lock (`flock`) goes with the process that holds it, however it ends, so a file left behind by a crash means nothing. The same
//! is true of a socket nobody listens on: it refuses, and the next first instance puts its own in its place. Both are in a folder only
//! the user can enter, so nobody else can send the app anything.

use std::fs::{DirBuilder, File, OpenOptions, TryLockError};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// A message longer than this is cut, as on Windows.
const LONGEST: u64 = 64 * 1024;

/// A socket's whole path may have 107 bytes: what the folder and a name may take of it.
const DIR_MAX: usize = 40;
const NAME_MAX: usize = 50;

/// The folder of the locks and sockets: in the session's own (`XDG_RUNTIME_DIR`), else in `/tmp`. `None` when neither can be had for
/// this user alone; every launch then runs by itself.
fn folder() -> Option<&'static Path> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let me = rustix::process::geteuid().as_raw();
            let session = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).and_then(|d| folder_in(&d, me));
            let found = session.or_else(|| private(&std::env::temp_dir().join(format!("rusty-explorer-{me}")), me));
            if found.is_none() {
                log::warn!("single instance: no private folder for the socket; every launch runs by itself");
            }
            found
        })
        .as_deref()
}

/// Our folder in the session's. Not when that belongs to somebody else: `sudo -E` keeps the variable, and root's files in the user's
/// folder would lock the user's own copy out.
fn folder_in(session: &Path, me: u32) -> Option<PathBuf> {
    let usable = session.is_absolute() && std::fs::metadata(session).is_ok_and(|m| m.is_dir() && m.uid() == me);
    let d = session.join("rusty-explorer");
    (usable && d.as_os_str().len() <= DIR_MAX).then(|| private(&d, me)).flatten()
}

/// `d`, made when it is not there, if it is a real folder of ours that nobody else can enter. (In `/tmp` anybody may have made it
/// first.)
fn private(d: &Path, me: u32) -> Option<PathBuf> {
    let _ = DirBuilder::new().mode(0o700).create(d);
    let m = std::fs::symlink_metadata(d).ok()?;
    (m.is_dir() && m.uid() == me && m.mode() & 0o077 == 0).then(|| d.to_path_buf())
}

/// (lock file, socket) for an app: Rusty Explorer and DirectLook are separate instance groups. Empty texts when there is no folder.
pub(crate) fn names_for(app: &str) -> (String, String) {
    let Some(dir) = folder() else { return Default::default() };
    // (a separate settings folder is a separate group, as on Windows: a test's launch must not land in the user's window)
    let name = file_name(app, std::env::var_os("RUSTY_EXPLORER_CONFIG_DIR").as_deref());
    let at = |end: &str| dir.join(format!("{name}{end}")).to_string_lossy().into_owned();
    (at(".lock"), at(".sock"))
}

fn file_name(app: &str, config_dir: Option<&std::ffi::OsStr>) -> String {
    use std::hash::{Hash, Hasher};
    let hash = |what: &[u8]| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        what.hash(&mut h);
        format!("-{:08x}", h.finish() as u32)
    };
    let mut name: String = app.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    // (a name that had to be changed keeps apart from one that is spelled so)
    if name != app || name.len() > NAME_MAX - 9 {
        name.truncate(NAME_MAX - 18);
        name += &hash(app.as_bytes());
    }
    if let Some(d) = config_dir {
        name += &hash(d.as_encoded_bytes());
    }
    name
}

pub(crate) enum Lock {
    Ours(File),
    /// Another process (or another guard of this one) has it.
    Held,
    Error,
}

fn open_lock(path: &str) -> Option<File> {
    if path.is_empty() {
        return None;
    }
    // (never deleted: a process that waits on the old file and one that makes a new one would both be first)
    OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(path).map_err(|e| log::warn!("single instance: {path}: {e}")).ok()
}

pub(crate) fn lock(path: &str) -> Lock {
    let Some(f) = open_lock(path) else { return Lock::Error };
    match f.try_lock() {
        Ok(()) => Lock::Ours(f),
        Err(TryLockError::WouldBlock) => Lock::Held,
        Err(TryLockError::Error(e)) => {
            log::warn!("single instance: {path}: {e}");
            Lock::Error
        }
    }
}

/// [`lock`], waiting a moment for one that is held only to look at it.
fn lock_soon(path: &str, limit: Duration) -> Option<File> {
    let until = Instant::now() + limit;
    loop {
        match lock(path) {
            Lock::Ours(f) => return Some(f),
            Lock::Held if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
            _ => return None,
        }
    }
}

pub enum Role {
    /// We are the first instance. Keep the guard alive for the process lifetime.
    Primary(InstanceGuard),
    /// Another instance is running and received our message.
    Forwarded,
}

/// The lock of a first instance; none for a process that runs beside one that does not answer.
pub struct InstanceGuard(pub(crate) Option<File>);

/// Let go in so many words: a program that is being started has a copy of the open file until it runs, and closing ours alone would leave
/// the lock with that copy.
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            let _ = f.unlock();
        }
    }
}

/// A sign that another program of the bundle can see and wait on: "`what` is there now". A lock of its own, so the other side learns
/// that it is gone on a release and on the owner's death alike.
pub struct Presence(File);

/// As for [`InstanceGuard`].
impl Drop for Presence {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn presence_name(what: &str) -> String {
    names_for(&format!("{what}-here")).0
}

/// Says "`what` is there" until the guard is dropped. `None` when the sign could not be made ours.
pub fn announce(what: &str) -> Option<Presence> {
    // (one who waited for the last owner holds it for a moment: ours once that is done)
    lock_soon(&presence_name(what), Duration::from_secs(1)).map(Presence)
}

/// Is `what` announced (see [`announce`]) at this moment?
pub fn is_announced(what: &str) -> bool {
    // (shared: two that look at the same time do not see each other)
    open_lock(&presence_name(what)).is_some_and(|f| matches!(f.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

/// Blocks until the announcement of `what` is taken back or its owner is gone. `false` at once when nothing is announced.
pub fn wait_until_gone(what: &str) -> bool {
    let Some(f) = open_lock(&presence_name(what)) else { return false };
    match f.try_lock_shared() {
        Err(TryLockError::WouldBlock) => f.lock_shared().is_ok(),
        _ => false,
    }
}

/// Root's copy has a folder of its own: the two never meet, and neither stands in the other's way.
pub fn runs_elevated_elsewhere(_app: &str) -> bool {
    false
}

/// A few words said before any window of the app exists. Linux has no message box that is always there.
pub fn notice(title: &str, text: &str) {
    log::warn!("{title}: {text}");
    eprintln!("{title}: {text}");
}

/// Decides the role. `message` is sent to the primary when one exists ("" = just focus a new window/tab).
pub fn acquire(message: &str) -> Role {
    acquire_app(&instance_name(), message)
}

/// "rusty-explorer", or "rusty-explorer-NAME" with `RUSTY_EXPLORER_INSTANCE=NAME`: a copy that is a single instance of its own.
pub fn instance_name() -> String {
    match std::env::var("RUSTY_EXPLORER_INSTANCE") {
        Ok(n) if !n.is_empty() => format!("rusty-explorer-{n}"),
        _ => "rusty-explorer".to_string(),
    }
}

/// [`acquire`] for another application of the bundle (e.g. "directlook").
pub fn acquire_app(app: &str, message: &str) -> Role {
    let (lock_file, socket) = names_for(app);
    // The primary may still be starting its socket: retry briefly. (Or it ends just now, and then the lock is free.)
    for _ in 0..40 {
        match lock(&lock_file) {
            Lock::Ours(f) => return Role::Primary(InstanceGuard(Some(f))),
            Lock::Error => break,
            Lock::Held if send(&socket, message) => return Role::Forwarded,
            Lock::Held => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    // Primary unresponsive (hung or exiting): run on our own.
    Role::Primary(InstanceGuard(None))
}

/// Sends `message` to the running instance of `app` (false if none answers).
pub fn send_to(app: &str, message: &str) -> bool {
    send(&names_for(app).1, message)
}

fn send(socket: &str, message: &str) -> bool {
    let Some(mut s) = connect(socket) else { return false };
    // (one write: a line that is cut would be taken for a message of its own)
    s.write_all(format!("{message}\n").as_bytes()).is_ok()
}

/// A connection to the instance that listens on `socket`. A write to one that has stopped reading ends after a second.
pub(crate) fn connect(socket: &str) -> Option<UnixStream> {
    if socket.is_empty() {
        return None;
    }
    let s = UnixStream::connect(socket).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(1))).ok()?;
    Some(s)
}

/// Puts a socket of ours at `path`, in place of whatever is there: a crashed copy's that nobody listens on, or one of a copy that is
/// going down or hangs, beside which this one was made the first. Made under a name of its own and moved over, so there is never a
/// moment without one (a sender takes that for "nobody there"). The copy that had it goes on serving who is connected already.
fn bind(path: &str) -> std::io::Result<UnixListener> {
    static MADE: AtomicU32 = AtomicU32::new(0);
    let new = format!("{}.{}.{}", path.trim_end_matches(".sock"), std::process::id(), MADE.fetch_add(1, Ordering::Relaxed) % 10_000);
    let _ = std::fs::remove_file(&new);
    let listener = UnixListener::bind(&new)?;
    std::fs::rename(&new, path).inspect_err(|_| _ = std::fs::remove_file(&new))?;
    Ok(listener)
}

/// Serves `socket` on this thread, each client handed to `on_client`. Returns only when the socket cannot be made.
pub(crate) fn listen(socket: &str, on_client: impl Fn(UnixStream)) {
    if socket.is_empty() {
        return;
    }
    let listener = match bind(socket) {
        Ok(l) => l,
        Err(e) => {
            log::warn!("single instance socket failed: {e}");
            return;
        }
    };
    loop {
        match listener.accept() {
            Ok((s, _)) => on_client(s),
            // (no more files to open, say: never a tight loop)
            Err(e) => {
                log::warn!("single instance socket: {e}");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// Serves the socket on a background thread; each received line is passed to `on_message`.
pub fn serve(on_message: impl Fn(String) + Send + Sync + 'static) {
    serve_app(&instance_name(), on_message)
}

/// [`serve`] for another application of the bundle.
pub fn serve_app(app: &str, on_message: impl Fn(String) + Send + Sync + 'static) {
    let on_message = Arc::new(on_message);
    let (_, socket) = names_for(app);
    std::thread::Builder::new()
        .name("rf-instance-pipe".into())
        .spawn(move || {
            listen(&socket, |s| {
                // Read each client on its own thread so a stalled client can't block the next one.
                let cb = on_message.clone();
                std::thread::spawn(move || {
                    let mut all = Vec::new();
                    let _ = s.take(LONGEST).read_to_end(&mut all);
                    for line in String::from_utf8_lossy(&all).lines() {
                        cb(line.to_string());
                    }
                });
            })
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};

    fn app(tag: &str) -> String {
        format!("rf-test-{tag}-{}", std::process::id())
    }

    fn served(app: &str) -> Receiver<String> {
        let (tx, rx) = channel();
        serve_app(app, move |m| {
            let _ = tx.send(m);
        });
        let t = Instant::now();
        while !send_to(app, "up") {
            assert!(t.elapsed().as_secs() < 5, "socket never came up");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "up");
        rx
    }

    #[test]
    fn names_stay_apart_and_fit_a_socket() {
        let long = "x".repeat(300);
        let names = [file_name("a/b", None), file_name("a_b", None), file_name("../a", None), file_name("a_b", Some("/c".as_ref())), file_name(&long, None), file_name(&(long.clone() + "y"), None), file_name("ไทย", None)];
        for (i, n) in names.iter().enumerate() {
            assert!(n.is_ascii() && !n.contains('/') && n.len() <= NAME_MAX, "{n}");
            assert!(!names[..i].contains(n), "{n}");
        }
        assert!(DIR_MAX + 1 + NAME_MAX + ".4194304.9999".len() <= 107);
    }

    #[test]
    fn the_folder_is_ours_alone() {
        use std::os::unix::fs::PermissionsExt;
        let me = rustix::process::geteuid().as_raw();
        let base = std::env::temp_dir().join(format!("rf-si-{}", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        let d = base.join("d");
        assert_eq!(private(&d, me), Some(d.clone()));
        assert_eq!(private(&d, me), Some(d.clone()), "there already");
        assert_eq!(private(&d, me + 1), None, "somebody else's");
        assert_eq!(folder_in(&base, me + 1), None);
        let link = base.join("l");
        std::os::unix::fs::symlink(&d, &link).unwrap();
        assert_eq!(private(&link, me), None, "a link");
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(private(&d, me), None, "others can enter");
        std::fs::write(base.join("f"), "").unwrap();
        assert_eq!(private(&base.join("f"), me), None);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn the_second_is_forwarded_and_the_next_first_replaces_a_dead_socket() {
        let app = app("role");
        assert!(!send_to(&app, "nobody"));
        let Role::Primary(guard) = acquire_app(&app, "x") else { panic!("nobody ran") };
        // a crashed copy's socket: the file is there and nobody listens
        drop(UnixListener::bind(names_for(&app).1).unwrap());
        // (a program another test is starting has the socket too until it runs, for a moment)
        let t = Instant::now();
        while send_to(&app, "dead") {
            assert!(t.elapsed().as_secs() < 5, "nobody listens");
        }
        let rx = served(&app);
        assert!(matches!(acquire_app(&app, "/a b/ไทย"), Role::Forwarded));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "/a b/ไทย");
        // the next first one gets what is sent, though the last one's thread still listens
        // (a program that is being started just then has the file as well)
        let _copy = guard.0.as_ref().unwrap().try_clone().unwrap();
        drop(guard);
        let Role::Primary(next_guard) = acquire_app(&app, "x") else { panic!("the lock was free") };
        assert!(next_guard.0.is_some(), "the lock was free");
        let (tx, next) = channel();
        serve_app(&app, move |m| {
            let _ = tx.send(m);
        });
        let t = Instant::now();
        while next.recv_timeout(Duration::from_millis(5)).is_err() {
            assert!(t.elapsed().as_secs() < 5);
            assert!(send_to(&app, "b"), "there is always a socket");
        }
    }

    #[test]
    fn messages_sent_one_right_after_the_other_all_arrive() {
        let app = app("burst");
        let rx = served(&app);
        for i in 0..200 {
            assert!(send_to(&app, "ping") && send_to(&app, &format!("stop {i}")));
        }
        let mut got: Vec<String> = (0..400).map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        got.sort();
        got.dedup();
        assert_eq!(got.len(), 201);
    }

    #[test]
    fn a_message_without_end_is_cut() {
        let app = app("long");
        let rx = served(&app);
        let mut s = connect(&names_for(&app).1).unwrap();
        let _ = s.write_all(&vec![b'a'; 3 * LONGEST as usize]);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().len() as u64, LONGEST);
    }

    #[test]
    fn a_presence_is_seen_and_its_end_is_waited_for() {
        let what = app("here");
        assert!(!is_announced(&what));
        assert!(!wait_until_gone(&what), "nothing announced: no wait");
        let here = announce(&what).expect("announced");
        assert!(is_announced(&what));
        let (tx, started) = channel();
        let waiter = {
            let what = what.clone();
            std::thread::spawn(move || {
                let _ = tx.send(());
                wait_until_gone(&what)
            })
        };
        // (on a busy machine the thread may take long to begin, and would find nothing to wait for)
        started.recv().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!waiter.is_finished(), "it waits while the owner keeps the sign");
        drop(here);
        assert!(waiter.join().unwrap());
        assert!(!is_announced(&what));
    }

    #[test]
    fn an_owner_that_is_killed_is_gone() {
        let what = app("killed");
        // (util-linux's `flock` as the other process: it takes the same lock, and runs the command in its own place)
        let Ok(mut owner) = std::process::Command::new("flock").args(["-x", "-F", &presence_name(&what), "sleep", "60"]).spawn() else { return };
        let t = Instant::now();
        while !is_announced(&what) {
            assert!(t.elapsed().as_secs() < 5);
            std::thread::sleep(Duration::from_millis(5));
        }
        owner.kill().unwrap();
        owner.wait().unwrap();
        assert!(!is_announced(&what));
        assert!(announce(&what).is_some());
    }
}
