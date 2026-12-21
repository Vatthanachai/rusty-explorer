//! rf-win's `ctxmenu`: Windows' own context menu (IContextMenu) of files and folders. Linux has no menu that other programs fill, so
//! the menu as data is empty and rf-app's Fluent menu shows only its own rows; the classic menu and the shell's verbs are refused
//! with an error the caller already logs.

use std::path::{Path, PathBuf};

use crate::sta::HWND;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuOutcome {
    Dismissed,
    /// User chose "Rename": the app should start inline rename.
    Rename,
    /// A shell verb ran.
    Invoked(String),
    /// One of the app's own items (see `ExtraItem`) was chosen.
    Custom(u32),
    /// "Open file location" on a shortcut: the app shows that target in its own window.
    OpenLocation(PathBuf),
}

/// App-provided entries of a menu. `id` is returned in `MenuOutcome::Custom`.
#[derive(Debug, Clone)]
pub struct ExtraItem {
    pub id: u32,
    pub label: String,
    pub enabled: bool,
}

/// What a shell menu is built for.
#[derive(Debug, Clone)]
pub enum ShellTarget {
    /// Items of one folder (the selection).
    Items(Vec<PathBuf>),
    /// A single item through its real parent.
    One(PathBuf),
    /// The empty area of a folder.
    Background(PathBuf),
}

/// A menu bitmap as top-down BGRA rows. Never made here: there are no shell rows to carry one.
#[derive(Debug, Clone)]
pub struct ShellIcon {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub monochrome: bool,
}

#[derive(Debug, Clone)]
pub struct ShellItem {
    pub id: u32,
    pub label: String,
    pub hint: Option<String>,
    pub mnemonic: Option<char>,
    pub verb: String,
    pub icon: Option<ShellIcon>,
    pub enabled: bool,
    pub separator: bool,
    pub children: Vec<ShellItem>,
    pub deferred: Option<u8>,
}

/// At most this many submenus are left for later in one menu (rf-app sizes a table by it).
pub const MAX_DEFERRED: usize = 4;

fn no_menu() -> anyhow::Error {
    anyhow::anyhow!("Linux has no shell context menu")
}

pub fn show_for_items(_owner: HWND, _items: &[PathBuf], _screen: (i32, i32), _extended: bool, _extra: &[ExtraItem]) -> anyhow::Result<MenuOutcome> {
    Err(no_menu())
}

pub fn show_for_one(_owner: HWND, _item: &Path, _screen: (i32, i32), _extended: bool, _extra: &[ExtraItem]) -> anyhow::Result<MenuOutcome> {
    Err(no_menu())
}

pub fn show_for_background(_owner: HWND, _dir: &Path, _screen: (i32, i32), _extended: bool, _extra: &[ExtraItem]) -> anyhow::Result<MenuOutcome> {
    Err(no_menu())
}

/// No shell rows: an empty menu, not an error, so the app's own rows show as they are.
pub fn build(_owner: HWND, _target: &ShellTarget, _extended: bool) -> anyhow::Result<(u64, Vec<ShellItem>)> {
    Ok((0, Vec::new()))
}

pub fn build_deferring(_owner: HWND, _target: &ShellTarget) -> anyhow::Result<(u64, Vec<ShellItem>)> {
    Ok((0, Vec::new()))
}

pub fn fill_deferred(_session: u64) -> anyhow::Result<Vec<(u8, Vec<ShellItem>)>> {
    Ok(Vec::new())
}

pub fn invoke(_owner: HWND, _session: u64, _id: u32, _screen: (i32, i32)) -> anyhow::Result<MenuOutcome> {
    Err(no_menu())
}

pub fn release(_session: u64) {}

pub fn invoke_verb(_owner: HWND, _target: &ShellTarget, verb: &str, _screen: (i32, i32)) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("Linux has no shell verb \"{verb}\""))
}

pub fn invoke_default(_owner: HWND, _target: &ShellTarget) -> anyhow::Result<()> {
    Err(no_menu())
}

/// rf-win's `parse_label`, copied because that file is all Windows calls: `"&Open\tCtrl+O"` → `("Open", Some("Ctrl+O"), Some('o'))`.
/// rf-app reads its own packaged rows' titles with it on every system.
pub fn parse_label(raw: &str) -> (String, Option<String>, Option<char>) {
    let (text, hint) = match raw.split_once('\t') {
        Some((t, h)) => (t, Some(h.trim().to_string()).filter(|h| !h.is_empty())),
        None => (raw, None),
    };
    let mut out = String::with_capacity(text.len());
    let mut mnemonic = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                chars.next();
                out.push('&');
            } else if mnemonic.is_none()
                && let Some(&next) = chars.peek()
                && next.is_alphanumeric()
            {
                mnemonic = next.to_lowercase().next();
            }
            continue;
        }
        out.push(c);
    }
    (out.trim().to_string(), hint, mnemonic)
}

/// No menu to show: nothing is chosen.
pub fn show_simple(_owner: HWND, _screen: (i32, i32), _items: &[ExtraItem]) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_loses_its_marks() {
        assert_eq!(parse_label("&Open\tCtrl+O"), ("Open".to_string(), Some("Ctrl+O".to_string()), Some('o')));
        assert_eq!(parse_label("Save && close"), ("Save & close".to_string(), None, None));
        assert_eq!(parse_label("반디집(&G)"), ("반디집(G)".to_string(), None, Some('g')));
        assert_eq!(parse_label("trailing &"), ("trailing".to_string(), None, None));
    }

    #[test]
    fn the_menu_is_empty_and_verbs_are_refused() {
        let t = ShellTarget::Background(PathBuf::from("/tmp"));
        assert!(build(HWND::default(), &t, false).unwrap().1.is_empty());
        assert!(fill_deferred(0).unwrap().is_empty());
        assert!(invoke_verb(HWND::default(), &t, "paste", (0, 0)).is_err());
        assert_eq!(show_simple(HWND::default(), (0, 0), &[]), None);
    }
}
