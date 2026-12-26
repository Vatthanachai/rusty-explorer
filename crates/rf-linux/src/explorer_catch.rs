//! rf-win's `explorer_catch` takes over the Explorer windows other programs open (issue 37). There is no Explorer on Linux: nothing
//! is caught.

use std::path::PathBuf;

pub struct Caught {
    pub folder: PathBuf,
    pub selected: Option<PathBuf>,
}

/// `found` is never called.
pub fn set(_on: bool, _found: impl Fn(Caught) + Send + 'static) {}

/// The command line that shows a caught place, as on Windows.
pub fn args_for(c: &Caught) -> Vec<std::ffi::OsString> {
    match &c.selected {
        Some(item) if item.parent() == Some(c.folder.as_path()) => {
            let mut a = std::ffi::OsString::from("/select,");
            a.push(item.as_os_str());
            vec![a]
        }
        _ => vec![c.folder.clone().into_os_string()],
    }
}
