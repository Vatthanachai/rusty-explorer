//! rf-win's `hotkey`: the quick search's shortcut for the whole desktop. Under Wayland a program cannot take a key for the whole
//! desktop (the desktop portal's GlobalShortcuts would ask the user, and is not used yet), so a shortcut is refused as
//! [`HotkeyError::Unsupported`], which Settings shows as a shortcut that does not work.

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

/// Never called: no shortcut is held.
pub fn set_handler(_f: impl Fn() + Send + 'static) {}

/// None is always fine; a shortcut is [`HotkeyError::Unsupported`].
pub fn set(keys: Option<&str>) -> Result<(), HotkeyError> {
    match keys {
        None => Ok(()),
        Some(_) => Err(HotkeyError::Unsupported),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_no_shortcut_is_held() {
        assert_eq!(super::set(None), Ok(()));
        assert_eq!(super::set(Some("Alt+Space")), Err(super::HotkeyError::Unsupported));
    }
}
