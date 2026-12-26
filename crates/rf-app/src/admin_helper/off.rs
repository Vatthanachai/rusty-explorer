//! The switch for the jobs that need administrator rights, where there is none (Linux: docs/linux-plan.th.md, step 2). The helper
//! (`rf_elevate`) is a Windows program started through Windows' task service, and the one job it does, reading an NTFS file table,
//! is Windows' own; this file takes the place of `admin_helper.rs`, and Settings does not show the switch.

use std::sync::atomic::AtomicBool;

use gpui_kit::{App, SharedString};

pub const OFFERED: bool = false;

/// Never on.
pub static ON: AtomicBool = AtomicBool::new(false);

/// Never set: no job would have used the helper.
pub static WOULD_HELP: AtomicBool = AtomicBool::new(false);

pub fn refresh_state() {}

pub fn note() -> Option<SharedString> {
    None
}

pub fn busy() -> bool {
    false
}

/// None: Disk usage walks the folders, as it does on Windows with the switch off.
pub fn fast_tree(_root: &std::path::Path, _cancel: &AtomicBool, _progress: &rf_win::diskusage::Progress) -> Option<rf_win::diskusage::DiskTree> {
    None
}

pub fn toggle(_on: bool, _cx: &mut App) {}
