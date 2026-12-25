//! Rusty Explorer's addition (see VENDORED.md): one shortcut that works whichever program is in front, on KDE. Its KGlobalAccel
//! service holds the shortcuts of the whole desktop, on Wayland and on X11, and is asked over D-Bus. (The desktop portal has
//! shortcuts too, but there KDE opens its settings and has the user choose the keys, and most desktops do not offer it.)

use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use ashpd::zbus::{Connection, Proxy, proxy::SignalStream};
use smol::stream::StreamExt;

const SERVICE: &str = "org.kde.kglobalaccel";
/// The program and the shortcut, each as KDE files it and as its settings show it.
const PROGRAM: &str = "rusty-explorer";
const SHORTCUT: &str = "quick-search";
const NAMES: [&str; 4] = [PROGRAM, SHORTCUT, "Rusty Explorer", "HyperSearch"];
/// Held from now on, and the keys given are used, not the ones KDE has on file from an earlier start.
const SET_PRESENT_NO_AUTOLOADING: u32 = 2 | 4;
/// How long a caller waits for the service, which answers in a few milliseconds.
const PATIENCE: Duration = Duration::from_millis(700);

/// A key sequence as Qt sends it: up to four presses, of which only the first is used.
type Keys = (Vec<i32>,);

struct Ask {
    key: Option<i32>,
    reply: Sender<Option<bool>>,
}

static ON_PRESS: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

/// Where a press goes (called on the shortcut's own thread; the newest caller wins).
pub fn on_press(f: Box<dyn Fn() + Send>) {
    if let Ok(mut on) = ON_PRESS.lock() {
        *on = Some(f);
    }
}

/// Holds `key` (Qt's code: the key with its modifiers) in place of the one before, or none. Whether it is held now: `Some(false)`
/// when another program has it, `None` when the service does not answer.
pub fn set(key: Option<i32>) -> Option<bool> {
    static ASKS: OnceLock<Option<smol::channel::Sender<Ask>>> = OnceLock::new();
    let asks = ASKS.get_or_init(|| {
        let (tx, rx) = smol::channel::unbounded();
        let started = std::thread::Builder::new().name("kde-shortcut".into()).spawn(move || smol::block_on(serve(rx)));
        started.inspect_err(|e| log::warn!("no shortcut for the whole desktop: {e}")).is_ok().then_some(tx)
    });
    let (reply, answer) = channel();
    asks.as_ref()?.try_send(Ask { key, reply }).ok()?;
    answer.recv_timeout(PATIENCE).ok()?
}

/// The shortcut held, and its presses.
struct Held {
    accel: Proxy<'static>,
    presses: SignalStream<'static>,
}

async fn serve(asks: smol::channel::Receiver<Ask>) {
    let mut held: Option<Held> = None;
    loop {
        let pressed = async {
            match &mut held {
                Some(h) => Err(h.presses.next().await),
                None => std::future::pending().await,
            }
        };
        match smol::future::or(async { Ok(asks.recv().await) }, pressed).await {
            Ok(Ok(ask)) => {
                if let Some(h) = held.take() {
                    let _ = let_go(&h.accel).await;
                }
                let answer = match ask.key {
                    None => Some(false),
                    Some(key) => match hold(key).await {
                        Ok(h) => {
                            held = h;
                            Some(held.is_some())
                        }
                        Err(e) => {
                            log::warn!("KDE's shortcut service: {e:#}");
                            None
                        }
                    },
                };
                let _ = ask.reply.send(answer);
            }
            Ok(Err(_)) => return,
            Err(Some(press)) => {
                // (the signal is the program's own, whichever of its shortcuts was pressed)
                let ours = press.body().deserialize::<(String, String, i64)>().is_ok_and(|(_, shortcut, _)| shortcut == SHORTCUT);
                if ours
                    && let Ok(on) = ON_PRESS.lock()
                    && let Some(f) = on.as_ref()
                {
                    f();
                }
            }
            // (the session's bus is gone, and the session with it)
            Err(None) => held = None,
        }
    }
}

/// `None`: another program has the key.
async fn hold(key: i32) -> anyhow::Result<Option<Held>> {
    let bus = Connection::session().await?;
    let accel = Proxy::new(&bus, SERVICE, "/kglobalaccel", "org.kde.KGlobalAccel").await?;
    let names = NAMES.to_vec();
    let _: () = accel.call("doRegister", &(&names,)).await?;
    let wanted: Vec<Keys> = vec![(vec![key, 0, 0, 0],)];
    let given: Vec<Keys> = accel.call("setShortcutKeys", &(&names, wanted, SET_PRESENT_NO_AUTOLOADING)).await?;
    if !given.iter().any(|(keys,)| keys.first() == Some(&key)) {
        let_go(&accel).await?;
        return Ok(None);
    }
    let path: ashpd::zvariant::OwnedObjectPath = accel.call("getComponent", &(PROGRAM,)).await?;
    let program = Proxy::new(&bus, SERVICE, path, "org.kde.kglobalaccel.Component").await?;
    let presses = program.receive_signal("globalShortcutPressed").await?;
    Ok(Some(Held { accel, presses }))
}

/// Takes the shortcut out of KDE's list, so that its keys are free and its settings do not show one that does nothing.
async fn let_go(accel: &Proxy<'static>) -> anyhow::Result<()> {
    let _: bool = accel.call("unregister", &(PROGRAM, SHORTCUT)).await?;
    Ok(())
}
