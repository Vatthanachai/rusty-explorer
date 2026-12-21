//! rf-win's `sendto`: the "Send to" folder of Windows, whose entries are shortcuts and drop targets. Linux desktops have no such
//! folder, so the list is empty and the menu leaves "Send to" out; sending is refused with an error the caller logs.

use std::path::{Path, PathBuf};

use crate::sta::HWND;

/// One entry of the SendTo folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub name: String,
}

/// No SendTo folder.
pub fn folder() -> Option<PathBuf> {
    None
}

pub fn targets() -> Vec<Target> {
    Vec::new()
}

pub fn send(_owner: HWND, _target: &Path, _items: &[PathBuf]) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("Linux has no Send to"))
}

pub fn drop_on(_owner: HWND, _target: &Path, _items: &[PathBuf]) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("Linux has no Send to"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn there_is_nothing_to_send_to() {
        assert_eq!(super::folder(), None);
        assert!(super::targets().is_empty());
        assert!(super::send(Default::default(), std::path::Path::new("/tmp"), &[]).is_err());
    }
}
