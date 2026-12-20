//! The notification area icon where rf-win's (`Shell_NotifyIconW`) does not exist. GNOME has no such area of its own, so there is no
//! icon yet, and rf-app does not stay behind without a window there (`background::stays`). Only the names rf-app asks for are here,
//! as in rf-win's `tray`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Open,
    NewWindow,
    Settings,
    Quit,
}

#[derive(Clone)]
pub struct Labels {
    pub tooltip: String,
    pub open: String,
    pub new_window: String,
    pub settings: String,
    pub quit: String,
}

pub fn set_handler(_f: impl Fn(TrayEvent) + Send + 'static) {}

pub fn show(_labels: Labels) {}

pub fn hide() {}

/// (rf-app does not call it here: without an icon there is no balloon. Desktop notifications are a later step.)
pub fn notify(_title: &str, _body: &str) {}
