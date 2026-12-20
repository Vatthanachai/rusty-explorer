//! What a hand-over ([`crate::handover`]) asks of Linux: the lock that says who is first, and a socket to talk over, both
//! [`crate::single_instance`]'s. Every copy here speaks both ways: there is no older kind.

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;

use crate::single_instance::{self as single, InstanceGuard, Lock};

/// One end of a conversation; closed when dropped.
pub(crate) struct Conn(UnixStream);

impl Conn {
    /// Writes; false when the other side is gone.
    pub fn say(&self, text: &str) -> bool {
        (&self.0).write_all(text.as_bytes()).is_ok()
    }

    /// Waits for something to read. 0: the other side is done.
    pub fn read(&self, buf: &mut [u8]) -> usize {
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

    /// Windows' right to take the foreground. A Wayland compositor wants an activation token instead, which is not passed on yet.
    pub fn grant_foreground(&self) -> bool {
        false
    }
}

/// Serves the socket, each client handed to `on_client`. Returns only when the socket cannot be made.
pub(crate) fn listen(socket: &str, on_client: impl Fn(Conn)) {
    single::listen(socket, |s| on_client(Conn(s)));
}

/// Opens the first instance's socket, and whether it can answer. `None`: nobody listens.
pub(crate) fn connect(socket: &str) -> Option<(Conn, bool)> {
    Some((Conn(single::connect(socket)?), true))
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
