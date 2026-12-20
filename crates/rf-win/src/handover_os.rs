//! What a hand-over ([`crate::handover`]) asks of Windows: the mutex that says who is first, and the two-way named pipe. Linux has its
//! own file of this name in rf-linux.

use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{HRESULT, PCWSTR};

use crate::single_instance::InstanceGuard;
use crate::wide::wide;

/// One end of a conversation; closed when dropped (not `DisconnectNamedPipe`: that throws away what the client has not read yet).
pub(crate) struct Conn(HANDLE);

// SAFETY: a pipe's handle may be used and closed on any thread
unsafe impl Send for Conn {}

impl Drop for Conn {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Conn {
    /// Writes; false when the other side is gone.
    pub fn say(&self, text: &str) -> bool {
        unsafe { WriteFile(self.0, Some(text.as_bytes()), None, None) }.is_ok()
    }

    /// Waits for something to read. 0: the other side is done.
    pub fn read(&self, buf: &mut [u8]) -> usize {
        let mut n = 0u32;
        if unsafe { ReadFile(self.0, Some(buf), Some(&mut n), None) }.is_err() { 0 } else { n as usize }
    }

    /// Adds everything that can be read now to `into`, without waiting. False when the pipe is closed and nothing is left.
    pub fn read_now(&self, into: &mut Vec<u8>) -> bool {
        loop {
            let mut avail = 0u32;
            match unsafe { PeekNamedPipe(self.0, None, 0, None, Some(&mut avail), None) } {
                Ok(()) if avail > 0 => {
                    let mut buf = vec![0u8; avail as usize];
                    match self.read(&mut buf) {
                        0 => return false,
                        n => into.extend_from_slice(&buf[..n]),
                    }
                }
                Ok(()) => return true,
                Err(_) => return false,
            }
        }
    }

    /// Lets the first instance (the server of the pipe) take the foreground. This process was started by whoever is in front (Explorer,
    /// the taskbar) and so may pass the right on; the first instance was not, and without it Windows refuses its `SetForegroundWindow`
    /// and the folder opens behind the other windows with a flashing taskbar button. Granted before the write, so that it is there
    /// when the first instance acts. When Windows refuses the grant (this process has no right to pass either) nothing else can be
    /// done from here; the trace says so.
    pub fn grant_foreground(&self) -> bool {
        use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
        use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
        let mut pid = 0u32;
        unsafe { GetNamedPipeServerProcessId(self.0, &mut pid) }.is_ok() && pid != 0 && unsafe { AllowSetForegroundWindow(pid) }.is_ok()
    }
}

/// Serves the pipe, each client handed to `on_client`. Returns only when the pipe cannot be made.
pub(crate) fn listen(pipe_name: &str, on_client: impl Fn(Conn)) {
    let w = wide(pipe_name);
    let mut refused = 0u32;
    loop {
        let pipe = unsafe {
            CreateNamedPipeW(
                PCWSTR(w.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                4096,
                64 * 1024,
                0,
                None,
            )
        };
        if pipe.is_invalid() {
            // an instance of the same name made by an older copy that is still going down has another mode, and Windows refuses a
            // second kind of instance: look again for a few seconds before giving up
            refused += 1;
            if refused > 60 {
                log::warn!("single instance pipe failed");
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        refused = 0;
        unsafe {
            let _ = ConnectNamedPipe(pipe, None);
        }
        on_client(Conn(pipe));
    }
}

/// Opens the first instance's pipe, and whether it can answer. `None`: no pipe to talk to (not up yet, gone, or all instances busy).
pub(crate) fn connect(pipe_name: &str) -> Option<(Conn, bool)> {
    let w = wide(pipe_name);
    let open = |access: u32| unsafe {
        CreateFileW(PCWSTR(w.as_ptr()), access, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).map_err(|e| e.code())
    };
    // asked to read too: a pipe of the old kind refuses that, and then it is written to as before
    match open(GENERIC_READ.0 | GENERIC_WRITE.0) {
        Ok(h) => Some((Conn(h), true)),
        Err(e) if e == HRESULT::from_win32(ERROR_ACCESS_DENIED.0) => open(GENERIC_WRITE.0).ok().map(|h| (Conn(h), false)),
        Err(_) => None,
    }
}

pub(crate) enum Taken {
    /// The mutex did not exist: we made it, and so we are the first instance.
    Fresh(InstanceGuard),
    Exists,
    Error,
}

/// Tries to be the first instance. A handle to an existing mutex is closed again at once: a waiting second launch must not be the
/// one that keeps the mutex alive after the first instance has gone.
pub(crate) fn take(mutex_name: &str) -> Taken {
    let w = wide(mutex_name);
    unsafe {
        let h = CreateMutexW(None, false, PCWSTR(w.as_ptr()));
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        match h {
            Ok(h) if !exists => Taken::Fresh(InstanceGuard(h)),
            Ok(h) => {
                let _ = CloseHandle(h);
                Taken::Exists
            }
            Err(_) => Taken::Error,
        }
    }
}

/// The guard of a process that runs without being the first: a handle to the same mutex.
pub(crate) fn beside(mutex_name: &str) -> InstanceGuard {
    let w = wide(mutex_name);
    InstanceGuard(unsafe { CreateMutexW(None, false, PCWSTR(w.as_ptr())) }.unwrap_or_default())
}

/// The guard of a process that could not even ask.
pub(crate) fn no_guard() -> InstanceGuard {
    InstanceGuard(HANDLE::default())
}
