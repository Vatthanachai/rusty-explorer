//! DirectLook's rustdecoder route on Linux: there is none. rustdecoder plays through D3D11, WASAPI and a Win32 popup, which only
//! Windows has, so the route is never on and videos take the other routes of `video.rs`. The types are those the viewer keeps.

use std::path::Path;

/// Never on: see the top of this file.
pub fn enabled() -> bool {
    false
}

/// What the container says about a file rustdecoder might play.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    pub width: u32,
    pub height: u32,
    pub codec: &'static str,
}

/// Not read: only the rustdecoder route and Media Foundation's sizes use it.
pub fn probe(_path: &Path) -> Option<Probe> {
    None
}

pub struct Settings {
    pub volume: f32,
    pub muted: bool,
    pub looping: bool,
}

/// What the video's window reports (rustdecoder's `window::WindowState`, as the viewer reads it).
#[derive(Debug, Clone, Default)]
pub struct State {
    pub playing: bool,
    pub ended: bool,
    pub position: f64,
    pub duration: f64,
    pub video_size: (u32, u32),
}

/// What the video's window saw (rustdecoder's `window::WindowEvent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowEvent {
    Click,
    DoubleClick,
    Wheel(i32),
    MouseMove,
    Leave,
    Closed,
}

/// A playing video. None is ever made here, so the methods are never reached.
pub struct RdVideo {
    never: std::convert::Infallible,
}

impl RdVideo {
    pub fn open(_path: &Path, _owner: isize, _rect: [i32; 4], _s: &Settings) -> Result<RdVideo, String> {
        Err("rustdecoder plays only on Windows".into())
    }

    pub fn state(&self) -> State {
        match self.never {}
    }

    pub fn toggle(&self) {
        match self.never {}
    }

    pub fn seek_fraction(&self, _f: f64) {
        match self.never {}
    }

    pub fn set_volume(&self, _v: f32) {
        match self.never {}
    }

    pub fn set_muted(&self, _m: bool) {
        match self.never {}
    }

    pub fn set_looping(&self, _l: bool) {
        match self.never {}
    }

    pub fn reposition(&self, _rect: [i32; 4]) {
        match self.never {}
    }

    pub fn take_events(&self) -> Vec<WindowEvent> {
        match self.never {}
    }
}
