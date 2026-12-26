//! rf-win's `statepipe`: the read-only answer to "what is rustyfiles showing?" for the user's scripts (issue 690), a named pipe that
//! only the user can open. Its Linux counterpart would be a socket in `$XDG_RUNTIME_DIR`, not made yet: the setting does nothing.

use std::time::Duration;

/// False: nothing serves.
pub fn serve(_answer: impl Fn() -> String + Send + 'static) -> bool {
    false
}

/// None: nothing to ask.
pub fn ask(_wait: Duration) -> Option<String> {
    None
}
