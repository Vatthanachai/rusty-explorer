//! Windows' preview handlers and its Media Foundation player where there are none. Every type is told to have no handler and to be
//! unplayable, so rf-app shows what it draws itself (pictures, text, rf-player's video) and never gets to the calls that place a
//! host window; those do nothing. Only the names rf-app asks for are here, as in rf-win's `preview_host`.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// A rectangle in screen pixels (the `windows` crate's, which rf-win takes, is not there on Linux).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaEvent {
    Playing(bool),
    DoubleClick,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaState {
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
}

pub struct Colors {
    pub background: u32,
    pub text: u32,
}

/// The handler Windows has for the file's type: none. (rf-win answers with its class id; rf-app only asks whether there is one.)
pub fn handler_for(_path: &Path) -> Option<()> {
    None
}

pub fn is_playable(_path: &Path) -> bool {
    false
}

pub fn mf_decodes(_codec: &str) -> bool {
    false
}

pub fn set_media_events(_f: impl Fn(MediaEvent) + Send + 'static) {}

pub fn media_play(_owner: isize, _path: &Path, _rect: Option<RECT>) {}

pub fn media_play_from(_owner: isize, _path: &Path, _rect: Option<RECT>, _start: Option<f64>) {}

pub fn media_pause() {}

pub fn media_toggle() -> Option<bool> {
    None
}

pub fn media_seek(_fraction: f64) {}

pub fn media_state() -> Option<MediaState> {
    None
}

pub fn media_reposition(_rect: RECT) {}

pub fn begin_show(_owner: isize) -> u64 {
    0
}

/// Whether a handler showed the file: never.
pub fn show_gen(_epoch: u64, _owner: isize, _path: &Path, _rect: RECT, _colors: &Colors) -> bool {
    false
}

pub fn set_holes(_holes: Vec<RECT>) {}

pub fn host_exists() -> bool {
    false
}

pub fn hide() {}

/// Whether nothing of ours holds these files any more: nothing ever did.
pub fn release_paths(_paths: &[PathBuf], _limit: Duration) -> bool {
    true
}

pub fn detach_for_hide() {}

pub fn detach_from(_owner: isize) {}

pub fn reposition(_rect: RECT) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// A delete waits for `release_paths`, and the pane hosts whatever has a handler.
    #[test]
    fn nothing_is_hosted_so_nothing_is_held() {
        let film = Path::new("/tmp/film.mp4");
        assert!(handler_for(film).is_none() && !is_playable(film) && !host_exists());
        assert!(release_paths(&[film.to_path_buf()], Duration::ZERO));
    }
}
