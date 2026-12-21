//! rf-win's `scrollbars`: Windows' "Always show scrollbars" choice. Linux desktops keep theirs in their own settings (GNOME's
//! `overlay-scrolling`), which are not read yet: no, the bars come and go as the app draws them by default.

pub fn always_shown() -> bool {
    false
}
