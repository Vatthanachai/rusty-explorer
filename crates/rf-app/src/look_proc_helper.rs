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
//! STATE. One open PDF at most (`PdfOpen`, for the viewer that started this helper as its own: see `look_proc::Session`); the ops on
//! pages are about that document, and a new `PdfOpen` closes the one before.
//!
//! LIFETIME. It ends when stdin closes or holds a request it cannot read (the reading thread ends the process even while a reader
//! hangs), and after `IDLE_EXIT` with no request.

use std::io::Write;
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use rf_win::thumbs::Bgra;

use crate::look_proc::{MAX_PAGE_SIZES, Op, PdfFailure, Reply, Request};
use rf_win::look::pdf::{Pdf, PdfError};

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
    let mut doc: Option<Pdf> = None;
    loop {
        let req = match rx.recv_timeout(IDLE_EXIT) {
            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => return 0,
        };
        test_failure();
        let reply = if allowed(&req) { rf_win::panic_net::catch_unwind(std::panic::AssertUnwindSafe(|| answer(&req, &mut doc))).unwrap_or(Reply::Nothing) } else { Reply::Nothing };
        if crate::look_proc::write_reply(&mut out, &reply).is_err() || out.flush().is_err() {
            return 1;
        }
    }
}

/// What the helper agrees to open: a file (not a device name or a pipe) given by a full path, of the kind the op reads. An op on
/// the open document names no file.
fn allowed(req: &Request) -> bool {
    if !req.op.names_a_file() {
        return true;
    }
    let path = &req.path;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    let kind = match req.op {
        Op::PdfThumbnail => ext == "ai" || ext == "pdf",
        // (the viewer takes a file by its first bytes too, so a PDF of any name)
        Op::PdfOpen => ext == "pdf" || starts_as_pdf(path),
        Op::Picture => rf_win::pane_picture::handles(path),
        // (WIC tells the kind by the file's content, and any file the viewer could not read otherwise is offered to it)
        Op::WicFrame => true,
        Op::FontProbe => crate::look::viewers::font::handles_ext(&ext),
        Op::ShellThumbnail => rf_win::inproc_thumbs::made_here(path),
        Op::ShellIcon => rf_win::inproc_thumbs::icon_by_others(path),
        Op::PdfSizes | Op::PdfRender => false,
    };
    kind && path.is_absolute()
        && !path.to_string_lossy().starts_with(r"\\.\")
        && !path.to_string_lossy().starts_with(r"\\?\GLOBALROOT")
        && std::fs::metadata(path).is_ok_and(|m| m.is_file())
}

/// Whether the file's first bytes are a PDF's.
fn starts_as_pdf(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 5];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"%PDF-"
}

