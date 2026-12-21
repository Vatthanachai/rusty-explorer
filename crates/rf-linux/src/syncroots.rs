//! rf-win's `syncroots`: the folders Windows' cloud sync providers (OneDrive, Proton Drive, …) register with the system. Linux has
//! no such register (each client keeps its folder its own way): none are listed.

use std::path::PathBuf;

/// One registered sync root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncRoot {
    pub name: String,
    pub path: PathBuf,
    pub provider: String,
}

pub fn list() -> Vec<SyncRoot> {
    Vec::new()
}

pub fn pinned_folders() -> Vec<SyncRoot> {
    Vec::new()
}
