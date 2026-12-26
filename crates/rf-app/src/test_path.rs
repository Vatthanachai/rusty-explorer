//! The paths of the tests' examples.

use std::path::PathBuf;

/// `path` of an example, written as Windows writes it, as this system has it: `C:\a\b.txt` is `/C/a/b.txt` where there are no drives
/// and "\" is a letter like any other. For tests of code that is the same on both systems.
pub fn here(path: &str) -> PathBuf {
    if cfg!(windows) {
        return path.into();
    }
    match path.split_once(':') {
        Some((drive, rest)) if drive.len() == 1 => format!("/{drive}{}", rest.replace('\\', "/")).into(),
        _ => path.replace('\\', "/").into(),
    }
}
