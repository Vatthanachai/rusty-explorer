//! The system half of rf-win's `appvolume` on Linux: each program's own sound level, from the sound server (PipeWire or PulseAudio,
//! both answer `pactl`). A "sink input" is the server's name for one program's stream, as a session is Windows'; its level is the one
//! the desktop's own mixer shows, and the output device's level is not touched.
//!
//! The dock's per-app level (`read`, `nudge`) asks which windows are an app's, which only the Windows dock knows: no sound here. The
//! mixer (`mixer`, the slider's level) names programs by their file, as on Windows.

use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::appvolume::{Level, MixerApp, mixer_name, mixer_rows};

/// One change at a time (see rf-win's note on the module): a read and a write of two drags would otherwise cross.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// One program's stream: its number for `pactl`, the program's name and its level.
#[derive(Debug, Clone, PartialEq)]
struct Stream {
    index: u64,
    name: String,
    level: Level,
}

/// The streams in `pactl -f json list sink-inputs`. A stream without a number or a level is left out; names come from the program's
/// file (`application.process.binary`), else the name it gives itself, else its process number.
fn parse_streams(json: &str) -> Vec<Stream> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let mut out = Vec::new();
    for it in items.iter().take(4096) {
        let Some(index) = it.get("index").and_then(|v| v.as_u64()) else { continue };
        let props = it.get("properties");
        let prop = |k: &str| props.and_then(|p| p.get(k)).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
        let pid = prop("application.process.id").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        let name = match prop("application.process.binary") {
            Some(bin) => mixer_name(Some(std::path::Path::new(bin)), pid),
            None => prop("application.name").map(str::to_string).unwrap_or_else(|| format!("#{pid}")),
        };
        // (the loudest channel, as the server's own mixers show a stream; 65536 is the full level)
        let Some(channels) = it.get("volume").and_then(|v| v.as_object()) else { continue };
        let Some(loudest) = channels.values().filter_map(|c| c.get("value").and_then(|v| v.as_u64())).max() else { continue };
        let volume = (loudest as f32 / 65536.0).clamp(0.0, 1.0);
        let muted = it.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
        out.push(Stream { index, name, level: Level { volume, muted } });
    }
    out
}

fn pactl(args: &[&str]) -> Option<String> {
    let exe = crate::shell::find_program(std::ffi::OsStr::new("pactl"))?;
    let out = Command::new(exe).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

fn streams() -> Vec<Stream> {
    pactl(&["-f", "json", "list", "sink-inputs"]).map(|j| parse_streams(&j)).unwrap_or_default()
}

/// The desktop's "lines per notch": the toolkit's own default, as Linux has no setting the app can read for it.
pub fn wheel_lines() -> u32 {
    3
}

pub fn probe(_all_windows: &[isize]) -> Vec<(u32, Option<u32>, Option<Level>)> {
    Vec::new()
}

pub fn read(_app_windows: &[isize], _all_windows: &[isize]) -> (usize, Option<Level>) {
    (0, None)
}

pub fn nudge(_app_windows: &[isize], _all_windows: &[isize], _notches: i32) -> Option<Level> {
    None
}

/// The programs that play now. Reads only; blocks while the sound server answers.
pub fn mixer() -> Vec<MixerApp> {
    mixer_rows(streams().into_iter().map(|s| (s.name, s.level)).collect())
}

/// Every stream of the program named `name` gets the level; a level above nothing takes the mute off, as on Windows.
pub fn apply_mixer_level(name: &str, volume: f32) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let percent = format!("{}%", (volume.clamp(0.0, 1.0) * 100.0).round() as u32);
    for s in streams().into_iter().filter(|s| s.name == name) {
        let index = s.index.to_string();
        let _ = pactl(&["set-sink-input-volume", &index, &percent]);
        if volume > 0.0 && s.level.muted {
            let _ = pactl(&["set-sink-input-mute", &index, "0"]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_streams_are_read_from_pactl_and_a_broken_answer_is_none() {
        let json = r#"[
            {"index": 42, "mute": false, "volume": {"front-left": {"value": 32768}, "front-right": {"value": 65536}},
             "properties": {"application.name": "Firefox", "application.process.binary": "firefox", "application.process.id": "1234"}},
            {"index": 43, "mute": true, "volume": {"mono": {"value": 16384}}, "properties": {"application.name": "Music"}},
            {"index": 44, "mute": false, "volume": {}, "properties": {}},
            {"mute": false, "volume": {"mono": {"value": 1}}},
            {"index": 45, "mute": false, "volume": {"mono": {"value": 99999999}}, "properties": {"application.process.id": "77"}}
        ]"#;
        let s = parse_streams(json);
        assert_eq!(s.len(), 3);
        assert_eq!((s[0].index, s[0].name.as_str(), s[0].level), (42, "firefox", Level { volume: 1.0, muted: false }));
        assert_eq!((s[1].name.as_str(), s[1].level), ("Music", Level { volume: 0.25, muted: true }));
        assert_eq!((s[2].name.as_str(), s[2].level.volume), ("#77", 1.0), "a level above full is full");
        assert!(parse_streams("").is_empty() && parse_streams("{}").is_empty() && parse_streams("[1, null]").is_empty());
    }

    #[test]
    fn the_dock_has_no_sound_on_linux() {
        assert_eq!(read(&[], &[]), (0, None));
        assert_eq!(nudge(&[1], &[1], 3), None);
        assert_eq!(wheel_lines(), 3);
    }

    #[test]
    fn fuzz_what_pactl_says() {
        let said = r#"[{"index":7,"mute":false,"volume":{"front-left":{"value":32768},"front-right":{"value":65536}},"properties":{"application.process.binary":"/usr/bin/firefox","application.process.id":"42","application.name":"Firefox"}}]"#;
        crate::fuzz::changed_text(&[said], 5000, |t| assert!(parse_streams(t).iter().all(|s| (0. ..=1.).contains(&s.level.volume))));
    }
}
