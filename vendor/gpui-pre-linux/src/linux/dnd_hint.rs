//! Rusty Explorer's addition (see VENDORED.md): what a drop on one of our windows will do, as the Windows fork's `dnd_hint` has it.
//! While files are dragged over a window the application says here whether it would copy, move or refuse them, and the display server
//! or the program they come from shows that. At the drop it reads here what the source allows and which keys decided.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use gpui::{Modifiers, MouseButton, MouseMoveEvent, Pixels, PlatformInput, Point};

pub const NONE: u32 = 0;
pub const COPY: u32 = 1;
pub const MOVE: u32 = 2;
pub const LINK: u32 = 4;

const ALL: u32 = COPY | MOVE | LINK;
pub(crate) const CTRL: u32 = 1;
pub(crate) const SHIFT: u32 = 2;
pub(crate) const ALT: u32 = 4;

static HINT: AtomicU32 = AtomicU32::new(COPY);
static ALLOWED: AtomicU32 = AtomicU32::new(ALL);
static KEYS: AtomicU32 = AtomicU32::new(0);

/// What a Wayland compositor was asked for (and when), and what it chose.
static ASKED: Mutex<Option<(u32, Instant)>> = Mutex::new(None);
static CHOSEN: AtomicU32 = AtomicU32::new(NONE);
/// A compositor's answer to a request is on its way for this long: until then its choice is not taken for the user's.
const ANSWER: Duration = Duration::from_millis(100);

/// The effect of a drop where the pointer is, when no key is held.
pub fn set(effect: u32) {
    HINT.store(effect, Relaxed);
}

/// The effects the source of the drag allows. Every effect when no drag is over a window. Neither protocol's sources say much about
/// links: whoever lets the files be moved has them in a place that lasts, so links to them are allowed too.
pub fn allowed() -> u32 {
    let ok = ALLOWED.load(Relaxed);
    if ok & MOVE != 0 { ok | LINK } else { ok }
}

/// Ctrl, Shift and Alt as they decide the drop. X11 tells them. A Wayland window is not told of keys during a drag: the compositor
/// turns them into a choice of its own between copying and moving, and that is given as the key that asks for it.
pub fn keys() -> (bool, bool, bool) {
    let asked = *ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let keys = match asked {
        Some((want, at)) => by_choice(want, CHOSEN.load(Relaxed), at.elapsed()),
        None => KEYS.load(Relaxed),
    };
    (keys & CTRL != 0, keys & SHIFT != 0, keys & ALT != 0)
}

fn by_choice(want: u32, chosen: u32, since: Duration) -> u32 {
    match chosen {
        _ if since < ANSWER || chosen == want => 0,
        COPY => CTRL,
        MOVE => SHIFT,
        _ => 0,
    }
}

/// Whether the drag is made with the right button. Neither protocol says so.
pub fn right_button() -> bool {
    false
}

/// A drag has come over a window.
pub(crate) fn begin() {
    HINT.store(COPY, Relaxed);
    KEYS.store(0, Relaxed);
    CHOSEN.store(NONE, Relaxed);
}

/// Given to a window before the files that come over it. WHY: after a key press GPUI counts nothing as under the pointer until the
/// pointer moves, and files dragged in are no such move to it. Dropped on a window last used with the keyboard, they went nowhere.
#[cfg_attr(not(any(feature = "wayland", feature = "x11")), allow(dead_code))]
pub(crate) fn pointer_at(position: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent {
        position,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::default(),
    })
}

/// The drag has left, or its drop has been handled.
pub(crate) fn end() {
    begin();
    ALLOWED.store(ALL, Relaxed);
    *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(crate) fn hint() -> u32 {
    HINT.load(Relaxed)
}

pub(crate) fn set_allowed(effects: u32) {
    ALLOWED.store(effects, Relaxed);
}

#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub(crate) fn set_asked(effect: u32) {
    *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some((effect, Instant::now()));
}

#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub(crate) fn set_chosen(effect: u32) {
    CHOSEN.store(effect, Relaxed);
}

#[cfg_attr(not(feature = "x11"), allow(dead_code))]
pub(crate) fn set_keys(keys: u32) {
    KEYS.store(keys, Relaxed);
}

/// What the source is told at the end of a drop that did `effect`: a copy wherever it allows one. We move the files ourselves, after the
/// drop; a source told "moved" may take its own away first (as the Windows fork does it, for the same reason).
pub(crate) fn at_end(effect: u32) -> u32 {
    if effect != NONE && ALLOWED.load(Relaxed) & COPY != 0 { COPY } else { effect }
}

/// The keys last given to [`set_keys`].
#[cfg_attr(not(feature = "x11"), allow(dead_code))]
pub(crate) fn held() -> u32 {
    KEYS.load(Relaxed)
}

/// The effect for `keys`, `plain` without any, and one that `ok` has: else the first it does have.
#[cfg_attr(not(feature = "x11"), allow(dead_code))]
pub(crate) fn effect(keys: u32, plain: u32, ok: u32) -> u32 {
    let want = if keys & ALT != 0 || keys & (CTRL | SHIFT) == CTRL | SHIFT {
        LINK
    } else if keys & CTRL != 0 {
        COPY
    } else if keys & SHIFT != 0 {
        MOVE
    } else {
        plain
    };
    if want == NONE || want & ok != 0 {
        return want;
    }
    [COPY, MOVE, LINK].into_iter().find(|e| e & ok != 0).unwrap_or(NONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_choose_and_the_source_limits() {
        assert_eq!(effect(0, MOVE, COPY | MOVE), MOVE);
        assert_eq!(effect(CTRL, MOVE, COPY | MOVE), COPY);
        assert_eq!(effect(SHIFT, COPY, COPY | MOVE), MOVE);
        assert_eq!(effect(SHIFT, COPY, COPY), COPY, "a copy-only source is copied");
        assert_eq!(effect(0, COPY, MOVE), MOVE, "the trash only moves");
        assert_eq!(effect(ALT, COPY, COPY | MOVE), COPY);
        assert_eq!(effect(CTRL | SHIFT, COPY, ALL), LINK);
        assert_eq!(effect(0, NONE, ALL), NONE, "refused");
    }

    #[test]
    fn a_compositors_own_choice_stands_for_the_key() {
        let late = Duration::from_secs(1);
        assert_eq!(by_choice(MOVE, MOVE, late), 0);
        assert_eq!(by_choice(MOVE, COPY, late), CTRL);
        assert_eq!(by_choice(COPY, MOVE, late), SHIFT);
        assert_eq!(by_choice(COPY, MOVE, Duration::ZERO), 0, "its answer may still be on the way");
    }
}
