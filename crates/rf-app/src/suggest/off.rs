//! Quick setup and the tips where there is nothing to suggest yet (Linux: docs/linux-plan.th.md, step 2). What they offer is all
//! Windows': the default file manager in the registry, Explorer's windows, the Dock, HyperGlass, the Open / Save dialogs, the
//! administrator helper. This file takes the place of `suggest.rs`: only what the rest of the app asks of it.

use gpui_kit::{AnyElement, App, IntoElement as _};

use crate::theme::Palette;

/// The tips something on screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tip {
    Archives,
}

pub fn wanted(_t: Tip, _cx: &mut App) {}

pub fn quick_setup_shown(_cx: &App) -> bool {
    false
}

pub fn quick_setup(_p: &Palette, _width: f32, _cx: &App) -> AnyElement {
    gpui_kit::div().into_any_element()
}

pub fn strip(_p: &Palette, _busy: bool, _cx: &mut App) -> Option<AnyElement> {
    None
}
