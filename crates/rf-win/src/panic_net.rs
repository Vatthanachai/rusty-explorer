//! Panics that the code around them catches and gets over, told apart from the ones that end the process.
//!
//! The release build unwinds (`panic = "unwind"` in the workspace's Cargo.toml), so `catch_unwind` holds a panic: a damaged entry
//! in the thumbnail cache or an icon's SVG costs one picture, not the process. The panic hooks still run for every panic, caught or
//! not, and two of them clean up for a process that is ending: the dock gives its band back to Explorer (`dock::system`) and the
//! hidden taskbar is shown again (`taskbar_hide`). For a caught panic that took the band from a dock that went on running, and
//! Explorer moved the windows over it (item 14 of the hardening plan). [`catch_unwind`] marks its thread while it runs, and those
//! hooks leave things alone while [`held`] says so.

use std::cell::Cell;
use std::panic::UnwindSafe;

thread_local! {
    /// How many [`catch_unwind`] calls this thread is inside.
    static HELD: Cell<u32> = const { Cell::new(0) };
}

/// `std::panic::catch_unwind`, telling the panic hooks that a panic in `f` is caught and the process goes on.
pub fn catch_unwind<F: FnOnce() -> R + UnwindSafe, R>(f: F) -> std::thread::Result<R> {
    let _ = HELD.try_with(|h| h.set(h.get() + 1));
    let r = std::panic::catch_unwind(f);
    let _ = HELD.try_with(|h| h.set(h.get().saturating_sub(1)));
    r
}

/// For a panic hook: the panic being handled happened inside [`catch_unwind`] on this thread, so the process goes on.
pub fn held() -> bool {
    HELD.try_with(|h| h.get() > 0).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_inside_of_catch_unwind_is_held() {
        assert!(!held());
        assert_eq!(catch_unwind(held).ok(), Some(true));
        // nested, and after a panic was caught inside
        let inner = catch_unwind(|| {
            let _ = catch_unwind(|| panic!("caught"));
            held()
        });
        assert_eq!(inner.ok(), Some(true));
        assert!(!held());
    }
}
