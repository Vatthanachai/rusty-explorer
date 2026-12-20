//! What every file operation of the app is given and answers with: the kind of transfer, the tracker its progress, pause and cancel go
//! through, and the names for what was left. It calls no system, so rf-linux has it too (docs/linux-plan.th.md); the app finds all of
//! it in `fileops`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Why the system could not do an item: the shell engine's code on Windows, the file call's error elsewhere.
#[cfg(windows)]
pub type Failure = windows::core::HRESULT;
#[cfg(not(windows))]
pub type Failure = std::io::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Copy,
    Move,
}

/// An item is open in another program (or held by one), so it can't be renamed, moved or deleted now: where the shell's engine
/// would have shown its "File In Use" / "Folder In Use" window, the app shows its own (`rf_win::lockers` names the programs).
#[derive(Debug)]
pub struct InUse;

impl std::fmt::Display for InUse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the item is open in another program")
    }
}

impl std::error::Error for InUse {}

/// Bytes done and bytes in all, for an operation whose engine knows them (our copy engine,
/// the archive code). `on_progress` only carries abstract units, which is enough for a
/// percentage but not for a speed in MB/s; the interface reads this when a progress report
/// arrives. Both stay 0 for the shell's engine and for operations counted in items.
#[derive(Default)]
pub struct ByteProgress {
    done: std::sync::atomic::AtomicU64,
    total: std::sync::atomic::AtomicU64,
}

impl ByteProgress {
    pub fn set(&self, done: u64, total: u64) {
        // total first: a reader that sees the new `done` never pairs it with an older, smaller total
        self.total.store(total, std::sync::atomic::Ordering::Relaxed);
        self.done.store(done.min(total), std::sync::atomic::Ordering::Relaxed);
    }

    /// `(done, total)`; `total == 0` means the engine does not count bytes.
    pub fn get(&self) -> (u64, u64) {
        let done = self.done.load(std::sync::atomic::Ordering::Relaxed);
        let total = self.total.load(std::sync::atomic::Ordering::Relaxed);
        (done.min(total), total)
    }
}

/// Progress reporting for one operation. `on_progress(total, done, current_item)`;
/// `total`/`done` are the shell's abstract work units (use done/total as a fraction).
pub struct Tracker {
    /// Bytes, when the engine counts them (see [`ByteProgress`]). Shared so the interface can
    /// keep a handle while the worker owns the tracker.
    pub bytes: Arc<ByteProgress>,
    pub on_progress: Box<dyn Fn(u32, u32, Option<String>) + Send + Sync>,
    pub cancel: Arc<AtomicBool>,
    /// (source, result) for every item the shell finished: the new copy/moved location, or the
    /// item's path inside the Recycle Bin for deletes. Used to build undo records.
    pub results: std::sync::Mutex<Vec<(PathBuf, PathBuf)>>,
    /// The work waits while this is set: our engine in its own loops, the shell's engine in its progress sink (`Sink::check`).
    pub paused: Arc<AtomicBool>,
    /// Copy speed limit in bytes per second; 0 = none (our engine only).
    pub limit: std::sync::atomic::AtomicU64,
    /// Check copies after writing them (our engine only); see [`Tracker::set_verify`].
    pub verify: std::sync::atomic::AtomicU8,
    /// Asked (on the worker thread, blocking) what to do with names that already exist at the
    /// destination; `None` cancels the operation. Without it, both are kept.
    #[allow(clippy::type_complexity)]
    pub ask: Option<Box<dyn Fn(&[crate::fastcopy::Conflict]) -> Option<Vec<crate::fastcopy::Resolve>> + Send + Sync>>,
    /// What the shell's engine said for each item it could not do, and the item (with `FOF_NOERRORUI` it says nothing on the screen).
    pub failures: std::sync::Mutex<Vec<(Failure, Option<PathBuf>)>>,
    /// Asked (on the worker thread, blocking) about items another program holds, which a delete or a move could not do: the app
    /// shows its own "in use" window (it may close the programs) and answers whether to try them again. Without it, the shell's own
    /// "File In Use" window comes up as before.
    pub in_use: Option<Box<dyn Fn(&[PathBuf], Held) -> bool + Send + Sync>>,
    /// Gives the operation's card a new title (from any thread), when the work turns out to be other than it said: a recycle
    /// that Windows does as a permanent delete (issue 1442).
    pub retitle: Option<Box<dyn Fn(String) + Send + Sync>>,
}

/// A delete or a move whose items another program held were skipped in the app's "in use" window: everything else was done.
#[derive(Debug, Clone)]
pub struct HeldSkipped {
    pub held: Held,
    /// The items left where they were.
    pub left: Vec<PathBuf>,
}

impl std::fmt::Display for HeldSkipped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let verb = if self.held == Held::Delete { "deleted" } else { "moved" };
        write!(f, "{} item(s) skipped because another program has them open; the rest was {verb}", self.left.len())
    }
}

impl std::error::Error for HeldSkipped {}

/// What a delete or a move was doing when an item turned out to be held by another program (for the app's "in use" window).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Delete,
    Move,
}

impl Tracker {
    pub fn set_verify(&self, v: crate::fastcopy::Verify) {
        self.verify.store(v as u8, Ordering::Relaxed);
    }

    pub fn verify_mode(&self) -> crate::fastcopy::Verify {
        match self.verify.load(Ordering::Relaxed) {
            1 => crate::fastcopy::Verify::Quick,
            2 => crate::fastcopy::Verify::Full,
            _ => crate::fastcopy::Verify::Off,
        }
    }

    pub fn new(on_progress: Box<dyn Fn(u32, u32, Option<String>) + Send + Sync>, cancel: Arc<AtomicBool>) -> Self {
        Self {
            bytes: Default::default(),
            on_progress,
            cancel,
            results: Default::default(),
            paused: Default::default(),
            limit: Default::default(),
            verify: Default::default(),
            ask: None,
            failures: Default::default(),
            in_use: None,
            retitle: None,
        }
    }
}

pub fn unique_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|i| dir.join(format!("{stem} ({i}){ext}")))
        .find(|p| !p.exists())
        .unwrap()
}
