//! rf-win's `toast_post`: notifications of our own with buttons, which Ferry asks with ("accept these files?") and tells of arrived
//! files with. On Linux they go to the desktop's notification service (org.freedesktop.Notifications on the session bus).
//!
//! [`show`] is called on the interface thread, and a bus call can take long, so a thread of ours does the talking and `show` only
//! hands it over. When the service turns out not to be there, or to have no buttons, a question ([`Toast::stays`]) is answered as if
//! the notification itself had been clicked: Ferry then asks in its own window. The same when the user closes a question's
//! notification without an answer: the other device still waits for one.
//!
//! Titles and lines carry device and file names from other machines. A service may read a notification's text as markup, so it is
//! escaped for those; and what comes back from the service only picks one of the arguments kept here, it is never one itself.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use crossbeam_channel::{Sender, unbounded};
use oo7::zbus::{self, Connection, Proxy, export::futures_core::Stream, zvariant::Value};

use crate::credentials::block_on;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// How long the service may take for one answer (it may have to be started first).
const WAIT: Duration = Duration::from_secs(5);

/// The longest title or line, in characters: more is never read in a notification.
const MAX_TEXT: usize = 300;

/// The action a click on the notification itself is reported as (the specification's name).
const CLICK: &str = "default";

pub struct Button {
    pub label: String,
    /// What `on_activate` gets when it is pressed.
    pub argument: String,
}

/// What a notification says and offers.
pub struct Toast<'a> {
    /// Names it: a later one with the same tag replaces it, [`remove`] takes it away.
    pub tag: &'a str,
    pub title: &'a str,
    pub lines: &'a [&'a str],
    /// What `on_activate` gets for a click on the notification itself.
    pub launch: &'a str,
    pub buttons: &'a [Button],
    /// Stays on screen until it is answered (a question), instead of going to the notification list after a few seconds.
    pub stays: bool,
}

type Handler = Arc<dyn Fn(String) + Send + Sync>;

/// A notification as the thread sends it.
struct Post {
    tag: String,
    title: String,
    lines: Vec<String>,
    launch: String,
    buttons: Vec<Button>,
    stays: bool,
    on_activate: Handler,
}

enum Job {
    Show(Post),
    Remove(String),
}

/// One on the screen or in the desktop's list.
struct Shown {
    tag: String,
    launch: String,
    arguments: Vec<String>,
    stays: bool,
    on_activate: Handler,
}

/// The ones shown and not yet answered or closed, by the number the service gave them.
static LIVE: Mutex<Option<HashMap<u32, Shown>>> = Mutex::new(None);

fn live() -> MutexGuard<'static, Option<HashMap<u32, Shown>>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shows a notification. `on_activate` (called on a thread of ours) gets the argument of the button pressed, or `launch`.
pub fn show(_app_id: &str, toast: &Toast, on_activate: impl Fn(String) + Send + Sync + 'static) -> std::io::Result<()> {
    let post = Post {
        tag: toast.tag.to_string(),
        title: plain(toast.title),
        lines: toast.lines.iter().map(|l| plain(l)).collect(),
        launch: toast.launch.to_string(),
        buttons: toast.buttons.iter().map(|b| Button { label: b.label.clone(), argument: b.argument.clone() }).collect(),
        stays: toast.stays,
        on_activate: Arc::new(on_activate),
    };
    jobs()?.send(Job::Show(post)).map_err(|_| std::io::Error::other("the notification thread ended"))
}

/// Takes a notification away (answered elsewhere, or no longer asked).
pub fn remove(_app_id: &str, tag: &str) {
    if let Ok(jobs) = jobs() {
        let _ = jobs.send(Job::Remove(tag.to_string()));
    }
}

/// The way to the thread that talks to the service, started at the first use.
fn jobs() -> std::io::Result<&'static Sender<Job>> {
    static JOBS: OnceLock<Option<Sender<Job>>> = OnceLock::new();
    JOBS.get_or_init(|| {
        let (tx, rx) = unbounded();
        let run = move || {
            let mut service = None;
            for job in rx {
                match job {
                    Job::Show(post) => {
                        let (launch, stays, on_activate) = (post.launch.clone(), post.stays, post.on_activate.clone());
                        if let Err(e) = block_on(send(&mut service, post)) {
                            log::info!("notifications: {e}");
                            // (connected anew for the next one, unless it answered and only has no buttons)
                            if !matches!(e, zbus::Error::Unsupported) {
                                service = None;
                            }
                            if stays {
                                on_activate(launch);
                            }
                        }
                    }
                    Job::Remove(tag) => {
                        let ids = take_tag(live().get_or_insert_default(), &tag);
                        if let Some(s) = &service {
                            for id in ids {
                                let _ = block_on(s.proxy.call_method("CloseNotification", &(id,)));
                            }
                        }
                    }
                }
            }
        };
        std::thread::Builder::new().name("rf-notify".into()).spawn(run).ok().map(|_| tx)
    })
    .as_ref()
    .ok_or_else(|| std::io::Error::other("no thread for notifications"))
}

