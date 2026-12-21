//! rf-win's `shellfolder`: places in Windows' shell namespace that have no file-system path (a phone over MTP, Network, a library).
//! On Linux the desktop mounts a phone or a share as a folder (gvfs, under `/run/user/<uid>/gvfs`), which the app lists like any
//! other: there is no namespace to ask, no such place resolves, and nothing is listed from one.

use std::path::{Path, PathBuf};

/// Windows' "This PC" and Network; no Linux place has these names.
pub const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub const NETWORK: &str = "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";

/// One child of a shell folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellChild {
    pub name: String,
    pub parsing: String,
    pub is_folder: bool,
    pub fs_path: Option<PathBuf>,
    pub size: Option<u64>,
    pub modified_ms: Option<i64>,
    pub created_ms: Option<i64>,
}

/// A resolved shell folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub parsing: String,
    pub name: String,
    pub fs_path: Option<PathBuf>,
}

/// The kept list of a slow shell folder (Windows' Network, issue 468): nothing is listed on Linux, so nothing is kept or read back.
pub fn to_lines(_children: &[ShellChild]) -> String {
    String::new()
}

pub fn from_lines(_text: &str) -> Vec<ShellChild> {
    Vec::new()
}

pub fn list(_parsing: &str, _cancel: &dyn Fn() -> bool, _on_batch: &mut dyn FnMut(Vec<ShellChild>)) -> anyhow::Result<usize> {
    anyhow::bail!("no shell folders on Linux")
}

pub fn display_name(_parsing: &str) -> Option<String> {
    None
}

pub fn parent(_parsing: &str) -> Option<Place> {
    None
}

pub fn browsable(_s: &str) -> Option<Place> {
    None
}

pub fn devices() -> Vec<ShellChild> {
    Vec::new()
}

pub fn copy_out(_sources: &[String], _dest: &Path) -> anyhow::Result<bool> {
    anyhow::bail!("no shell folders on Linux")
}

pub fn open(_parsing: &str) -> anyhow::Result<()> {
    anyhow::bail!("no shell folders on Linux")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_resolves_and_nothing_is_listed() {
        assert!(browsable(NETWORK).is_none() && browsable(THIS_PC).is_none() && display_name(THIS_PC).is_none() && parent(NETWORK).is_none());
        assert!(devices().is_empty());
        assert!(list(NETWORK, &|| false, &mut |_| {}).is_err());
        assert!(copy_out(&[THIS_PC.into()], Path::new("/tmp")).is_err() && open(THIS_PC).is_err());
    }
}
