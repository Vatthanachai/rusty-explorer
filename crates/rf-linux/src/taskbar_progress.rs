//! rf-win's `taskbar_progress`: the progress on a window's taskbar button. A Linux dock has no standard way to be told (GNOME has
//! none, KDE reads Unity's D-Bus one); the progress stays in the app's own status centre.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    /// No bar.
    None,
    /// Working, how far not known yet.
    Busy,
    /// A bar at `0.0..=1.0`.
    Normal(f32),
    /// Paused.
    Paused(f32),
    /// An operation failed.
    Error(f32),
}

pub fn set(_hwnd: isize, _state: State) {}
