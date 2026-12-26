//! The picture converters' helper: `rusty-explorer.exe --picture-helper <work> <format> <dpi> <options>`, the process that decodes
//! pictures and PDF pages for the converter and writes the new files beside them, and the Status Center jobs' way of running it.
//!
//! WHY ITS OWN PROCESS (hardening plan, item 3). The pictures are decoded by Windows' own codecs (WIC: HEIC, AVIF, JPEG XR, camera
//! RAW…) and the PDF pages drawn by Windows' PDF engine, all native code that a broken file can crash or hang; in the file manager's
//! process that took the whole window down with it, `catch_unwind` holds no access violation. Here the worst that happens is that
//! the file is reported as not converted, as for documents (`convert_doc_helper`) and tables (`convert_table`).
//!
//! WHAT IT CAN DO. Read the files named on its standard input (one path a line), write new files beside them (`rf_convert::write_new`:
//! never over a file), and print on stdout: `PROGRESS <done> <total> <name>` as it goes, `OK <path>` a new file, `PAGES <n>` the pages
//! of a PDF made of pictures, `SKIP <path>\t<why>` a picture left out of it, `ERR <why>` why there is nothing. No window, no settings,
//! no network.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rf_convert::{Metadata, PictureFormat, PictureOptions};

pub const ARG: &str = "--picture-helper";

/// A helper that has printed nothing for this long is stopped (a file that makes a codec spin). Counted from its last line, so a PDF
/// of a thousand pages, each of which says it is done, is never stopped for its length.
const IDLE_LIMIT: Duration = Duration::from_secs(5 * 60);

/// The most source files one helper is given (a PDF made of pictures): the paths come on stdin, this only bounds what is read.
const MAX_SOURCES: usize = 100_000;

/// What the helper is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// One picture written as `format` (`rf_win::convert::picture`).
    Picture(PictureFormat),
    /// The pages of one PDF as pictures of `format` at `dpi` (`rf_win::convert_documents::pdf_pages`).
    Pages(PictureFormat, u32),
    /// The pictures written as the pages of one PDF (`rf_win::convert_documents::pictures_to_pdf`).
    Pdf,
}

impl Work {
    fn words(self) -> [String; 3] {
        match self {
            Work::Picture(f) => ["picture".into(), f.ext().into(), "0".into()],
            Work::Pages(f, dpi) => ["pages".into(), f.ext().into(), dpi.to_string()],
            Work::Pdf => ["pdf".into(), "-".into(), "0".into()],
        }
    }

    fn from_words(kind: &str, ext: &str, dpi: &str) -> Option<Work> {
        match kind {
            "picture" => PictureFormat::of_ext(ext).map(Work::Picture),
            "pages" => PictureFormat::of_ext(ext).zip(dpi.parse().ok().filter(|d| (1..=2400).contains(d))).map(|(f, d)| Work::Pages(f, d)),
            "pdf" => Some(Work::Pdf),
            _ => None,
        }
    }
}

/// The options as one word: `quality,max_side,background,metadata,first_frame_only` (`90,0,ffffff,remove,0`).
fn options_word(o: &PictureOptions) -> String {
    let meta = match o.metadata {
        Metadata::Remove => "remove",
        Metadata::KeepWithoutLocation => "noplace",
        Metadata::Keep => "keep",
    };
    let [r, g, b] = o.background;
    format!("{},{},{r:02x}{g:02x}{b:02x},{meta},{}", o.quality, o.max_side.unwrap_or(0), u8::from(o.first_frame_only))
}

fn options_from(word: &str) -> Option<PictureOptions> {
    let v: Vec<&str> = word.split(',').collect();
    let [quality, max_side, background, meta, first] = v.as_slice() else { return None };
    let bg = u32::from_str_radix(background, 16).ok().filter(|_| background.len() == 6)?;
    Some(PictureOptions {
        quality: quality.parse().ok().filter(|q| (1..=100).contains(q))?,
        max_side: max_side.parse::<u32>().ok().map(|m| (m > 0).then_some(m))?,
        background: [(bg >> 16) as u8, (bg >> 8) as u8, bg as u8],
        metadata: match *meta {
            "remove" => Metadata::Remove,
            "noplace" => Metadata::KeepWithoutLocation,
            "keep" => Metadata::Keep,
            _ => return None,
        },
        first_frame_only: match *first {
            "0" => false,
            "1" => true,
            _ => return None,
        },
    })
}

