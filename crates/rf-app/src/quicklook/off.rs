//! QuickLook where there is none (Linux: docs/linux-plan.th.md, step 2). QuickLook (QL-Win) is a Windows program, reached through a
//! named pipe of Windows; this file takes the place of `quicklook.rs`, and Space opens DirectLook as it does with the setting off.

use std::path::{Path, PathBuf};

/// Never reached: Space with the setting on says so in the log.
pub fn space(path: PathBuf) {
    log::info!("quicklook: Space on {}, but QuickLook is a Windows program", path.display());
}

pub fn selection_is(_path: &Path) {}

/// Not here (the setting's description says it is not installed).
pub fn installed() -> bool {
    false
}
