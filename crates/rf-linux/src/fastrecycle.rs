//! Deleting to the trash "the fast way", which on Windows goes round the shell's engine. Here there is one way ([`crate::recycle`]),
//! and it is one rename for an item of any size.

use std::path::PathBuf;
use std::sync::Arc;

use crate::fileops::Tracker;

/// Puts what it can of `paths` in the trash and returns the rest.
pub fn recycle(paths: &[PathBuf], tracker: &Arc<Tracker>) -> Vec<PathBuf> {
    crate::recycle::put(paths, tracker)
}

/// Whether the trash will not take at least one of `paths`: its drive has no trash and none can be made there.
pub fn bin_refuses_any(paths: &[PathBuf]) -> bool {
    paths.iter().any(|p| crate::recycle::refuses(p))
}
