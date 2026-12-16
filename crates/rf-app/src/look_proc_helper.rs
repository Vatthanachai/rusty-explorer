//! The helper process of Windows' own file readers: `rusty-explorer.exe --look-helper` (the file manager's side and the protocol are
//! in `look_proc`). It runs the reader a request names on the file it names and answers with the pixels.
//!
//! WHY ITS OWN PROCESS. Windows' PDF engine (and, as the later tasks of docs/look-helper-progress.th.md move them, WIC and DirectWrite)
//! is not our code: whatever a damaged file makes it do, an access violation included, ends only this process, and the file manager
//! shows the shell's picture for that file.
//!
//! WHAT IT CAN DO. Only what its parent asks on stdin, one request after another: read the named file (read only), answer on stdout.
//! It writes no file, opens no window, makes no connection, and logs nothing (stdout is the protocol). Nobody else can talk to it: its
//! stdin and stdout are the anonymous pipes of the process that started it. It still looks at what it is asked: an absolute path of a
//! file (not a device or a pipe) of the kind the op reads, and a size within limits.
//!
//! LIFETIME. It ends when stdin closes or holds a request it cannot read (the reading thread ends the process even while a reader
//! hangs), and after `IDLE_EXIT` with no request.

use std::io::Write;
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use rf_win::thumbs::Bgra;

use crate::look_proc::{Op, Request};

pub const ARG: &str = "--look-helper";

/// With no request for this long the helper ends by itself (the file manager closes an idle one sooner; this is for the case it cannot).
const IDLE_EXIT: Duration = Duration::from_secs(5 * 60);

pub fn is_arg(first: Option<&str>) -> bool {
    first == Some(ARG)
}

/// Runs the helper; the exit code of the process.
pub fn run() -> i32 {
    lower_priority();
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::Builder::new().name("rf-look-helper-in".into()).spawn(move || {
        let mut stdin = std::io::BufReader::new(std::io::stdin());
        loop {
            match crate::look_proc::read_request(&mut stdin) {
                Ok(Some(req)) => {
                    if tx.send(req).is_err() {
                        return;
                    }
                }
                // the parent is gone (or sent what is no request): end now, also when a reader is hanging
                Ok(None) => std::process::exit(0),
                Err(_) => std::process::exit(1),
            }
        }
    });
    if reader.is_err() {
        return 1;
    }
    let mut out = std::io::stdout().lock();
    loop {
        let req = match rx.recv_timeout(IDLE_EXIT) {
            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => return 0,
        };
        test_failure();
        let pic = if allowed(&req) { rf_win::panic_net::catch_unwind(std::panic::AssertUnwindSafe(|| answer(&req))).unwrap_or(None) } else { None };
        if crate::look_proc::write_reply(&mut out, pic.as_ref()).is_err() || out.flush().is_err() {
            return 1;
        }
    }
}

/// What the helper agrees to open: a file (not a device name or a pipe) given by a full path, of the kind the op reads.
fn allowed(req: &Request) -> bool {
    let path = &req.path;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    let kind = match req.op {
        Op::PdfThumbnail => ext == "ai" || ext == "pdf",
    };
    kind && path.is_absolute()
        && !path.to_string_lossy().starts_with(r"\\.\")
        && !path.to_string_lossy().starts_with(r"\\?\GLOBALROOT")
        && std::fs::metadata(path).is_ok_and(|m| m.is_file())
}

/// Runs the op's reader on the file.
fn answer(req: &Request) -> Option<Bgra> {
    match req.op {
        Op::PdfThumbnail => pdf_thumbnail(&req.path, req.size.clamp(16, 1024)),
    }
}

fn pdf_thumbnail(path: &Path, size: u32) -> Option<Bgra> {
    let pic = rf_win::thumbs::pdf_first_page(path, size)?;
    // (what the protocol cannot carry is no picture, not a broken answer)
    let ok = pic.width > 0
        && pic.height > 0
        && pic.width <= crate::look_proc::MAX_SIDE
        && pic.height <= crate::look_proc::MAX_SIDE
        && pic.data.len() == pic.width as usize * pic.height as usize * 4;
    ok.then_some(pic)
}

/// For trying the file manager's side on a real window (docs/look-helper-progress.th.md, T1): in a debug build only,
/// `RUSTY_EXPLORER_LOOK_HELPER_TEST` = `crash` makes the helper end as a crashed reader would on every request (a write through a null
/// pointer: an access violation, which no `catch_unwind` holds), and `hang` makes it stop answering. Nothing in a release build.
fn test_failure() {
    #[cfg(debug_assertions)]
    match std::env::var("RUSTY_EXPLORER_LOOK_HELPER_TEST").as_deref() {
        // SAFETY: none, on purpose: this is the crash the helper process exists to contain
        Ok("crash") => unsafe { std::ptr::null_mut::<u8>().write_volatile(1) },
        Ok("hang") => std::thread::sleep(Duration::from_secs(3600)),
        _ => {}
    }
}

/// This process's CPU priority below normal: the helper's work gives way to the file manager's window and to other programs, as the
/// video thumbnail helper's does (`video_thumb_helper`). Nothing happens when Windows refuses.
fn lower_priority() {
    use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, SetPriorityClass};
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn req(path: PathBuf) -> Request {
        Request { op: Op::PdfThumbnail, path, size: 256 }
    }

    /// The helper opens full paths of real files of the op's kind only.
    #[test]
    fn the_helper_refuses_what_is_not_a_file_of_the_kind_asked_for() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("a.ai");
        std::fs::write(&ok, b"%PDF-").unwrap();
        std::fs::create_dir_all(dir.join("folder.ai")).unwrap();
        assert!(allowed(&req(ok)));
        assert!(!allowed(&req(dir.join("folder.ai"))), "a folder");
        assert!(!allowed(&req(dir.join("missing.ai"))));
        assert!(!allowed(&req(PathBuf::from("a.ai"))), "not a full path");
        assert!(!allowed(&req(PathBuf::from(r"\\.\pipe\x.ai"))));
        assert!(!allowed(&req(PathBuf::from(r"C:\Windows\notepad.exe"))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that is no PDF, a cut one and a missing one give nothing and never a panic.
    #[test]
    fn a_file_that_is_no_pdf_gives_none() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("broken.ai");
        std::fs::write(&p, b"%PDF-1.4 this is not a drawing").unwrap();
        assert!(answer(&req(p)).is_none());
        let cut = dir.join("cut.ai");
        std::fs::write(&cut, b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n").unwrap();
        assert!(answer(&req(cut)).is_none());
        assert!(answer(&req(dir.join("missing.ai"))).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
