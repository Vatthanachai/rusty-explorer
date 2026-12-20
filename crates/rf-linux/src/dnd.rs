//! Dragging files out of the app, with rf-win's names. The drag itself belongs to the display's connection, which is GPUI's: the app
//! hands the call in ([`set_backend`], at its start), as for the clipboard.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

pub use crate::drop_rules::*;
use crate::sta::HWND;

const COPY: u32 = 1;
pub(crate) const MOVE: u32 = 2;
const LINK: u32 = 4;

/// What the drop did, in the numbers of Windows' `DROPEFFECT`: 0 nothing, 1 a copy, 2 a move, 4 a link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DropEffect(pub u32);

/// Begins a drag of a `text/uri-list` with the effects allowed; the end comes through the receiver (`gpui_linux::raw_drag::start`).
pub type Start = fn(Vec<u8>, u32) -> anyhow::Result<Receiver<anyhow::Result<u32>>>;

static BACKEND: OnceLock<Start> = OnceLock::new();

/// Hands in the display's drag (once; a second call is ignored).
pub fn set_backend(start: Start) {
    let _ = BACKEND.set(start);
}

static DRAGGING: AtomicBool = AtomicBool::new(false);
/// The drags asked for so far.
static ASKED: AtomicU32 = AtomicU32::new(0);

/// rf-win's takes the mouse from the window here. The display server does that by itself.
pub fn hand_over_mouse() -> u32 {
    0
}

/// Called on the window's thread when a press has become a drag.
pub fn drag_asked() {
    ASKED.fetch_add(1, Ordering::SeqCst);
}

/// Whether a drag of ours is running now (a drop on our own window then comes from us).
pub fn our_drag_running() -> bool {
    DRAGGING.load(Ordering::SeqCst)
}

/// The picture under the pointer is the display server's: none is ever left behind.
pub fn sweep_drag_images() {}

/// Drags `items` and waits for the end of the drag. Call on the drag thread (`sta::run_drag`).
pub fn drag_out(_owner: HWND, _ui_thread: u32, items: &[PathBuf]) -> anyhow::Result<DropEffect> {
    drag(items, COPY | MOVE | LINK)
}

/// [`drag_out`] for files that must not be moved by the target.
pub fn drag_out_copy_only(_owner: HWND, _ui_thread: u32, items: &[PathBuf]) -> anyhow::Result<DropEffect> {
    copy_only_during(items, || drag(items, COPY))
}

pub(crate) fn drag(items: &[PathBuf], allowed: u32) -> anyhow::Result<DropEffect> {
    let list = crate::clipboard::files_as_list(items)?;
    let start = BACKEND.get().ok_or_else(|| anyhow::anyhow!("no display to drag on"))?;
    let asked = ASKED.load(Ordering::SeqCst);
    let end = start(list, allowed)?;
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            DRAGGING.store(false, Ordering::SeqCst);
        }
    }
    DRAGGING.store(true, Ordering::SeqCst);
    let _running = Running;
    wait(&end, &|| ASKED.load(Ordering::SeqCst) != asked)
}

/// The end of a drag. A display server that never tells it must not keep the next drag waiting: `newer` ends the wait as well.
fn wait(end: &Receiver<anyhow::Result<u32>>, newer: &dyn Fn() -> bool) -> anyhow::Result<DropEffect> {
    loop {
        match end.recv_timeout(Duration::from_millis(200)) {
            Ok(effect) => return Ok(DropEffect(effect?)),
            Err(RecvTimeoutError::Timeout) if !newer() => {}
            Err(_) => return Ok(DropEffect(0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;

    #[test]
    fn a_drag_ends_with_its_effect_or_with_nothing() {
        let (tx, rx) = sync_channel(1);
        tx.send(Ok(MOVE)).unwrap();
        assert_eq!(wait(&rx, &|| false).unwrap(), DropEffect(MOVE));
        // nobody tells, and another drag has begun
        assert_eq!(wait(&rx, &|| true).unwrap(), DropEffect(0));
        // the display is gone
        drop(tx);
        assert_eq!(wait(&rx, &|| false).unwrap(), DropEffect(0));
        assert!(drag(&["relative".into()], COPY).is_err());
    }
}
