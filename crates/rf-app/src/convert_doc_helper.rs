//! The document and text converters' helper: `rusty-explorer.exe --document-helper <file> <doc|text> <format>`, the process that
//! reads one document (Markdown, HTML, text, DOCX, EPUB, ODT) and writes the converted file beside it, and the Status Center jobs'
//! way of running it (`convert`).
//!
//! WHY ITS OWN PROCESS. The readers take files from anywhere, and the Markdown one is a third-party parser (`markdown`): its
//! `to_mdast` panics ("entered unreachable code: mismatched ... ListUnordered / ListOrdered") on as little as "- ```\n1.", a list
//! item with an unclosed code fence before a numbered list, which a README can hold. The conversion ran on a worker thread of the
//! app behind `catch_unwind`, and the release build then aborted on a panic (`panic = "abort"`, until 2026-12): converting such a file closed the file
//! manager. In a helper process the worst that happens is that this one file is reported as not converted, as for tables
//! (`convert_table`; AGENTS.md: a part that fails must not take down another).
//!
//! WHAT IT CAN DO. Read the one file it is named, write a new file beside it (`rf_convert::write_new`: never over a file), print one
//! line a new file (`OK <path>`), one a thing the conversion could not keep (`NOTE <words>`), or one with the reason (`ERR <why>`)
//! on stdout. No window, no settings, no network.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rf_convert::{DocFormat, TextFormat};

pub const ARG: &str = "--document-helper";

/// A conversion that has not ended after this long is stopped (a file that makes a parser spin).
const LIMIT: Duration = Duration::from_secs(15 * 60);

/// Which of the two converters the helper runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// `rf_convert::convert_document_file`: into PDF or DOCX, or text out of DOCX / EPUB / ODT.
    Document(DocFormat),
    /// `rf_convert::convert_text_file`: plain text, Markdown and HTML into one another.
    Text(TextFormat),
}

impl Job {
    fn words(self) -> [&'static str; 2] {
        match self {
            Job::Document(f) => ["doc", f.ext()],
            Job::Text(f) => ["text", f.ext()],
        }
    }

    fn from_words(kind: &str, ext: &str) -> Option<Job> {
        match kind {
            "doc" => [DocFormat::Txt, DocFormat::Md, DocFormat::Html, DocFormat::Docx, DocFormat::Epub, DocFormat::Odt, DocFormat::Pdf]
                .into_iter()
                .find(|f| f.ext() == ext)
                .map(Job::Document),
            "text" => TextFormat::of_ext(ext).map(Job::Text),
            _ => None,
        }
    }
}

pub fn is_arg(first: Option<&str>) -> bool {
    first == Some(ARG)
}

/// Runs the helper (`args` are the words after `--document-helper`); the exit code of the process.
pub fn run(args: &[String]) -> i32 {
    let out = |s: String| {
        use std::io::Write;
        let mut so = std::io::stdout().lock();
        let _ = writeln!(so, "{}", s.replace(['\r', '\n'], " "));
        let _ = so.flush();
    };
    let (Some(file), Some(job)) = (args.first(), args.get(1).zip(args.get(2)).and_then(|(k, e)| Job::from_words(k, e))) else {
        out("ERR the helper was started wrongly".into());
        return 2;
    };
    let done = match job {
        Job::Document(f) => rf_convert::convert_document_file(Path::new(file), f).map(|c| (c.files, c.notes)),
        Job::Text(f) => rf_convert::convert_text_file(Path::new(file), f).map(|p| (vec![p], Vec::new())),
    };
    match done {
        Ok((files, notes)) => {
            for p in files {
                out(format!("OK {}", p.display()));
            }
            for n in notes {
                out(format!("NOTE {n}"));
            }
            0
        }
        Err(e) => {
            out(format!("ERR {e:#}"));
            1
        }
    }
}

/// What the helper said, read: the new files and what was not kept, or why not.
fn read_reply(text: &str) -> anyhow::Result<(Vec<PathBuf>, Vec<String>)> {
    let (mut made, mut notes) = (Vec::new(), Vec::new());
    for line in text.lines() {
        if let Some(p) = line.strip_prefix("OK ") {
            made.push(PathBuf::from(p));
        } else if let Some(n) = line.strip_prefix("NOTE ") {
            notes.push(n.to_string());
        } else if let Some(why) = line.strip_prefix("ERR ") {
            anyhow::bail!("{why}");
        }
    }
    anyhow::ensure!(!made.is_empty(), "the converter stopped on this file (it may be damaged)");
    Ok((made, notes))
}

/// `source` converted by a helper process: the new files and what was not kept. `Ok(None)` when `cancel` was raised (the helper is
/// ended).
pub fn convert(source: &Path, job: Job, cancel: &AtomicBool) -> anyhow::Result<Option<(Vec<PathBuf>, Vec<String>)>> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    #[cfg(not(windows))]
    use rf_win::os_ext::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(std::env::current_exe()?)
        .arg(ARG)
        .arg(source)
        .args(job.words())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    // (read on a thread: the helper must never wait for us to take what it printed)
    let mut stdout = child.stdout.take().ok_or_else(|| anyhow::anyhow!("no pipe"))?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Ok(None);
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            anyhow::bail!("the conversion took too long and was stopped");
        }
        if child.try_wait()?.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let text = reader.join().unwrap_or_default();
    read_reply(&text).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helpers_words_are_read() {
        let (made, notes) = read_reply("OK C:\\a\\b.pdf\nNOTE footnotes are not carried\n").unwrap();
        assert_eq!(made, [PathBuf::from("C:\\a\\b.pdf")]);
        assert_eq!(notes, ["footnotes are not carried"]);
        assert_eq!(read_reply("ERR not a DOCX").unwrap_err().to_string(), "not a DOCX");
        assert!(read_reply("").is_err(), "a helper that said nothing was stopped (it panicked or was ended)");
    }

    #[test]
    fn a_job_travels_as_two_words_and_comes_back_the_same() {
        let jobs = [Job::Document(DocFormat::Pdf), Job::Document(DocFormat::Docx), Job::Document(DocFormat::Md), Job::Text(TextFormat::Html), Job::Text(TextFormat::Txt)];
        for j in jobs {
            let [k, e] = j.words();
            assert_eq!(Job::from_words(k, e), Some(j));
        }
        assert_eq!(Job::from_words("doc", "exe"), None);
        assert_eq!(Job::from_words("run", "pdf"), None);
    }
}
