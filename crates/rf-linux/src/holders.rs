//! rf-win's `holders`: for the log, what the app's processes hold open on a drive given by its letter. Linux drives have no letters:
//! nothing.

pub fn own_handles_on(_letter: char) -> Vec<String> {
    Vec::new()
}
