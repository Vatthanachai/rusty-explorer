//! What a hand-over ([`crate::handover`]) asks of Linux: the lock that says who is first, and a socket to talk over, both
//! [`crate::single_instance`]'s. Every copy here speaks both ways: there is no older kind.

use std::cell::Cell;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;

use crate::activation;
use crate::single_instance::{self as single, InstanceGuard, Lock};

/// Stands before and after an activation token, which comes ahead of the request. No request begins with it.
const MARK: u8 = 1;

/// One end of a conversation; closed when dropped.
pub(crate) struct Conn(
    UnixStream,
    /// Something was read already: a token only comes first.
    Cell<bool>,
);

impl Conn {
    /// Writes; false when the other side is gone.
    pub fn say(&self, text: &str) -> bool {
        (&self.0).write_all(text.as_bytes()).is_ok()
    }

    /// Waits for something to read. 0: the other side is done. An activation token ahead of it goes to the app's window.
    pub fn read(&self, buf: &mut [u8]) -> usize {
        let mut n = self.read_some(buf);
        if self.1.replace(true) || n == 0 || buf[0] != MARK {
            return n;
        }
        let mut token = Vec::new();
        let mut from = 1;
        loop {
            if let Some(end) = buf[from..n].iter().position(|&b| b == MARK) {
                token.extend_from_slice(&buf[from..from + end]);
                if let Ok(token) = std::str::from_utf8(&token) {
                    activation::received(token);
                }
                let rest = from + end + 1;
                buf.copy_within(rest..n, 0);
                return if rest < n { n - rest } else { self.read_some(buf) };
            }
            token.extend_from_slice(&buf[from..n]);
            // (no token is that long: whoever this is, it has no request for us)
            if token.len() > activation::LONGEST {
                return 0;
            }
            n = self.read_some(buf);
            if n == 0 {
                return 0;
            }
            from = 0;
        }
    }

    fn read_some(&self, buf: &mut [u8]) -> usize {
        loop {
            match (&self.0).read(buf) {
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                r => return r.unwrap_or(0),
            }
        }
    }

    /// Adds everything that can be read now to `into`, without waiting. False when the socket is closed and nothing is left.
    pub fn read_now(&self, into: &mut Vec<u8>) -> bool {
        if self.0.set_nonblocking(true).is_err() {
            return false;
        }
        let mut buf = [0u8; 4096];
        loop {
            match (&self.0).read(&mut buf) {
                Ok(0) => return false,
                Ok(n) => into.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return e.kind() == ErrorKind::WouldBlock,
            }
        }
    }

    /// Windows' right to take the foreground. A Wayland compositor wants an activation token instead: the one this launch came with
    /// goes ahead of the request.
    pub fn grant_foreground(&self) -> bool {
        activation::of_this_launch().is_some_and(|token| self.say(&marked(&token)))
    }
}

fn marked(token: &str) -> String {
    let mark = char::from(MARK);
    format!("{mark}{token}{mark}")
}

/// Serves the socket, each client handed to `on_client`. Returns only when the socket cannot be made.
pub(crate) fn listen(socket: &str, on_client: impl Fn(Conn)) {
    single::listen(socket, |s| on_client(Conn(s, Cell::new(false))));
}

/// Opens the first instance's socket, and whether it can answer. `None`: nobody listens.
pub(crate) fn connect(socket: &str) -> Option<(Conn, bool)> {
    Some((Conn(single::connect(socket)?, Cell::new(false)), true))
}

pub(crate) enum Taken {
    /// Nobody held the lock: we do now, and so we are the first instance.
    Fresh(InstanceGuard),
    Exists,
    Error,
}

pub(crate) fn take(lock: &str) -> Taken {
    match single::lock(lock) {
        Lock::Ours(f) => Taken::Fresh(InstanceGuard(Some(f))),
        Lock::Held => Taken::Exists,
        Lock::Error => Taken::Error,
    }
}

/// The guard of a process that runs without being the first: it holds nothing.
pub(crate) fn beside(_lock: &str) -> InstanceGuard {
    InstanceGuard(None)
}

pub(crate) fn no_guard() -> InstanceGuard {
    InstanceGuard(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a first instance reads of `pieces`, each sent once the one before was taken.
    fn read(pieces: &[&[u8]]) -> Vec<u8> {
        let (a, b) = UnixStream::pair().unwrap();
        let pieces: Vec<Vec<u8>> = pieces.iter().map(|p| p.to_vec()).collect();
        let sender = std::thread::spawn(move || {
            for p in pieces {
                // (the reader may have given up)
                let _ = (&a).write_all(&p);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        });
        let conn = Conn(b, Cell::new(false));
        let (mut all, mut buf) = (Vec::new(), [0u8; 64]);
        loop {
            match conn.read(&mut buf) {
                0 => break,
                n => all.extend_from_slice(&buf[..n]),
            }
        }
        drop(conn);
        sender.join().unwrap();
        all
    }

    #[test]
    fn a_token_ahead_of_a_request_is_no_part_of_it() {
        let long = marked(&"t".repeat(300));
        assert_eq!(read(&[b"/home/a\n"]), b"/home/a\n");
        assert_eq!(read(&[format!("{}/home/a\n", marked("token")).as_bytes()]), b"/home/a\n");
        assert_eq!(read(&[marked("token").as_bytes(), b"/home/a\n"]), b"/home/a\n");
        assert_eq!(read(&[&long.as_bytes()[..100], &long.as_bytes()[100..], b"/home/a\n"]), b"/home/a\n");
        // (only the first thing is one)
        assert_eq!(read(&[b"/home/", b"\x01a\n"]), b"/home/\x01a\n");
    }

    #[test]
    fn a_broken_token_ends_it() {
        assert_eq!(read(&[b"\x01cut"]), b"");
        assert_eq!(read(&[&[MARK], &vec![b'x'; 100_000]]), b"");
        assert_eq!(read(&[b"\x01\xff\x01/a\n"]), b"/a\n");
    }
}
