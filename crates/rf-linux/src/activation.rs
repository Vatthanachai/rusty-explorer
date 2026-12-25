//! The right to come to the front, passed between programs. A Wayland compositor gives a program that starts another one a token for
//! the click that did it; the window that shows the token comes forward, and any other only asks for attention ("... is ready"). A
//! second launch has the token in its environment while the window is the first copy's, so it is sent along
//! ([`crate::handover_os`]). A click on a notification comes with one too ([`crate::toast_post`]).
//!
//! The window belongs to GPUI's connection to the display, so the app hands that way in ([`set_receiver`], at its start).

use std::sync::OnceLock;

const VARIABLE: &str = "XDG_ACTIVATION_TOKEN";

/// The longest token taken. GNOME's hold the names of two programs and the computer's.
pub(crate) const LONGEST: usize = 1024;

static RECEIVER: OnceLock<fn(String)> = OnceLock::new();

/// Hands in where tokens go (`gpui_linux::activation::give`; once, a second call is ignored).
pub fn set_receiver(f: fn(String)) {
    let _ = RECEIVER.set(f);
}

/// The token this process was started with. (GPUI takes it out of the environment when it starts, so programs we start do not get it.)
pub(crate) fn of_this_launch() -> Option<String> {
    std::env::var(VARIABLE).ok().filter(|t| usable(t))
}

/// A token from outside: for the window that comes forward next.
pub(crate) fn received(token: &str) {
    if let Some(give) = RECEIVER.get()
        && usable(token)
    {
        give(token.to_string());
    }
}

fn usable(token: &str) -> bool {
    !token.is_empty() && token.len() <= LONGEST && !token.contains(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_a_token_is_taken() {
        assert!(usable("gnome-shell/Rusty Explorer/2134-1-pc_TIME5512"));
        for bad in ["", "a\0b", "a\nb", "\u{1}", &"x".repeat(LONGEST + 1)] {
            assert!(!usable(bad), "{bad:?}");
        }
    }
}
