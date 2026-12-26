//! FTP's connection on Windows: WinINet (built into Windows: no extra dependency, uses the system proxy settings). What is done with
//! it is `ftp`. Blocking.

use std::path::Path;

use rf_core::Entry;
use windows::Win32::Networking::WinInet::{
    FTP_TRANSFER_TYPE_BINARY, FtpCreateDirectoryW, FtpDeleteFileW, FtpFindFirstFileW, FtpGetFileW, FtpPutFileW, FtpRemoveDirectoryW,
    FtpRenameFileW, INTERNET_FLAG_NO_CACHE_WRITE, INTERNET_FLAG_PASSIVE, INTERNET_FLAG_RELOAD, INTERNET_OPEN_TYPE_PRECONFIG,
    INTERNET_SERVICE_FTP, InternetCloseHandle, InternetConnectW, InternetFindNextFileW, InternetOpenW,
};
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::core::PCWSTR;

use crate::ftp::FtpUrl;
use crate::wide::wide;

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = InternetCloseHandle(self.0);
            }
        }
    }
}

/// WinINet codes live in wininet.dll's message table, which `io::Error` cannot format.
fn wininet_message(code: i32) -> Option<&'static str> {
    Some(match code {
        12002 => crate::tr::tr("timed out"),
        12007 => crate::tr::tr("server name not resolved"),
        12013 => crate::tr::tr("wrong user name"),
        12014 => crate::tr::tr("wrong password"),
        12015 => crate::tr::tr("could not log in"),
        12029 => crate::tr::tr("couldn't connect to the server"),
        12030 => crate::tr::tr("the connection was lost"),
        12031 => crate::tr::tr("the server reset the connection"),
        12003 => crate::tr::tr("the server refused the request"),
        12111 => crate::tr::tr("the FTP session was cancelled"),
        _ => return None,
    })
}

fn describe(e: std::io::Error) -> String {
    match e.raw_os_error().and_then(wininet_message) {
        Some(m) => m.to_string(),
        None => e.to_string(),
    }
}

fn last_err(what: &str) -> std::io::Error {
    let e = std::io::Error::last_os_error();
    std::io::Error::new(e.kind(), format!("{what}: {}", describe(e)))
}

/// Why a call failed, for the text after the step's name.
fn reason(e: windows::core::Error) -> String {
    describe(std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
}

pub(crate) struct Conn {
    // (fields are dropped in this order: the session must outlive the connection)
    conn: Handle,
    _session: Handle,
}

impl Conn {
    pub(crate) fn open(u: &FtpUrl) -> std::io::Result<Conn> {
        let agent = wide("rusty-explorer");
        let session = Handle(unsafe { InternetOpenW(PCWSTR(agent.as_ptr()), INTERNET_OPEN_TYPE_PRECONFIG.0, PCWSTR::null(), PCWSTR::null(), 0) });
        if session.0.is_null() {
            return Err(last_err("InternetOpen"));
        }
        let host = wide(&u.host);
        let user = u.user.as_deref().map(wide);
        let pass = u.pass.as_deref().map(wide);
        let p = |w: &Option<Vec<u16>>| w.as_ref().map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
        let conn = Handle(unsafe {
            InternetConnectW(session.0, PCWSTR(host.as_ptr()), u.port, p(&user), p(&pass), INTERNET_SERVICE_FTP, INTERNET_FLAG_PASSIVE, None)
        });
        if conn.0.is_null() {
            return Err(last_err(crate::tr::tr("FTP connection")));
        }
        Ok(Conn { conn, _session: session })
    }

    pub(crate) fn list(&mut self, path: &str) -> std::io::Result<Vec<Entry>> {
        let pattern = wide(if path == "/" { "/*".to_string() } else { format!("{path}/*") });
        let mut data = WIN32_FIND_DATAW::default();
        let find = Handle(unsafe {
            FtpFindFirstFileW(self.conn.0, PCWSTR(pattern.as_ptr()), Some(&mut data), INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE, None)
        });
        let mut out = Vec::new();
        if find.0.is_null() {
            let e = std::io::Error::last_os_error();
            // ERROR_NO_MORE_FILES (18): empty directory
            if e.raw_os_error() == Some(18) {
                return Ok(out);
            }
            return Err(std::io::Error::new(e.kind(), crate::tr::tr("FTP listing: {error}").replace("{error}", &describe(e))));
        }
        loop {
            if let Some(e) = crate::listing::to_entry(&data) {
                out.push(e);
            }
            if unsafe { InternetFindNextFileW(find.0, &mut data as *mut _ as *mut _) }.is_err() {
                break;
            }
        }
        Ok(out)
    }

    pub(crate) fn delete_file(&mut self, path: &str) -> Result<(), String> {
        let w = wide(path);
        unsafe { FtpDeleteFileW(self.conn.0, PCWSTR(w.as_ptr())) }.map_err(reason)
    }

    /// Whether `path`, listed as a directory, was a link and is gone now. (WinINet's listing is not asked twice: as ever here.)
    pub(crate) fn remove_link(&mut self, _path: &str) -> bool {
        false
    }

    pub(crate) fn remove_dir(&mut self, path: &str) -> Result<(), String> {
        let w = wide(path);
        unsafe { FtpRemoveDirectoryW(self.conn.0, PCWSTR(w.as_ptr())) }.map_err(reason)
    }

    pub(crate) fn make_dir(&mut self, path: &str) -> Result<(), String> {
        let w = wide(path);
        unsafe { FtpCreateDirectoryW(self.conn.0, PCWSTR(w.as_ptr())) }.map_err(reason)
    }

    pub(crate) fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        let (from, to) = (wide(from), wide(to));
        unsafe { FtpRenameFileW(self.conn.0, PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr())) }.map_err(reason)
    }

    /// The server's file `remote` as `local`, replacing what is there.
    pub(crate) fn get(&mut self, remote: &str, local: &Path) -> Result<(), String> {
        let (remote, local) = (wide(remote), wide(local));
        unsafe { FtpGetFileW(self.conn.0, PCWSTR(remote.as_ptr()), PCWSTR(local.as_ptr()), false, 0, FTP_TRANSFER_TYPE_BINARY.0 | INTERNET_FLAG_RELOAD, None) }
            .map_err(reason)
    }

    pub(crate) fn put(&mut self, local: &Path, remote: &str) -> Result<(), String> {
        let (local, remote) = (wide(local), wide(remote));
        unsafe { FtpPutFileW(self.conn.0, PCWSTR(local.as_ptr()), PCWSTR(remote.as_ptr()), FTP_TRANSFER_TYPE_BINARY, None) }.map_err(reason)
    }
}
