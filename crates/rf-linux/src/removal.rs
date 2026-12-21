//! rf-win's `removal`: Windows asking before a drive (by its letter) is removed, so the app can let go of it. Linux drives have no
//! letters and their removal is the desktop's: nothing is watched.

use std::sync::mpsc::Sender;

pub fn start(_on_query_remove: impl Fn(char, Sender<()>) + Send + 'static) {}

pub fn registered() -> Vec<char> {
    Vec::new()
}