struct Service {
    proxy: Proxy<'static>,
    /// It reads a notification's text as markup.
    markup: bool,
    /// It shows buttons and reports clicks.
    actions: bool,
}

async fn connect() -> zbus::Result<Service> {
    let bus: Connection = zbus::connection::Builder::session()?.method_timeout(WAIT).build().await?;
    let proxy = Proxy::new(&bus, SERVICE, PATH, SERVICE).await?;
    let can: Vec<String> = proxy.call("GetCapabilities", &()).await?;
    let has = |what: &str| can.iter().any(|c| c == what);
    let (markup, actions) = (has("body-markup"), has("actions"));
    let mut signals = proxy.receive_all_signals().await?;
    std::thread::Builder::new().name("rf-notify-answers".into()).spawn(move || {
        while let Some(m) = block_on(std::future::poll_fn(|cx| std::pin::Pin::new(&mut signals).poll_next(cx))) {
            let header = m.header();
            let call = match header.member().map(|n| n.as_str()) {
                Some("ActionInvoked") => m.body().deserialize::<(u32, String)>().ok().and_then(|(id, key)| pressed(live().get_or_insert_default(), id, &key)),
                // (comes before the press it belongs to)
                Some("ActivationToken") => {
                    if let Ok((id, token)) = m.body().deserialize::<(u32, String)>()
                        && live().as_ref().is_some_and(|l| l.contains_key(&id))
                    {
                        crate::activation::received(&token);
                    }
                    None
                }
                Some("NotificationClosed") => m.body().deserialize::<(u32, u32)>().ok().and_then(|(id, _)| closed(live().get_or_insert_default(), id)),
                _ => None,
            };
            // (the list is free again by now: the answer may take the notification away)
            if let Some((on_activate, argument)) = call {
                on_activate(argument);
            }
        }
    })?;
    Ok(Service { proxy, markup, actions })
}

async fn send(service: &mut Option<Service>, post: Post) -> zbus::Result<()> {
    if service.is_none() {
        *service = Some(connect().await?);
    }
    let Some(s) = service else { return Ok(()) };
    if post.stays && !s.actions {
        return Err(zbus::Error::Unsupported);
    }
    let body = body(&post.lines, s.markup);
    let keys: Vec<String> = (0..post.buttons.len()).map(|i| i.to_string()).collect();
    let mut actions: Vec<&str> = Vec::new();
    if s.actions {
        // (the click's name is asked for by the specification and not shown)
        actions.extend([CLICK, post.title.as_str()]);
        for (key, b) in keys.iter().zip(&post.buttons) {
            actions.extend([key.as_str(), b.label.as_str()]);
        }
    }
    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("desktop-entry", Value::from("rusty-explorer"));
    hints.insert("sound-name", Value::from("message-new-instant"));
    // (critical is what stays on the screen, on GNOME and KDE, whatever the time asked for)
    hints.insert("urgency", Value::from(if post.stays { 2u8 } else { 1u8 }));
    let expires: i32 = if post.stays { 0 } else { -1 };
    let old = live().get_or_insert_default().iter().find(|(_, s)| s.tag == post.tag).map_or(0, |(id, _)| *id);
    let id: u32 = s.proxy.call("Notify", &("Rusty Explorer", old, "rusty-explorer", post.title.as_str(), body.as_str(), actions, hints, expires)).await?;
    let mut live = live();
    let live = live.get_or_insert_default();
    take_tag(live, &post.tag);
    let arguments = post.buttons.into_iter().map(|b| b.argument).collect();
    live.insert(id, Shown { tag: post.tag, launch: post.launch, arguments, stays: post.stays, on_activate: post.on_activate });
    Ok(())
}

fn take_tag(live: &mut HashMap<u32, Shown>, tag: &str) -> Vec<u32> {
    let ids: Vec<u32> = live.iter().filter(|(_, s)| s.tag == tag).map(|(id, _)| *id).collect();
    for id in &ids {
        live.remove(id);
    }
    ids
}

/// A button or the notification itself was pressed: what to call, with what.
fn pressed(live: &mut HashMap<u32, Shown>, id: u32, key: &str) -> Option<(Handler, String)> {
    let s = live.get(&id)?;
    let argument = if key == CLICK { s.launch.clone() } else { s.arguments.get(key.parse::<usize>().ok()?)?.clone() };
    live.remove(&id).map(|s| (s.on_activate, argument))
}

