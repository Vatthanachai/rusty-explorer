//! Secrets kept in the user's keyring, with rf-win's names: the passwords of FTP folders, which `settings.toml` must not hold as plain
//! text. They go to the desktop's Secret Service (GNOME Keyring, KWallet), which shows them under their target name.
//!
//! The app asks while it starts and while it saves, and waits for the answer. So nothing here may open a window or wait for long: a
//! keyring that is locked, or not there, or does not answer holds nothing and takes nothing. The caller then keeps a new password its
//! own way, and one already in the keyring stays there for the next start.

use std::collections::HashMap;
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake};
use std::time::{Duration, Instant};

use oo7::dbus::{Collection, Error, Service};

/// The longest secret, the same as on Windows.
const MAX_SECRET: usize = 5 * 512;

/// How long the keyring may take for one answer, and how long it is left alone after it took longer: several addresses are asked for
/// one after the other, and only the first may wait.
const WAIT: Duration = Duration::from_secs(2);
const LEAVE_ALONE: Duration = Duration::from_secs(30);

/// When the keyring last did not answer in time.
static SILENT: Mutex<Option<Instant>> = Mutex::new(None);

/// Keeps `secret` under `target` (replacing what was there). `false` when the keyring did not take it, or the secret is empty or too
/// long: then the caller has to keep it some other way.
pub fn store(target: &str, _user: &str, secret: &str) -> bool {
    if secret.is_empty() || secret.len() > MAX_SECRET {
        return false;
    }
    let (target, secret) = (target.to_string(), secret.to_string());
    ask(async move {
        let Some(keyring) = open().await? else { return Ok(false) };
        keyring.create_item(&target, &attributes(&target), secret.as_str(), true, None).await?;
        Ok(true)
    })
    .unwrap_or(false)
}

/// The secret kept under `target`, when there is one (and it is text).
pub fn read(target: &str) -> Option<String> {
    let target = target.to_string();
    let bytes = ask(async move {
        let Some(keyring) = open().await? else { return Ok(None) };
        match keyring.search_items(&attributes(&target)).await?.first() {
            Some(item) => Ok(Some(item.secret().await?.as_bytes().to_vec())),
            None => Ok(None),
        }
    })??;
    String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
}

/// Removes what is kept under `target`. `false` when there was nothing (or the keyring did not let it go).
pub fn delete(target: &str) -> bool {
    let target = target.to_string();
    ask(async move {
        let Some(keyring) = open().await? else { return Ok(false) };
        let items = keyring.search_items(&attributes(&target)).await?;
        for item in &items {
            item.delete(None).await?;
        }
        Ok(!items.is_empty())
    })
    .unwrap_or(false)
}

/// What an item is found by.
fn attributes(target: &str) -> HashMap<&'static str, String> {
    HashMap::from([("application", "rusty-explorer".to_string()), ("target", target.to_string())])
}

/// The user's keyring, when it is there and open. (Not oo7's `default_collection` or `unlock`: the first makes a keyring where there
/// is none, and both ask the user with a window.)
async fn open() -> Result<Option<Collection>, Error> {
    let Some(keyring) = Service::new().await?.with_alias("default").await? else {
        log::info!("credentials: there is no keyring");
        return Ok(None);
    };
    if keyring.is_locked().await? {
        log::info!("credentials: the keyring is locked");
        return Ok(None);
    }
    Ok(Some(keyring))
}

fn ask<T: Send + 'static>(question: impl Future<Output = Result<T, Error>> + Send + 'static) -> Option<T> {
    match in_time(&SILENT, WAIT, question)? {
        Ok(t) => Some(t),
        Err(e) => {
            log::info!("credentials: {e}");
            None
        }
    }
}

/// The answer to `question`, unless it takes longer than `wait` or the last one did a short time ago. One that is given up ends by
/// itself, on its own thread.
fn in_time<T: Send + 'static>(silent: &Mutex<Option<Instant>>, wait: Duration, question: impl Future<Output = T> + Send + 'static) -> Option<T> {
    let mut silent = silent.lock().unwrap_or_else(|e| e.into_inner());
    if silent.is_some_and(|at| at.elapsed() < LEAVE_ALONE) {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("rf-keyring".into())
        .spawn(move || {
            let _ = tx.send(block_on(question));
        })
        .ok()?;
    let got = rx.recv_timeout(wait);
    *silent = matches!(got, Err(std::sync::mpsc::RecvTimeoutError::Timeout)).then(Instant::now);
    if silent.is_some() {
        log::warn!("credentials: the keyring does not answer");
    }
    got.ok()
}

struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Runs `f` on this thread. (The bus connection has threads of its own that wake it.)
pub(crate) fn block_on<T>(f: impl Future<Output = T>) -> T {
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut f = pin!(f);
    loop {
        match f.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(t) => return t,
            Poll::Pending => std::thread::park(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_does_not_come_is_waited_for_once() {
        let silent = Mutex::new(None);
        assert_eq!(in_time(&silent, WAIT, async { 1 }), Some(1));
        let began = Instant::now();
        assert_eq!(in_time(&silent, Duration::from_millis(50), std::future::pending::<u32>()), None);
        assert!(began.elapsed() >= Duration::from_millis(50));
        assert_eq!(in_time(&silent, WAIT, async { 2 }), None, "left alone for a while");
        *silent.lock().unwrap() = None;
        assert_eq!(in_time(&silent, WAIT, async { 3 }), Some(3));
        assert_eq!(in_time(&silent, WAIT, async { panic!("a test's own") }), None::<()>);
        assert_eq!(in_time(&silent, WAIT, async { 4 }), Some(4), "a failure is not silence");
    }

    #[test]
    fn an_empty_or_too_long_secret_is_not_kept() {
        assert!(!store("rusty-explorer-test", "user", ""));
        assert!(!store("rusty-explorer-test", "user", &"x".repeat(MAX_SECRET + 1)));
    }

    /// Against a real keyring in the state RF_KEYRING_TEST names; "again" comes after "unlocked" and "locked".
    #[test]
    fn live_keyring() {
        let Ok(state) = std::env::var("RF_KEYRING_TEST") else { return };
        let (kept, other) = ("rusty-explorer-test ftp://kept@example.invalid", "rusty-explorer-test ftp://user@example.invalid");
        let began = Instant::now();
        match state.as_str() {
            "unlocked" => {
                assert_eq!(read(other), None);
                assert!(store(other, "user", "pässwörd:@/x") && store(kept, "kept", "stays"));
                assert_eq!(read(other).as_deref(), Some("pässwörd:@/x"), "any text, as it was given");
                assert!(store(other, "user", "another"));
                assert_eq!(read(other).as_deref(), Some("another"));
                assert!(delete(other));
                assert_eq!(read(other), None, "replaced, not added");
                assert!(!delete(other));
            }
            "again" => {
                assert_eq!(read(kept).as_deref(), Some("stays"));
                assert!(delete(kept));
            }
            _ => {
                assert_eq!(read(kept), None);
                assert!(!store(kept, "kept", "new") && !delete(kept));
                assert!(began.elapsed() < WAIT + Duration::from_secs(1), "took {:?}", began.elapsed());
            }
        }
        eprintln!("{state}: {:?}", began.elapsed());
    }
}