pub fn is_arg(first: Option<&str>) -> bool {
    first == Some(ARG)
}

/// For trying the converter's side on a real window (docs/look-helper-progress.th.md, T6): in a debug build only,
/// `RUSTY_EXPLORER_CONVERT_HELPER_TEST` = `crash` makes the helper end as a crashed codec would (an access violation, which no
/// `catch_unwind` holds), and `hang` makes it stop without a word. Nothing in a release build.
fn test_failure() {
    #[cfg(debug_assertions)]
    match std::env::var("RUSTY_EXPLORER_CONVERT_HELPER_TEST").as_deref() {
        // SAFETY: none, on purpose: this is the crash the helper process exists to contain
        Ok("crash") => unsafe { std::ptr::null_mut::<u8>().write_volatile(1) },
        Ok("hang") => std::thread::sleep(Duration::from_secs(3600)),
        _ => {}
    }
}

/// Runs the helper (`args` are the words after `--picture-helper`, the sources come on stdin); the exit code of the process.
pub fn run(args: &[String]) -> i32 {
    let out = |s: String| {
        let mut so = std::io::stdout().lock();
        let _ = writeln!(so, "{}", s.replace(['\r', '\n'], " "));
        let _ = so.flush();
    };
    let work = match args {
        [kind, ext, dpi, _] => Work::from_words(kind, ext, dpi),
        _ => None,
    };
    let (Some(work), Some(options)) = (work, args.get(3).and_then(|w| options_from(w))) else {
        out("ERR the helper was started wrongly".into());
        return 2;
    };
    let sources: Vec<PathBuf> =
        std::io::stdin().lock().lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()).take(MAX_SOURCES).map(PathBuf::from).collect();
    if sources.is_empty() || (!matches!(work, Work::Pdf) && sources.len() != 1) {
        out("ERR the helper was started wrongly".into());
        return 2;
    }
    test_failure();
    let never = AtomicBool::new(false);
    let progress = |done: u32, total: u32, name: &str| out(format!("PROGRESS {done} {total} {name}"));
    let done: anyhow::Result<()> = match work {
        Work::Picture(format) => rf_win::convert::picture(&sources[0], format, &options).map(|p| out(format!("OK {}", p.display()))),
        Work::Pages(format, dpi) => rf_win::convert_documents::pdf_pages(&sources, format, &options, dpi, &never, &progress)
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("the PDF was not read"))
            .and_then(|o| o.result)
            .map(|made| made.iter().for_each(|p| out(format!("OK {}", p.display())))),
        Work::Pdf => rf_win::convert_documents::pictures_to_pdf(&sources, &options, &never, &progress).and_then(|made| {
            let made = made.ok_or_else(|| anyhow::anyhow!("cancelled"))?;
            for (p, why) in &made.skipped {
                out(format!("SKIP {}\t{why}", p.display()));
            }
            out(format!("PAGES {}", made.pages));
            out(format!("OK {}", made.path.display()));
            Ok(())
        }),
    };
    match done {
        Ok(()) => 0,
        Err(e) => {
            out(format!("ERR {e:#}"));
            1
        }
    }
}

/// What a helper said, read.
#[derive(Debug, Default, PartialEq)]
pub struct Reply {
    /// The new files.
    pub made: Vec<PathBuf>,
    /// Pictures left out of a PDF, with why.
    pub skipped: Vec<(PathBuf, String)>,
    /// The pages of a PDF made of pictures.
    pub pages: usize,
}

/// One line of a helper: its progress (done, total, name), or a part of its answer put into `reply`. An `ERR` is the error itself.
fn read_line(line: &str, reply: &mut Reply) -> anyhow::Result<Option<(u32, u32, String)>> {
    if let Some(rest) = line.strip_prefix("PROGRESS ") {
        let mut w = rest.splitn(3, ' ');
        if let (Some(d), Some(t)) = (w.next().and_then(|d| d.parse().ok()), w.next().and_then(|t| t.parse().ok())) {
            return Ok(Some((d, t, w.next().unwrap_or_default().to_string())));
        }
    } else if let Some(p) = line.strip_prefix("OK ") {
        reply.made.push(PathBuf::from(p));
    } else if let Some(n) = line.strip_prefix("PAGES ") {
        reply.pages = n.trim().parse().unwrap_or(0);
    } else if let Some(s) = line.strip_prefix("SKIP ") {
        let (p, why) = s.split_once('\t').unwrap_or((s, ""));
        reply.skipped.push((PathBuf::from(p), why.to_string()));
    } else if let Some(why) = line.strip_prefix("ERR ") {
        anyhow::bail!("{why}");
    }
    Ok(None)
}

