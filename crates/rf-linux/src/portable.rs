//! rf-win's `portable` on Linux: there is no portable copy here. On Windows it is Velopack's portable zip (`current\` beside a
//! `.portable` file), which keeps its settings in its own folder; the Linux builds (AppImage, `.tar.gz`) keep theirs in the user's
//! configuration folder, like any program there (docs/linux-plan.th.md), and `RUSTY_EXPLORER_CONFIG_DIR` still moves them.

use std::path::PathBuf;

/// None: the settings live in the user's configuration folder.
pub fn data_dir() -> Option<PathBuf> {
    None
}

/// None, as there is no portable copy to have a launcher.
pub fn launcher() -> Option<PathBuf> {
    None
}

/// Nothing to do: on Windows this keeps a taskbar pin of the portable copy across updates.
pub fn mark_window(_hwnd: isize, _app_id: &str) {}

#[cfg(test)]
mod tests {
    #[test]
    fn there_is_no_portable_copy() {
        assert_eq!(super::data_dir(), None);
        assert_eq!(super::launcher(), None);
    }
}
