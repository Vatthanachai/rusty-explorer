//! rf-win's `look::target`: which program's window is in front and what is selected in it. Wayland shows a program neither, so there
//! is never a target and never a selected file.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind { Explorer, Desktop, Dialog, Everything, DirectoryOpus, None }

pub fn selected_path(_kind: TargetKind, _hwnd: isize) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_is_selected_elsewhere() {
        assert_eq!(super::selected_path(super::TargetKind::Explorer, 0), None);
    }
}