/// `sources` worked on by a helper process: what it made. `Ok(None)` when `cancel` was raised (the helper is ended). A helper that
/// ended without an answer (it crashed: the file broke a codec) or went quiet too long is an error for these sources only.
pub fn ask(work: Work, sources: &[PathBuf], options: &PictureOptions, cancel: &AtomicBool, progress: &dyn Fn(u32, u32, &str)) -> anyhow::Result<Option<Reply>> {
    ask_with(&std::env::current_exe()?, None, work, sources, options, cancel, progress)
}

/// [`ask`] with the program to start (the tests start the built app, not themselves) and, for the tests, the failure it is to show
/// (`RUSTY_EXPLORER_CONVERT_HELPER_TEST`).
fn ask_with(
    exe: &Path,
    failure: Option<&str>,
    work: Work,
    sources: &[PathBuf],
    options: &PictureOptions,
    cancel: &AtomicBool,
    progress: &dyn Fn(u32, u32, &str),
) -> anyhow::Result<Option<Reply>> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    #[cfg(not(windows))]
    use rf_win::os_ext::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(exe);
    if let Some(f) = failure {
        command.env("RUSTY_EXPLORER_CONVERT_HELPER_TEST", f);
    }
    let mut child = command
        .arg(ARG)
        .args(work.words())
        .arg(options_word(options))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let end = |child: &mut std::process::Child| {
        let _ = child.kill();
        let _ = child.wait();
    };
    // (the paths, then the pipe closed: the helper reads to its end before it starts)
    if let Some(mut stdin) = child.stdin.take() {
        let list: String = sources.iter().map(|p| format!("{}\n", p.display())).collect();
        if stdin.write_all(list.as_bytes()).is_err() {
            end(&mut child);
            anyhow::bail!("the converter could not be started");
        }
    }
    // (read on a thread: the helper must never wait for us to take what it printed)
    let stdout = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no pipe"))?;
    let (tx, rx) = mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut reply = Reply::default();
    let mut failed: Option<anyhow::Error> = None;
    let mut heard = Instant::now();
    let take = |line: String, reply: &mut Reply, failed: &mut Option<anyhow::Error>| match read_line(&line, reply) {
        Ok(Some((done, total, name))) => progress(done, total, &name),
        Ok(None) => {}
        Err(e) => *failed = failed.take().or(Some(e)),
    };
    let status = loop {
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(line) => {
                heard = Instant::now();
                take(line, &mut reply, &mut failed);
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {}
        }
        if cancel.load(Ordering::Relaxed) {
            end(&mut child);
            let _ = reader.join();
            return Ok(None);
        }
        if heard.elapsed() > IDLE_LIMIT {
            end(&mut child);
            let _ = reader.join();
            anyhow::bail!("the conversion stopped answering and was ended (the file may be damaged)");
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
    };
    let _ = reader.join();
    for line in rx.try_iter() {
        take(line, &mut reply, &mut failed);
    }
    if let Some(e) = failed {
        return Err(e);
    }
    anyhow::ensure!(status.success() && !reply.made.is_empty(), "the converter stopped on this file (it may be damaged)");
    Ok(Some(reply))
}

/// [`rf_win::convert::pictures`], each picture in a helper process of its own.
pub fn pictures(sources: &[PathBuf], format: PictureFormat, options: &PictureOptions, cancel: &AtomicBool, progress: &(dyn Fn(u32, u32, &str) + Sync)) -> Vec<rf_win::convert::Outcome> {
    rf_win::convert::pictures_with(sources, cancel, progress, &|source: &Path| {
        let reply = ask(Work::Picture(format), std::slice::from_ref(&source.to_path_buf()), options, cancel, &|_, _, _| {})?;
        reply.and_then(|r| r.made.into_iter().next()).ok_or_else(|| anyhow::anyhow!("cancelled"))
    })
}

