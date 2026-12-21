//! rf-win's `app_icon` puts the chosen icon on the app's Start menu and desktop shortcuts. The Linux builds' launcher entry is the
//! desktop file their package installs, which the app does not change: nothing is changed.

/// How many shortcuts were changed: none.
pub fn apply(_wanted: Option<&str>) -> usize {
    0
}