/// Runs the op's reader; `doc` is the PDF this helper has open.
fn answer(req: &Request, doc: &mut Option<Pdf>) -> Reply {
    match req.op {
        Op::PdfThumbnail => picture(rf_win::thumbs::pdf_first_page(&req.path, req.a.clamp(16, 1024))),
        Op::PdfOpen => {
            // (the one before is closed first: one document at a time)
            *doc = None;
            match Pdf::open(&req.path, None) {
                Ok(pdf) => {
                    let count = pdf.page_count();
                    let (w, h) = if count > 0 { pdf.page_size(0).unwrap_or((0.0, 0.0)) } else { (0.0, 0.0) };
                    *doc = Some(pdf);
                    Reply::Numbers(vec![count, w.to_bits(), h.to_bits()])
                }
                Err(e) => Reply::Failed(match e.downcast_ref::<PdfError>() {
                    Some(PdfError::Password) => PdfFailure::Password as u8,
                    _ => PdfFailure::Unreadable as u8,
                }),
            }
        }
        Op::PdfSizes => {
            let Some(pdf) = doc.as_ref() else { return Reply::Nothing };
            let count = pdf.page_count();
            let to = req.a.saturating_add(req.b.min(MAX_PAGE_SIZES)).min(count);
            let mut v = Vec::new();
            for i in req.a.min(to)..to {
                let (w, h) = pdf.page_size(i).unwrap_or((0.0, 0.0));
                v.push(w.to_bits());
                v.push(h.to_bits());
            }
            Reply::Numbers(v)
        }
        Op::PdfRender => {
            let Some(pdf) = doc.as_ref() else { return Reply::Nothing };
            if req.a >= pdf.page_count() {
                return Reply::Nothing;
            }
            picture(pdf.render(req.a, page_width(req.b)).ok())
        }
        Op::Picture => picture(rf_win::pane_picture::decode(&req.path, req.a.clamp(16, crate::look_proc::MAX_PICTURE_SIDE)).ok()),
        Op::FontProbe => match crate::look::viewers::read_whole(&req.path) {
            Ok(data) => match rf_win::font_probe::probe(&data, crate::look::viewers::font::SAMPLES, &crate::look::viewers::font::probe_sizes()) {
                Ok(faces) => {
                    let h = crate::look_proc::content_hash(&data);
                    Reply::Numbers(vec![faces, h as u32, (h >> 32) as u32])
                }
                Err(_) => Reply::Nothing,
            },
            Err(_) => Reply::Nothing,
        },
        Op::ShellThumbnail => picture(rf_win::thumbs::shell_thumbnail_here(&req.path, req.a.clamp(16, 1024))),
        Op::ShellIcon => picture(rf_win::thumbs::shell_icon_here(&req.path, req.a.clamp(16, 256))),
        Op::WicFrame => match rf_win::look::decode::wic_here(&req.path, req.a.clamp(1, rf_win::look::decode::WIC_READER_MAX_SIDE)) {
            Ok(d) => sized(d.width, d.height, d.frames.into_iter().next().map(|(p, _)| p)),
            Err(_) => Reply::Nothing,
        },
    }
}

/// The width a page is drawn at: the one asked for, within what the engine draws.
fn page_width(asked: u32) -> u32 {
    asked.clamp(16, rf_win::look::pdf::MAX_WIDTH)
}

/// A picture with the file's own size as an answer; nothing when the protocol cannot carry it.
fn sized(width: u32, height: u32, pic: Option<Bgra>) -> Reply {
    match picture(pic) {
        Reply::Picture(p) if width >= p.width && height >= p.height => Reply::Sized(width, height, p),
        _ => Reply::Nothing,
    }
}

