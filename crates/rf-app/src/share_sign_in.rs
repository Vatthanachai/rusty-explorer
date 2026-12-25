//! Signing in to a server of Windows shares on Linux, where no desktop asks for the app: its name and password are asked for here, one
//! after the other, and `rf_win::smb` hands them to the desktop's gvfs. On Windows the system does all of it.

use std::path::{Path, PathBuf};

use gpui_kit::{App, Window};

use crate::t;
use crate::prompt::{Button, Kind};

/// Prefix of a listing error that asks for a server's name and password: `<0|1><place>`, 1 when the ones given were wrong.
const MARK: &str = "\u{1}signin:";

/// A listing's error as the view gets it.
pub fn error_text(e: rf_win::smb::Refused, place: &Path) -> String {
    match e {
        rf_win::smb::Refused::SignIn { wrong } => format!("{MARK}{}{}", wrong as u8, place.display()),
        rf_win::smb::Refused::Other(why) => why,
    }
}

/// The place an error of [`error_text`] is about, and whether the password was wrong.
pub fn wanted(error: &str) -> Option<(PathBuf, bool)> {
    let rest = error.strip_prefix(MARK)?;
    Some((PathBuf::from(rest.get(1..)?), rest.starts_with('1')))
}

/// Asks for the name and then the password; `then` runs once both were entered.
pub fn ask(place: &Path, wrong: bool, window: &mut Window, cx: &mut App, then: impl Fn(&mut App) + Clone + 'static) {
    let Some(server) = rf_win::smb::server(place) else { return };
    let msg = if wrong { t!("The user name or the password is wrong. Try again.") } else { t!("The server asks who you are. A Windows domain goes before the name: DOMAIN\\name.") };
    let title = format!("{} — {server}", t!("User name"));
    // (the name in the address, `smb://me@nas`, else the user's own)
    let name = server.split_once('@').map(|(u, _)| u.to_string()).or_else(|| std::env::var("USER").ok()).unwrap_or_default();
    crate::prompt::show(
        title,
        Some(msg.to_string()),
        Some((name, t!("User name").to_string())),
        vec![
            Button::new(t!("Next"), Kind::Primary, move |text, window, cx| {
                let user = text.unwrap_or_default().trim().to_string();
                if user.is_empty() {
                    return Err(t!("The user name can't be empty").to_string());
                }
                let (server, then) = (server.clone(), then.clone());
                window.defer(cx, move |window, cx| ask_password(server, user, window, cx, then));
                Ok(())
            }),
            Button::cancel(),
        ],
        window,
        cx,
    );
}

fn ask_password(server: String, user: String, window: &mut Window, cx: &mut App, then: impl Fn(&mut App) + 'static) {
    crate::prompt::show_secret(
        format!("{} — {user}, {server}", t!("Password")),
        Some(t!("Written nowhere. The server stays open until you disconnect it or sign out of the desktop.").to_string()),
        t!("Password").to_string(),
        vec![
            Button::new(t!("OK"), Kind::Primary, move |text, _, cx| {
                let pw = text.unwrap_or_default();
                if pw.is_empty() {
                    return Err(t!("The password can't be empty").to_string());
                }
                rf_win::smb::set_sign_in(&server, &user, &pw);
                then(cx);
                Ok(())
            }),
            Button::cancel(),
        ],
        window,
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_that_asks_names_its_place() {
        let place = Path::new(r"\\nas/My Files");
        for wrong in [false, true] {
            assert_eq!(wanted(&error_text(rf_win::smb::Refused::SignIn { wrong }, place)), Some((place.to_path_buf(), wrong)));
        }
        assert_eq!(wanted(&error_text(rf_win::smb::Refused::Other("no route".into()), place)), None);
        assert_eq!(wanted(MARK), None);
    }
}
