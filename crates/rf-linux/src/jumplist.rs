//! rf-win's `jumplist`: "New window" and the pinned folders on the taskbar button. A Linux launcher's menu comes from the desktop file
//! (`Actions=`), which the package writes; the app has nothing to write.

use std::path::{Path, PathBuf};

/// The argument that opens a new window, as on Windows (the desktop file's "New window" action can give it too).
pub const NEW_WINDOW_ARG: &str = "--new-window";

/// A group of folders: its title and the folders.
pub type Category = (String, Vec<(String, PathBuf)>);

/// Nothing to write.
pub fn set(_exe: &Path, _tasks: &[(&str, &str)], _categories: &[Category]) -> anyhow::Result<()> {
    Ok(())
}
