//! rf-win's `look::hook`: Space and the arrows pressed in another program, seen through a hook on the whole desktop. Wayland gives a
//! program only its own keys, so the hook never fires; the preview's own keys still work, through its window.

use super::keys::LookAction;
use super::target::TargetKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LookEvent {
    pub action: LookAction,
    pub target: TargetKind,
    pub hwnd: isize,
}

/// There is no hook to tell which windows are ours.
pub fn set_own_windows(_hwnds: Vec<isize>) {}

/// There is no held Space of another program to forget.
pub fn pointer_in_preview() {}

/// A hook that never fires.
pub struct HookHandle;

impl HookHandle {
    pub fn stop(self) {}
}

/// `on_event` is never called: see the top of this file.
pub fn start(_on_event: impl Fn(LookEvent) + Send + 'static) -> HookHandle {
    HookHandle
}