/// A notification is gone. A question among them was not answered (an answer takes it off the list first): it is asked in the window.
fn closed(live: &mut HashMap<u32, Shown>, id: u32) -> Option<(Handler, String)> {
    live.remove(&id).filter(|s| s.stays).map(|s| (s.on_activate, s.launch))
}

/// A name from another machine, as one short line.
fn plain(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect()
}

fn body(lines: &[String], markup: bool) -> String {
    let all = lines.join("\n");
    if markup { all.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") } else { all }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(stays: bool) -> HashMap<u32, Shown> {
        let arguments = vec!["no".to_string(), "yes".to_string()];
        HashMap::from([(7, Shown { tag: "q".into(), launch: "show".into(), arguments, stays, on_activate: Arc::new(|_| {}) })])
    }

    fn said(call: Option<(Handler, String)>) -> Option<String> {
        call.map(|(_, a)| a)
    }

    #[test]
    fn names_from_other_machines_are_no_markup() {
        let lines = [plain("<b>a</b> & \u{1b}[1mb\n"), "it's".to_string()];
        assert_eq!(body(&lines, true), "&lt;b&gt;a&lt;/b&gt; &amp; [1mb\nit's");
        assert_eq!(body(&lines, false), "<b>a</b> & [1mb\nit's");
        assert_eq!(plain(&"ก".repeat(5000)).chars().count(), MAX_TEXT);
    }

    /// A signal's bytes with these flags and, after the fields every signal has, one string field with this code.
    fn signal(flags: u8, code: u8) -> Vec<u8> {
        let mut fields = Vec::new();
        for (code, kind, value) in [(1, b'o', "/a"), (2, b's', "a.b"), (3, b's', "C"), (code, b's', "later")] {
            fields.resize(fields.len().next_multiple_of(8), 0);
            fields.extend([code, 1, kind, 0]);
            fields.extend((value.len() as u32).to_le_bytes());
            fields.extend(value.bytes().chain([0]));
        }
        let mut bytes = vec![b'l', 4, flags, 1, 0, 0, 0, 0, 1, 0, 0, 0];
        bytes.extend((fields.len() as u32).to_le_bytes());
        bytes.extend(fields);
        bytes.resize(bytes.len().next_multiple_of(8), 0);
        bytes
    }

    /// zbus 5 closed the connection at such a message, and the app got no answer from the bus any more (RUSTSEC-2026-0724, fixed in
    /// our copy in vendor/zbus: this fails when an update loses it).
    #[test]
    fn an_unknown_header_field_or_flag_is_ignored() {
        use zbus::zvariant::{Endian, serialized};
        let read = |bytes| {
            let data = serialized::Data::new(bytes, serialized::Context::new_dbus(Endian::Little, 0));
            // SAFETY: no message here says that it carries file descriptors; the bytes are made above.
            unsafe { zbus::Message::from_bytes(data) }
        };
        for (flags, code) in [(1, 200), (1, 10), (0x81, 255), (0xF9, 200)] {
            let message = read(signal(flags, code)).unwrap();
            assert_eq!(message.header().member().map(|m| m.as_str()), Some("C"), "{flags} {code}");
            assert_eq!(message.primary_header().flags().bits(), 1);
        }
        // 0 is no code at all, by the specification
        assert!(read(signal(1, 0)).is_err());
    }

    #[test]
    fn a_press_gives_its_argument_once() {
        for (key, argument) in [("0", "no"), ("1", "yes"), (CLICK, "show")] {
            let mut live = one(true);
            assert_eq!(said(pressed(&mut live, 7, key)).as_deref(), Some(argument));
            // the service then says it closed, which is no second answer
            assert_eq!(said(closed(&mut live, 7)), None);
        }
    }

    #[test]
    fn what_the_service_makes_up_is_no_answer() {
        let mut live = one(true);
        for (id, key) in [(8, "1"), (7, "2"), (7, "-1"), (7, "yes"), (7, ""), (7, "99999999999999999999999")] {
            assert_eq!(said(pressed(&mut live, id, key)), None);
        }
        assert_eq!(live.len(), 1);
    }

    #[test]
    fn a_question_closed_without_an_answer_is_asked_in_the_window() {
        assert_eq!(said(closed(&mut one(true), 7)).as_deref(), Some("show"));
        assert_eq!(said(closed(&mut one(false), 7)), None);
        let mut live = one(true);
        assert_eq!(take_tag(&mut live, "q"), [7]);
        assert_eq!(said(closed(&mut live, 7)), None);
    }
}