/// A picture as an answer; what the protocol cannot carry is no picture, not a broken answer.
fn picture(pic: Option<Bgra>) -> Reply {
    match pic {
        Some(p) if crate::look_proc::picture_fits(p.width, p.height) && p.data.len() as u64 == p.width as u64 * p.height as u64 * 4 => Reply::Picture(p),
        _ => Reply::Nothing,
    }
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
#[cfg(not(windows))]
fn lower_priority() {
    rf_win::os_ext::lower_priority();
}

#[cfg(windows)]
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
        Request { op: Op::PdfThumbnail, path, a: 256, b: 0 }
    }

    fn op(op: Op, a: u32, b: u32) -> Request {
        Request { op, path: PathBuf::new(), a, b }
    }

    /// A PDF of `pages` pages, each 200 x 100 pt but the second, which is 100 x 200, with a blue box on each.
    fn pdf(path: &Path, pages: usize) {
        let content = b"0 0 1 rg 20 20 60 60 re f";
        let mut objs: Vec<String> = vec![String::new(), String::new()];
        let mut kids = Vec::new();
        for p in 0..pages {
            objs.push(format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), std::str::from_utf8(content).unwrap()));
            let c = objs.len();
            let mb = if p == 1 { "0 0 100 200" } else { "0 0 200 100" };
            objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [{mb}] /Contents {c} 0 R >>"));
            kids.push(format!("{} 0 R", objs.len()));
        }
        objs[0] = "<< /Type /Catalog /Pages 2 0 R >>".to_string();
        objs[1] = format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", kids.join(" "));
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        std::fs::write(path, out).unwrap();
    }

    fn numbers(r: Reply) -> Vec<u32> {
        match r {
            Reply::Numbers(v) => v,
            other => panic!("{other:?}"),
        }
    }

    fn f(bits: u32) -> f32 {
        f32::from_bits(bits)
    }

    /// The viewer's ops: open, the pages' sizes, a page drawn; and what is asked out of range or before a document is open.
    // (the helper runs Windows' engines)
    #[cfg(windows)]
    #[test]
    fn a_pdf_is_opened_measured_and_drawn() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("three pages.pdf");
        pdf(&p, 3);
        let mut doc = None;
        assert_eq!(answer(&op(Op::PdfRender, 0, 200), &mut doc), Reply::Nothing, "no document open yet");
        assert_eq!(answer(&op(Op::PdfSizes, 0, 3), &mut doc), Reply::Nothing);
        let open = Request { op: Op::PdfOpen, path: p.clone(), a: 0, b: 0 };
        assert!(allowed(&open));
        let v = numbers(answer(&open, &mut doc));
        assert_eq!(v[0], 3);
        // 200 x 100 pt = 266.7 x 133.3 DIP
        assert!((f(v[1]) - 266.7).abs() < 1.0 && (f(v[2]) - 133.3).abs() < 1.0, "{} x {}", f(v[1]), f(v[2]));
        let v = numbers(answer(&op(Op::PdfSizes, 1, 64), &mut doc));
        assert_eq!(v.len(), 4, "pages 2 and 3 only");
        assert!((f(v[0]) - 133.3).abs() < 1.0 && (f(v[1]) - 266.7).abs() < 1.0, "the tall second page");
        assert_eq!(numbers(answer(&op(Op::PdfSizes, 3, 10), &mut doc)), Vec::<u32>::new(), "past the end");
        assert_eq!(numbers(answer(&op(Op::PdfSizes, u32::MAX, u32::MAX), &mut doc)), Vec::<u32>::new());
        // (no page is drawn here: drawing puts the engine on the graphics card, and with it this test process, which holds all of the
        // app's tests, did not end on an Intel card: its last thread spun in the driver's Direct3D DLL at exit, 3 runs in 3, and none
        // in 3 without the drawing. The drawing is tested in rf-win (`look::pdf`), and the helper was tried drawing pages for real.)
        assert_eq!(answer(&op(Op::PdfRender, 3, 300), &mut doc), Reply::Nothing, "no such page");
        // a file that is no PDF: failed, and the document before is closed
        let bad = dir.join("bad.pdf");
        std::fs::write(&bad, b"%PDF-1.4 bozuk").unwrap();
        assert_eq!(answer(&Request { op: Op::PdfOpen, path: bad, a: 0, b: 0 }, &mut doc), Reply::Failed(PdfFailure::Unreadable as u8));
        assert!(doc.is_none());
        assert_eq!(answer(&op(Op::PdfRender, 0, 200), &mut doc), Reply::Nothing);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_page_is_drawn_at_a_width_the_engine_draws() {
        assert_eq!(page_width(300), 300);
        assert_eq!(page_width(0), 16);
        assert_eq!(page_width(u32::MAX), rf_win::look::pdf::MAX_WIDTH);
    }

    /// The viewer opens a PDF by its first bytes too, whatever its name; other files are refused.
    #[test]
    fn a_pdf_of_any_name_is_opened_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let named = dir.join("scan.dat");
        pdf(&named, 1);
        let text = dir.join("notes.txt");
        std::fs::write(&text, b"hello").unwrap();
        let open = |p: &Path| Request { op: Op::PdfOpen, path: p.to_path_buf(), a: 0, b: 0 };
        assert!(allowed(&open(&named)));
        assert!(!allowed(&open(&text)));
        assert!(!allowed(&open(Path::new("a.pdf"))), "not a full path");
        assert!(allowed(&op(Op::PdfRender, 0, 100)), "an op on the open document names no file");
        let _ = std::fs::remove_dir_all(&dir);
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

    /// The preview pane's picture: read at the size asked (never enlarged), a broken one is nothing, other kinds are refused.
    #[test]
    fn a_picture_is_read_at_the_size_asked_and_a_broken_one_gives_nothing() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-pic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("wide photo.PNG");
        image::RgbImage::from_fn(400, 200, |x, _| if x < 200 { image::Rgb([250, 10, 10]) } else { image::Rgb([10, 10, 250]) }).save(&png).unwrap();
        let ask = |p: &Path, size: u32| Request { op: Op::Picture, path: p.to_path_buf(), a: size, b: 0 };
        assert!(allowed(&ask(&png, 100)));
        let mut doc = None;
        match answer(&ask(&png, 100), &mut doc) {
            Reply::Picture(img) => {
                assert_eq!((img.width, img.height), (100, 50));
                assert_eq!(&img.data[((25 * 100 + 10) * 4) as usize..][..3], &[10, 10, 250], "the red half on the left (BGRA)");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(answer(&ask(&png, 5000), &mut doc), Reply::Picture(img) if img.width == 400), "never enlarged");
        let broken = dir.join("broken.jpg");
        std::fs::write(&broken, b"\xFF\xD8\xFF\xE0 not really a JPEG").unwrap();
        assert!(allowed(&ask(&broken, 100)));
        assert_eq!(answer(&ask(&broken, 100), &mut doc), Reply::Nothing);
        let text = dir.join("notes.txt");
        std::fs::write(&text, b"hello").unwrap();
        assert!(!allowed(&ask(&text, 100)));
        assert!(!allowed(&ask(Path::new("photo.jpg"), 100)), "not a full path");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file read with WIC for viewing: its first frame at the size asked, with the file's own size; a file WIC cannot read, of any
    /// name, gives nothing.
    // (the helper runs Windows' engines)
    #[cfg(windows)]
    #[test]
    fn a_wic_frame_comes_with_the_pictures_own_size() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-wic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("photo.heic");
        // (a PNG under another name: WIC goes by the content)
        image::RgbImage::from_fn(400, 200, |x, _| if x < 200 { image::Rgb([250, 10, 10]) } else { image::Rgb([10, 10, 250]) })
            .save_with_format(&png, image::ImageFormat::Png)
            .unwrap();
        let ask = |p: &Path, size: u32| Request { op: Op::WicFrame, path: p.to_path_buf(), a: size, b: 0 };
        assert!(allowed(&ask(&png, 100)));
        let mut doc = None;
        match answer(&ask(&png, 100), &mut doc) {
            Reply::Sized(w, h, img) => {
                assert_eq!((w, h, img.width, img.height), (400, 200, 100, 50));
                assert_eq!(&img.data[((25 * 100 + 10) * 4) as usize..][..3], &[10, 10, 250], "the red half on the left (BGRA)");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(answer(&ask(&png, u32::MAX), &mut doc), Reply::Sized(400, 200, img) if img.width == 400), "never enlarged");
        let text = dir.join("notes.txt");
        std::fs::write(&text, b"hello").unwrap();
        assert!(allowed(&ask(&text, 100)), "any file is offered to WIC");
        assert_eq!(answer(&ask(&text, 100), &mut doc), Reply::Nothing);
        assert!(!allowed(&ask(&dir.join("missing.heic"), 100)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A font is loaded and drawn and answered with its hash (the viewer's check that it loads the same bytes); a file that is no
    /// font gives nothing; only the font viewer's kinds are taken.
    // (the helper runs Windows' engines)
    #[cfg(windows)]
    #[test]
    fn a_font_is_checked_and_answered_with_its_hash() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-font-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ask = |p: &Path| Request { op: Op::FontProbe, path: p.to_path_buf(), a: 0, b: 0 };
        let mut doc = None;
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        if let Ok(data) = std::fs::read(Path::new(&windir).join(r"Fonts\arial.ttf")) {
            let font = dir.join("Arial copy.TTF");
            std::fs::write(&font, &data).unwrap();
            assert!(allowed(&ask(&font)));
            let v = numbers(answer(&ask(&font), &mut doc));
            assert!(v[0] >= 1, "faces");
            assert_eq!(u64::from(v[1]) | (u64::from(v[2]) << 32), crate::look_proc::content_hash(&data));
        }
        let fake = dir.join("fake.otf");
        std::fs::write(&fake, b"OTTO and then nothing a font has").unwrap();
        assert!(allowed(&ask(&fake)));
        assert_eq!(answer(&ask(&fake), &mut doc), Reply::Nothing);
        let text = dir.join("notes.txt");
        std::fs::write(&text, b"hello").unwrap();
        assert!(!allowed(&ask(&text)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The shell's thumbnail is made only for a type whose handler the shell would load into the file manager: a Windows theme (its
    /// handler turns isolation off) gets its picture; a picture, whose thumbnail the shell makes in its own surrogate, is not taken.
    #[test]
    fn a_shell_thumbnail_is_made_only_for_the_types_made_in_the_caller() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-shell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ask = |p: &Path| Request { op: Op::ShellThumbnail, path: p.to_path_buf(), a: 128, b: 0 };
        let mut doc = None;
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        if let Ok(data) = std::fs::read(Path::new(&windir).join(r"Resources\Themes\aero.theme")) {
            let theme = dir.join("my theme.theme");
            std::fs::write(&theme, &data).unwrap();
            assert!(allowed(&ask(&theme)));
            assert!(matches!(answer(&ask(&theme), &mut doc), Reply::Picture(p) if p.width > 0 && p.height > 0));
        }
        let png = dir.join("p.png");
        std::fs::write(&png, b"\x89PNG").unwrap();
        assert!(!allowed(&ask(&png)), "a picture is the surrogate's");
        assert!(!allowed(&ask(&dir.join("missing.theme"))));
        assert!(!allowed(&ask(&dir)), "a folder is no file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An icon is asked only for a type whose icon handler is another program's: Windows' own (an Internet shortcut's) is not taken.
    /// Where Visual Studio is installed, a solution file's icon is made.
    #[test]
    fn a_shell_icon_is_asked_only_for_other_programs_handlers() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ask = |p: &Path| Request { op: Op::ShellIcon, path: p.to_path_buf(), a: 48, b: 0 };
        let url = dir.join("site.url");
        std::fs::write(&url, "[InternetShortcut]\r\nURL=https://example.com/\r\n").unwrap();
        assert!(!allowed(&ask(&url)), "Windows' own handler");
        let sln = dir.join("app.sln");
        std::fs::write(&sln, "\r\nMicrosoft Visual Studio Solution File, Format Version 12.00\r\nGlobal\r\nEndGlobal\r\n").unwrap();
        if rf_win::inproc_thumbs::icon_by_others(&sln) {
            assert!(allowed(&ask(&sln)));
            let mut doc = None;
            assert!(matches!(answer(&ask(&sln), &mut doc), Reply::Picture(p) if p.width > 0 && p.height > 0));
        }
        assert!(!allowed(&ask(&dir.join("missing.sln"))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that is no PDF, a cut one and a missing one give nothing and never a panic.
    #[test]
    fn a_file_that_is_no_pdf_gives_none() {
        let dir = std::env::temp_dir().join(format!("rf-look-helper-b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("broken.ai");
        std::fs::write(&p, b"%PDF-1.4 this is not a drawing").unwrap();
        let mut doc = None;
        assert_eq!(answer(&req(p), &mut doc), Reply::Nothing);
        let cut = dir.join("cut.ai");
        std::fs::write(&cut, b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n").unwrap();
        assert_eq!(answer(&req(cut), &mut doc), Reply::Nothing);
        assert_eq!(answer(&req(dir.join("missing.ai")), &mut doc), Reply::Nothing);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