/// [`rf_win::convert_documents::pdf_pages`], each PDF in a helper process of its own. The work is told in pages: a PDF not yet begun
/// counts as one, as nothing here opens it (opening is what may crash).
pub fn pdf_pages(
    sources: &[PathBuf],
    format: PictureFormat,
    options: &PictureOptions,
    dpi: u32,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u32, u32, &str) + Sync),
) -> Vec<rf_win::convert_documents::PagesOutcome> {
    let mut out = Vec::new();
    let mut done_before = 0u32;
    for (i, source) in sources.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let waiting = (sources.len() - i - 1) as u32;
        let mut pages_here = 0u32;
        let tell = |done: u32, total: u32, name: &str| progress(done_before + done, done_before + total + waiting, name);
        let result = match ask(Work::Pages(format, dpi), std::slice::from_ref(source), options, cancel, &|d, t, n| {
            tell(d, t, n);
        }) {
            Ok(Some(reply)) => {
                pages_here = reply.made.len() as u32;
                Ok(reply.made)
            }
            Ok(None) => break,
            Err(e) => Err(e),
        };
        done_before += pages_here.max(1);
        out.push(rf_win::convert_documents::PagesOutcome { source: source.clone(), result });
    }
    out
}

/// [`rf_win::convert_documents::pictures_to_pdf`] in a helper process.
pub fn pictures_to_pdf(sources: &[PathBuf], options: &PictureOptions, cancel: &AtomicBool, progress: &(dyn Fn(u32, u32, &str) + Sync)) -> anyhow::Result<Option<rf_win::convert_documents::PdfMade>> {
    let Some(reply) = ask(Work::Pdf, sources, options, cancel, &|d, t, n| progress(d, t, n))? else { return Ok(None) };
    let path = reply.made.into_iter().next().ok_or_else(|| anyhow::anyhow!("the converter stopped on this file (it may be damaged)"))?;
    Ok(Some(rf_win::convert_documents::PdfMade { path, skipped: reply.skipped, pages: reply.pages }))
}

