//! rf-win's `scrollbars`: Windows' "Always show scrollbars" choice. On Linux it is the desktop's (GNOME's `overlay-scrolling` off, "Always
//! Show Scrollbars" in its accessibility settings), told by who follows its settings ([`set_always_shown`]).

use std::sync::atomic::{AtomicBool, Ordering};

static ALWAYS: AtomicBool = AtomicBool::new(false);

pub fn set_always_shown(on: bool) {
    ALWAYS.store(on, Ordering::Relaxed);
}

pub fn always_shown() -> bool {
    ALWAYS.load(Ordering::Relaxed)
}
