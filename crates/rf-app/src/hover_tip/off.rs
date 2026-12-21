//! The file list's hover card where there is none (Linux: docs/linux-plan.th.md). The card is a never-activated, click-through window
//! of its own placed at the pointer, and under Wayland a program neither places a window nor knows where the pointer is outside its
//! own windows' events, so no card opens. What the list hands over is the same.

use std::path::PathBuf;

use gpui_kit::*;
use rf_core::Entry;
use rf_win::dock::layout::Rect;
use rf_win::git::FileState;

/// The window (its handle, 0 on Linux) and the name of an item.
pub type ItemTipKey = (isize, String);

/// What the card would show.
#[allow(dead_code)]
pub struct ItemTipData {
    pub entry: Entry,
    pub path: Option<PathBuf>,
    pub folder_size: Option<String>,
    pub media: Vec<(&'static str, String)>,
    pub git: Option<FileState>,
    pub dark: bool,
    pub owner_hwnd: isize,
    pub scale: f32,
    pub work: Rect,
    pub display: Option<DisplayId>,
}

pub fn hover(_anchor: Option<(ItemTipKey, ItemTipData)>, _cx: &mut App) {}

pub fn hover_leave(_key: ItemTipKey, _cx: &mut App) {}

pub fn update_media(_path: &PathBuf, _media: Vec<(&'static str, String)>, _cx: &mut App) {}

pub fn press(_cx: &mut App) {}

pub fn dismiss(_cx: &mut App) {}

pub fn shutdown(_cx: &mut App) {}
