//! rf-win's registry watch (a change of Windows' accent colour, of a setting). Linux has no registry: nothing is watched, and the
//! watch's owner holds an empty one.

use std::sync::Arc;

/// A watch that never reports.
pub struct RegWatch;

pub fn watch_keys_with(_keys: &[&'static str], _subtree: bool, _on_change: Arc<dyn Fn(&'static str) + Send + Sync>) -> RegWatch {
    RegWatch
}
