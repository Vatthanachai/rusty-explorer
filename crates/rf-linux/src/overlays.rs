//! rf-win's `overlays`: the small pictures Windows' shell extensions put on an icon (a sync state, TortoiseGit's). Linux file
//! managers have no such extensions in common: no overlay.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::thumbs::Bgra;

/// The overlay of each name: none.
pub fn indexes(_dir: &Path, _names: Vec<String>, _cancel: Arc<AtomicBool>) -> Vec<(String, i32)> {
    Vec::new()
}

pub fn picture(_index: i32, _px: u32) -> Option<Bgra> {
    None
}
