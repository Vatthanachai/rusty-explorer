//! Rusty Explorer's addition (see VENDORED.md): the right to come to the front that another program passed on. A Wayland compositor
//! lets a window forward only with a token made for a click of the user's, and that click may have been elsewhere: in the program
//! that started a second copy of this one, or on a notification.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a token waits for the window it was given for. One left over must not bring an unrelated window forward later.
const LIFE: Duration = Duration::from_secs(10);

static GIVEN: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// Keeps `token` for the next window that is asked to come forward, or that opens. May be called from any thread.
pub fn give(token: String) {
    *GIVEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((token, Instant::now()));
}

/// The token given last, once.
pub(super) fn take() -> Option<String> {
    let given = GIVEN.lock().unwrap_or_else(|e| e.into_inner()).take();
    given.filter(|(_, at)| at.elapsed() < LIFE).map(|(token, _)| token)
}

/// Tells an X11 desktop that the program it is starting is there, and takes the launch's mark out of the environment, so programs we
/// start do not get it. The pointer shows a launch until then, for many seconds. (On Wayland the token does this.)
///
/// # Safety
/// It changes the environment: to be called before the process has other threads.
pub unsafe fn launch_is_over() {
    const VARIABLE: &str = "DESKTOP_STARTUP_ID";
    let Some(id) = std::env::var_os(VARIABLE) else { return };
    unsafe { std::env::remove_var(VARIABLE) };
    #[cfg(feature = "x11")]
    if std::env::var_os("WAYLAND_DISPLAY").is_none_or(|d| d.is_empty())
        && let Some(id) = id.to_str().filter(|id| !id.is_empty() && id.len() <= 1024)
        && let Err(e) = tell_x11(&over(id))
    {
        log::info!("the desktop was not told that the launch is over: {e}");
    }
}

/// The startup notification specification's words for it.
#[cfg(feature = "x11")]
fn over(id: &str) -> String {
    format!("remove: ID=\"{}\"", id.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Sends `text` to the desktop in the specification's way: in pieces of 20 bytes, ended by a zero.
#[cfg(feature = "x11")]
fn tell_x11(text: &str) -> anyhow::Result<()> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, WindowClass};
    use x11rb::wrapper::ConnectionExt as _;

    let (x, screen) = x11rb::connect(None)?;
    let root = x.setup().roots[screen].root;
    let begin = x.intern_atom(false, b"_NET_STARTUP_INFO_BEGIN")?;
    let more = x.intern_atom(false, b"_NET_STARTUP_INFO")?;
    let (begin, more) = (begin.reply()?.atom, more.reply()?.atom);
    // (the pieces of one message are known by the window they come from)
    let window = x.generate_id()?;
    x.create_window(0, window, root, -1, -1, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().override_redirect(1))?;
    let bytes: Vec<u8> = text.bytes().chain([0]).collect();
    for (i, piece) in bytes.chunks(20).enumerate() {
        let mut data = [0u8; 20];
        data[..piece.len()].copy_from_slice(piece);
        let message = ClientMessageEvent::new(8, window, if i == 0 { begin } else { more }, data);
        x.send_event(false, root, EventMask::PROPERTY_CHANGE, message)?;
    }
    // (all of it has arrived before the connection, and maybe the process, ends)
    x.sync()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "x11")]
    #[test]
    fn an_id_cannot_end_its_quotes() {
        assert_eq!(over("a_TIME1"), r#"remove: ID="a_TIME1""#);
        assert_eq!(over(r#"a" b\"#), r#"remove: ID="a\" b\\""#);
    }

    #[test]
    fn a_token_is_used_once_and_not_late() {
        give("a".into());
        give("b".into());
        assert_eq!(take().as_deref(), Some("b"));
        assert_eq!(take(), None);
        if let Some(long_ago) = Instant::now().checked_sub(LIFE) {
            *GIVEN.lock().unwrap() = Some(("c".into(), long_ago));
            assert_eq!(take(), None);
        }
    }
}
