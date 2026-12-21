//! rf-win's `toast_post`: Windows' notifications with buttons, which Ferry asks with ("accept these files?"). The Linux counterpart is
//! the desktop's notification service (org.freedesktop.Notifications on D-Bus), not used yet: [`show`] says so, and Ferry asks in its
//! own window as it does when a toast cannot be shown.

pub struct Button {
    pub label: String,
    /// What `on_activate` gets when it is pressed.
    pub argument: String,
}

/// What a notification says and offers.
pub struct Toast<'a> {
    pub tag: &'a str,
    pub title: &'a str,
    pub lines: &'a [&'a str],
    pub launch: &'a str,
    pub buttons: &'a [Button],
    pub stays: bool,
}

/// An error: nothing is shown.
pub fn show(_app_id: &str, _toast: &Toast, _on_activate: impl Fn(String) + Send + Sync + 'static) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "notifications are not shown on Linux yet"))
}

pub fn remove(_app_id: &str, _tag: &str) {}
