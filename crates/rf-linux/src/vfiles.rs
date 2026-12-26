//! Files that exist only in the program that copied them. Windows programs offer such files on the clipboard; on Linux a program
//! writes the file first and copies its address, so there are none, and a paste of them is never asked for.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clash {
    Replace,
    Skip,
    KeepBoth,
}

pub struct Progress<'a> {
    pub bytes: (u64, u64),
    pub files: (usize, usize),
    pub current: Option<&'a str>,
}

#[derive(Default)]
pub struct Pasted {
    pub arrived: Vec<PathBuf>,
    pub failed: usize,
    pub first_error: Option<String>,
    pub cancelled: bool,
}

pub fn clipboard_has() -> bool {
    false
}

pub fn clipboard_clashes(_dest: &Path) -> anyhow::Result<Vec<String>> {
    Ok(Vec::new())
}

pub fn paste_clipboard_with(_dest: &Path, _clash: Clash, _progress: &mut dyn FnMut(Progress), _cancel: &AtomicBool) -> anyhow::Result<Pasted> {
    Ok(Pasted::default())
}
