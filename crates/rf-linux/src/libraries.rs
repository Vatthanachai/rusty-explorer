//! rf-win's `libraries`: Windows' libraries (`.library-ms`, several folders shown as one). Linux has none: no list, and a file of
//! one (copied from Windows) does not load.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    /// The `.library-ms` file.
    pub file: PathBuf,
    pub name: String,
    pub folders: Vec<PathBuf>,
    pub default_save: Option<PathBuf>,
}

pub fn load(_file: &std::path::Path) -> Option<Library> {
    None
}

pub fn list() -> Vec<Library> {
    Vec::new()
}
