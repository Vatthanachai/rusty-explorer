//! Rusty Explorer's addition (see VENDORED.md): a drag of files begun by the application at any moment of a press, not only when the
//! pointer leaves the window, with the effects it allows and its end told. Works on Wayland and on X11.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

/// How a drag ended: the effect of the drop (`dnd_hint`'s numbers), 0 when nothing was dropped.
pub type End = anyhow::Result<u32>;

/// A drag to begin, carried out on the interface thread.
pub(crate) struct Request {
    pub uri_list: Vec<u8>,
    pub allowed: u32,
    pub done: Done,
}

/// Tells how the drag ended, once. Dropped without a word it says "nothing was dropped" (the receiver finds the channel closed).
pub(crate) struct Done(SyncSender<End>);

impl Done {
    pub fn tell(self, end: End) {
        let _ = self.0.try_send(end);
    }
}

static STARTER: Mutex<Option<calloop::channel::Sender<Request>>> = Mutex::new(None);

/// The requests of [`start`], for the display connection that now carries them out.
pub(crate) fn connect() -> calloop::channel::Channel<Request> {
    let (tx, rx) = calloop::channel::channel();
    *STARTER.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    rx
}

/// Drags the files of `uri_list` (`text/uri-list`) from the window the mouse button is held in. Answers at once; how the drag ended
/// comes through the receiver. A button that is up again by then begins no drag.
pub fn start(uri_list: Vec<u8>, allowed: u32) -> anyhow::Result<Receiver<End>> {
    let (tx, rx) = sync_channel(1);
    let sender = STARTER.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(sender) = sender else { anyhow::bail!("no display to drag on") };
    sender
        .send(Request { uri_list, allowed, done: Done(tx) })
        .map_err(|_| anyhow::anyhow!("the display is gone"))?;
    Ok(rx)
}
