//! The "shell thread" of rf-win, as plain worker threads. There is no shell and no apartment here, but rf-app's calls are the same:
//! work that must not run on the UI thread goes to a thread of its own, one job after the other, so two copies started in a row keep
//! their order. Drags and previews have their own threads for rf-win's reasons: neither waits behind a slow job.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel, sync_channel};

/// The owner window a job gets. Linux has no window to hand over: always 0, "no owner", for the functions that take one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HWND(pub isize);

type Job = Box<dyn FnOnce(HWND) + Send>;

thread_local! {
    /// Set on the shell thread itself, so a [`call`] made from a job running there runs in place instead of waiting for itself.
    static ON_SHELL_THREAD: Cell<bool> = const { Cell::new(false) };
}

static THREAD: OnceLock<Sender<Job>> = OnceLock::new();
static DRAG_THREAD: OnceLock<Sender<Job>> = OnceLock::new();
static PREVIEW_THREAD: OnceLock<Sender<Job>> = OnceLock::new();

fn start(name: &str, shell_thread: bool) -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            ON_SHELL_THREAD.with(|c| c.set(shell_thread));
            for job in rx {
                // (a job that panics is lost alone: the thread serves the whole program, and the panic hook has logged it)
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(HWND::default())));
            }
        })
        .expect("spawn shell thread");
    tx
}

/// Runs `f` on the shell thread.
pub fn run(f: impl FnOnce(HWND) + Send + 'static) {
    let _ = THREAD.get_or_init(|| start("rf-shell", true)).send(Box::new(f));
}

/// Runs `f` on the drag thread.
pub fn run_drag(f: impl FnOnce(HWND) + Send + 'static) {
    let _ = DRAG_THREAD.get_or_init(|| start("rf-drag", false)).send(Box::new(f));
}

/// Runs `f` on the preview thread.
pub fn run_preview(f: impl FnOnce(HWND) + Send + 'static) {
    let _ = PREVIEW_THREAD.get_or_init(|| start("rf-preview", false)).send(Box::new(f));
}

/// Runs `f` on the shell thread and waits for its answer, at most `limit`. `None` when it did not finish in that time (the job still
/// runs to its end there; its answer is dropped).
pub fn call<R: Send + 'static>(limit: std::time::Duration, f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    if ON_SHELL_THREAD.with(|c| c.get()) {
        return Some(f());
    }
    let (tx, rx) = sync_channel(1);
    run(move |_| {
        let _ = tx.send(f());
    });
    rx.recv_timeout(limit).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const LONG: Duration = Duration::from_secs(30);

    #[test]
    fn jobs_keep_their_order_and_outlive_one_that_panics() {
        let (tx, rx) = channel();
        for i in 0..50 {
            let tx = tx.clone();
            run(move |_| {
                if i == 10 {
                    panic!("job {i} of the test");
                }
                let _ = tx.send(i);
            });
        }
        drop(tx);
        let want: Vec<i32> = (0..50).filter(|i| *i != 10).collect();
        assert_eq!(rx.into_iter().collect::<Vec<_>>(), want);
        assert_eq!(call(LONG, || 7), Some(7), "the thread is still there");
    }

    #[test]
    fn a_call_from_the_shell_thread_does_not_wait_for_itself() {
        assert_eq!(call(LONG, || call(LONG, || 1)), Some(Some(1)));
    }
}
