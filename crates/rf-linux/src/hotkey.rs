//! rf-win's `hotkey`: the quick search's shortcut for the whole desktop. Under Wayland a program cannot take a key for the whole
//! desktop itself; KDE has a service that holds such shortcuts, on X11 too, and the app hands its call in ([`set_backend`]).
//! Elsewhere a shortcut is refused as [`HotkeyError::Unsupported`], which Settings shows with what the user can do instead.

use std::sync::OnceLock;

/// Why a shortcut can't be the hotkey.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    /// Not a shortcut we can register (no modifier, unknown key).
    Invalid,
    /// Another app has it.
    Taken,
    /// This desktop does not let a program have one (only on Linux).
    Unsupported,
}

/// Holds a key (Qt's code) or none; whether it is held, `None` without an answer.
type Hold = fn(Option<i32>) -> Option<bool>;
type OnPress = fn(Box<dyn Fn() + Send>);

static BACKEND: OnceLock<(Hold, OnPress)> = OnceLock::new();

/// Hands in KDE's service (once; a second call is ignored). Another desktop is not asked, even with the service installed: it would
/// take the shortcut and never tell of a press.
pub fn set_backend(hold: Hold, on_press: OnPress) {
    if crate::folder_custom::is_kde() {
        let _ = BACKEND.set((hold, on_press));
    }
}

/// Where a press goes (called on a thread of its own; the newest caller wins).
pub fn set_handler(f: impl Fn() + Send + 'static) {
    if let Some((_, on_press)) = BACKEND.get() {
        on_press(Box::new(f));
    }
}

/// Makes `keys` (GPUI's syntax: "alt-space", "ctrl-shift-k") the hotkey, or drops it (`None`). Waits for the answer.
pub fn set(keys: Option<&str>) -> Result<(), HotkeyError> {
    let key = match keys {
        None => None,
        Some(k) => Some(parse(k, crate::keys::shifted_char).ok_or(HotkeyError::Invalid)?),
    };
    match (BACKEND.get(), key) {
        (None, None) => Ok(()),
        (None, Some(_)) => Err(HotkeyError::Unsupported),
        (Some((hold, _)), _) => match hold(key) {
            _ if key.is_none() => Ok(()),
            Some(true) => Ok(()),
            Some(false) => Err(HotkeyError::Taken),
            None => Err(HotkeyError::Unsupported),
        },
    }
}

const SHIFT: i32 = 0x0200_0000;

/// "alt-space" → Qt's code of the key with its modifiers. A modifier is required (a bare key would be taken from every app).
/// `shifted`: the sign Shift gives on a key of the number row, by its Windows code.
fn parse(keys: &str, shifted: impl Fn(u16) -> Option<String>) -> Option<i32> {
    let keys = keys.trim().to_ascii_lowercase();
    let (mods_part, key) = match keys.strip_suffix("--") {
        Some(m) => (m, "-"),
        None => keys.rsplit_once('-')?,
    };
    let mut mods = 0;
    for m in mods_part.split('-').filter(|m| !m.is_empty()) {
        mods |= match m {
            "ctrl" => 0x0400_0000,
            "alt" => 0x0800_0000,
            "shift" => SHIFT,
            "win" => 0x1000_0000,
            _ => return None,
        };
    }
    if mods == 0 {
        return None;
    }
    let code = match key {
        "space" => 0x20,
        "tab" if mods & SHIFT != 0 => 0x0100_0002,
        "tab" => 0x0100_0001,
        "backspace" => 0x0100_0003,
        "enter" => 0x0100_0004,
        "insert" => 0x0100_0006,
        "delete" => 0x0100_0007,
        "home" => 0x0100_0010,
        "end" => 0x0100_0011,
        "left" => 0x0100_0012,
        "up" => 0x0100_0013,
        "right" => 0x0100_0014,
        "down" => 0x0100_0015,
        "pageup" => 0x0100_0016,
        "pagedown" => 0x0100_0017,
        k if k.len() >= 2 && k.starts_with('f') => {
            let n = k[1..].parse::<i32>().ok().filter(|n| (1..=24).contains(n))?;
            0x0100_0030 + n - 1
        }
        k => {
            let mut signs = k.chars();
            let (Some(c), None) = (signs.next(), signs.next()) else { return None };
            if c.is_ascii_alphabetic() {
                c.to_ascii_uppercase() as i32
            } else if mods & SHIFT == 0 && c.is_ascii_graphic() {
                c as i32
            } else if c.is_ascii_digit() {
                // (KDE names such a press by the sign it gives, "!" for Shift and 1, and leaves Shift out)
                let sign = shifted(c as u16)?.chars().next().filter(char::is_ascii_graphic)?;
                mods &= !SHIFT;
                sign as i32
            } else {
                return None;
            }
        }
    };
    // (Shift and a digit alone would take a sign from every program)
    (mods != 0).then_some(mods | code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_desktops_service_only_no_shortcut_is_held() {
        assert_eq!(set(None), Ok(()));
        assert_eq!(set(Some("Alt+Space")), Err(HotkeyError::Invalid));
        assert_eq!(set(Some("alt-space")), Err(HotkeyError::Unsupported));
    }

    #[test]
    fn shortcuts_have_qts_codes() {
        let us = |vk| (vk == 0x31).then(|| "!".to_string());
        for (keys, code) in [
            ("alt-space", 0x0800_0020),
            ("ctrl-shift-k", 0x0600_004B),
            ("alt-win-f5", 0x1900_0034),
            ("ctrl-1", 0x0400_0031),
            ("ctrl-alt-shift-1", 0x0C00_0021),
            ("ctrl--", 0x0400_002D),
            ("ctrl-shift-tab", 0x0700_0002),
        ] {
            assert_eq!(parse(keys, us), Some(code), "{keys}");
        }
        // no modifier, not a key, or one KDE would not know again
        for bad in ["", "-", "space", "shift-1", "ctrl-shift-2", "ctrl-shift-;", "ctrl-nothing", "ctrl-escape", "ctrl-f0", "ctrl-f99", "ctrl-ก", "fn-a"] {
            assert_eq!(parse(bad, us), None, "{bad}");
        }
    }
}
