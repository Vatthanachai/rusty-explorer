//! Bringing a window forward by its handle. Every handle rf-app has on Linux is 0 (see `window`), so there is no window by it:
//! [`activate`] says [`Outcome::Gone`], and rf-app asks GPUI to raise the window instead, as it does on Windows for a window it has
//! no handle of.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The window is in front.
    Done,
    /// No window by that handle.
    Gone,
    /// The window would not come forward.
    Flashed,
}

/// Named as on Windows, where it makes the real calls.
pub struct Win32Ops;

pub fn activate(_ops: &mut Win32Ops, _hwnd: isize) -> Outcome {
    Outcome::Gone
}
