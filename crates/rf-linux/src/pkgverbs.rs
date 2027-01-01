//! rf-win's `pkgverbs`: the menu commands Windows' packaged (MSIX) apps declare. Linux has no packaged apps that add to a file
//! manager's menu this way, so there are none to show and none to run.

use std::path::PathBuf;

use crate::sta::HWND;

/// Where a command's icon lives. Never made here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconSpec {
    pub path: PathBuf,
    pub index: Option<i32>,
}

/// One command as the menu shows it.
#[derive(Clone, Debug)]
pub struct Shown {
    pub id: usize,
    pub title: String,
    pub icon: Option<IconSpec>,
    pub enabled: bool,
    pub sub: Vec<Shown>,
}

pub fn load_icon(_spec: &IconSpec, _size: u32) -> Option<crate::thumbs::Bgra> {
    None
}

pub fn for_items(_owner: HWND, _items: &[PathBuf], _background: bool) -> Vec<Shown> {
    Vec::new()
}

pub fn invoke(_id: usize) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("Linux has no packaged app commands"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn there_are_no_commands() {
        assert!(super::for_items(super::HWND::default(), &[], true).is_empty());
        assert!(super::invoke(0).is_err());
    }
}