/// [`rf_win::convert_documents::pictures_to_pdfs`]: each picture a PDF of its own, each in a helper process.
pub fn pictures_to_pdfs(sources: &[PathBuf], options: &PictureOptions, cancel: &AtomicBool, progress: &(dyn Fn(u32, u32, &str) + Sync)) -> Vec<rf_win::convert::Outcome> {
    let total = sources.len() as u32;
    let mut out = Vec::new();
    for (i, source) in sources.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let result = match pictures_to_pdf(std::slice::from_ref(source), options, cancel, &|_, _, _| {}) {
            Ok(Some(made)) => Ok(made.path),
            Ok(None) => break,
            Err(e) => Err(e),
        };
        let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(rf_win::convert::Outcome { source: source.clone(), result });
        progress(i as u32 + 1, total, &name);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_and_options_travel_as_words_and_come_back_the_same() {
        for w in [Work::Picture(PictureFormat::Webp), Work::Pages(PictureFormat::Jpeg, 150), Work::Pdf] {
            let [k, e, d] = w.words();
            assert_eq!(Work::from_words(&k, &e, &d), Some(w));
        }
        assert_eq!(Work::from_words("pages", "png", "0"), None, "no resolution of 0");
        assert_eq!(Work::from_words("pages", "png", "99999"), None);
        assert_eq!(Work::from_words("picture", "exe", "0"), None);
        assert_eq!(Work::from_words("run", "png", "0"), None);
        let o = PictureOptions { quality: 77, max_side: Some(1920), background: [0x12, 0xab, 0xff], metadata: Metadata::KeepWithoutLocation, first_frame_only: true };
        let back = options_from(&options_word(&o)).unwrap();
        assert_eq!(
            (back.quality, back.max_side, back.background, back.metadata, back.first_frame_only),
            (o.quality, o.max_side, o.background, o.metadata, o.first_frame_only)
        );
        let d = options_from(&options_word(&PictureOptions::default())).unwrap();
        assert_eq!(d.max_side, None);
        for bad in ["", "90", "0,0,ffffff,remove,0", "101,0,ffffff,remove,0", "90,x,ffffff,remove,0", "90,0,fff,remove,0", "90,0,ffffff,all,0", "90,0,ffffff,remove,2"] {
            assert!(options_from(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_helpers_lines_are_read() {
        let mut r = Reply::default();
        assert_eq!(read_line("PROGRESS 3 12 my file.pdf", &mut r).unwrap(), Some((3, 12, "my file.pdf".to_string())));
        assert_eq!(read_line("PROGRESS x 12 a", &mut r).unwrap(), None, "a line that is not a progress is no progress");
        read_line("OK C:\\a\\b-01.png", &mut r).unwrap();
        read_line("SKIP C:\\a\\bad.heic\tthe file could not be read as a picture", &mut r).unwrap();
        read_line("PAGES 7", &mut r).unwrap();
        read_line("something else", &mut r).unwrap();
        assert_eq!(
            r,
            Reply {
                made: vec![PathBuf::from("C:\\a\\b-01.png")],
                skipped: vec![(PathBuf::from("C:\\a\\bad.heic"), "the file could not be read as a picture".into())],
                pages: 7
            }
        );
        assert_eq!(read_line("ERR not a PDF", &mut r).unwrap_err().to_string(), "not a PDF");
    }

    /// The built app above the test (target/<profile>/rusty-explorer.exe; the test itself is a few folders below it), when it has
    /// been built.
    fn app() -> Option<PathBuf> {
        std::env::current_exe().ok()?.ancestors().skip(1).take(6).map(|d| d.join("rusty-explorer.exe")).find(|e| e.exists())
    }

    /// The real helper: a picture is converted, a PDF made of pictures and split into page pictures again; a helper that crashes on
    /// the file is an error for that file and leaves the source as it was. (Skipped when the app has not been built.)
    #[test]
    fn the_helper_converts_and_a_crash_in_it_is_only_an_error() {
        let Some(exe) = app() else { return };
        let dir = std::env::temp_dir().join(format!("rf-picture-helper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rgba: Vec<u8> = (0..64 * 48).flat_map(|i| [(i % 64 * 4) as u8, 90, 200, 255]).collect();
        let png = rf_convert::encode_picture(rf_convert::Picture { width: 64, height: 48, rgba: &rgba }, PictureFormat::Png, &PictureOptions::default()).unwrap();
        let src = dir.join("kare noktalar.png");
        std::fs::write(&src, &png).unwrap();
        let never = AtomicBool::new(false);
        let o = PictureOptions::default();
        let ask = |failure, work, sources: &[PathBuf]| ask_with(&exe, failure, work, sources, &o, &never, &|_, _, _| {});

        let made = ask(None, Work::Picture(PictureFormat::Jpeg), std::slice::from_ref(&src)).unwrap().unwrap().made;
        assert_eq!(made, [dir.join("kare noktalar.jpg")]);
        assert!(std::fs::read(&made[0]).unwrap().starts_with(&[0xFF, 0xD8]), "a JPEG");

        let pdf = ask(None, Work::Pdf, &[src.clone(), made[0].clone()]).unwrap().unwrap();
        assert_eq!((pdf.pages, pdf.skipped.len(), pdf.made.len()), (2, 0, 1));
        let progress = std::sync::Mutex::new(Vec::new());
        let pages = ask_with(&exe, None, Work::Pages(PictureFormat::Png, 72), &pdf.made, &o, &never, &|d, t, _| progress.lock().unwrap().push((d, t)))
            .unwrap()
            .unwrap()
            .made;
        assert_eq!(pages.len(), 2, "{pages:?}");
        assert_eq!(*progress.lock().unwrap(), [(1, 2), (2, 2)], "each page said as it was done");

        // (the failure is there in a debug build only)
        if cfg!(debug_assertions) {
            let files = || std::fs::read_dir(&dir).unwrap().count();
            let before = files();
            let e = ask(Some("crash"), Work::Picture(PictureFormat::Webp), std::slice::from_ref(&src)).unwrap_err();
            assert!(e.to_string().contains("stopped on this file"), "{e}");
            assert_eq!(std::fs::read(&src).unwrap(), png, "the source is as it was");
            assert_eq!(files(), before, "and nothing was written");
        }
        let e = ask(None, Work::Picture(PictureFormat::Png), &[dir.join("yok.heic")]).unwrap_err();
        assert!(!e.to_string().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

