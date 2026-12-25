//! rf-win's names for folders whose `desktop.ini` gives them another one. Linux has none: the user's folders (Downloads, Pictures)
//! are on the disk under the name of the user's language already. Only the names rf-app asks for are here.

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn folder_label(_dir: &Path, _attrs: Option<u32>) -> Option<Arc<str>> {
    None
}

/// The share or the server a folder of gvfs shows, whose own name is `smb-share:server=nas,share=media`, and `nas` for `\\nas`.
#[cfg(target_os = "linux")]
pub fn label_if_known(dir: &Path) -> Option<Arc<str>> {
    crate::network::opened(dir).filter(|o| o.root == dir).map(|o| o.name).or_else(|| crate::network::server_root(dir)).map(Into::into)
}

/// Whether [`folder_label`] has already answered: it always has.
pub fn is_known(_dir: &Path) -> bool {
    true
}

pub fn warm<I: IntoIterator<Item = PathBuf>>(_dirs: I) -> usize {
    0
}

/// Whether `p` is on another computer, by the mount that holds it. Nothing is asked of the server.
pub fn is_network(p: &Path) -> bool {
    crate::mounts::holding(&crate::mounts::mounts(), p).is_some_and(|m| crate::mounts::is_network_fs(&m.fs))
}

/// `%Name%` is Windows' way to write a variable; here it is part of a file's name.
pub fn expand_env(s: &str) -> String {
    s.to_string()
}
