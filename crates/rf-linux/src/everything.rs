//! rf-win's `everything` asks voidtools' Everything, a Windows program, for folder sizes it already knows. It is not on Linux: no
//! size is known, and rf-app counts the folders itself.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn forget(_parent: &Path) {}

pub fn available() -> bool {
    false
}

pub fn folder_sizes(_dirs: &[PathBuf]) -> HashMap<PathBuf, u64> {
    HashMap::new()
}
