//! rf-win's `look::pdf`: PDF pages through Windows' own PDF engine. Linux has none that every system carries, so the programs of
//! Poppler do it when they are installed (the package is `poppler-utils` or `poppler`): `pdfinfo` tells the pages and their sizes,
//! `pdftoppm` draws one. They run behind the walls of [`crate::thumbnailers`]: a PDF that is merely selected is drawn.
//!
//! Every call waits for a program: use a worker thread, never the interface thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, ensure};

use crate::thumbnailers::{self, Said};
use crate::thumbs::Bgra;

/// The widest page rendered, as in rf-win (rf-app clamps to it on every system).
pub const MAX_WIDTH: u32 = 4096;
/// The most pixels of one page: a receipt metres long is drawn narrower. (rf-app's helper carries no more in one answer.)
const MAX_PIXELS: u64 = 8192 * 8192;
const MAX_HEIGHT: u32 = 65_536;
/// How many pages' sizes one run of `pdfinfo` tells.
const SIZES: u32 = 64;
/// What `pdfinfo` says is a few kilobytes; a document's title can be longer than that.
const MAX_FACTS: u64 = 1 << 20;
/// (less than the 30 seconds rf-app's viewer waits for a page)
const PATIENCE: Duration = Duration::from_secs(25);

/// What this computer lacks for showing PDFs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lacking {
    /// Poppler's programs are not installed.
    Programs,
    /// The kernel cannot confine them.
    Walls,
}

/// Why no PDF can be shown here, if so. Looks through `PATH`: a program installed while the app runs is found.
pub fn lacking() -> Option<Lacking> {
    static WALLS: OnceLock<bool> = OnceLock::new();
    if programs().is_none() {
        return Some(Lacking::Programs);
    }
    (!*WALLS.get_or_init(thumbnailers::can_confine)).then_some(Lacking::Walls)
}

fn programs() -> Option<(PathBuf, PathBuf)> {
    let find = |name: &str| crate::shell::find_program(name.as_ref());
    Some((find("pdfinfo")?, find("pdftoppm")?))
}

/// An open document: its path and what `pdfinfo` has told of it so far. The file itself is read again for every page.
pub struct Pdf {
    path: PathBuf,
    info: PathBuf,
    draw: PathBuf,
    count: u32,
    /// By page; `None` for one whose size could not be read.
    sizes: RefCell<HashMap<u32, Option<Page>>>,
}

/// A page's size in points, as it is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Page {
    w: f32,
    h: f32,
    /// On its side in the file (turned by 90 or 270 degrees to be shown).
    turned: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PdfError {
    Password,
    Unreadable,
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PdfError::Password => "the PDF is protected with a password",
            PdfError::Unreadable => "the file can't be read as a PDF",
        })
    }
}

impl std::error::Error for PdfError {}

impl Pdf {
    /// With a `password` it is refused as a locked one: Poppler's programs take it on their command line only, which every user of the
    /// computer can read while they run. (rf-app asks for none so far.)
    pub fn open(path: &Path, password: Option<&str>) -> anyhow::Result<Pdf> {
        if password.is_some() {
            return Err(PdfError::Password.into());
        }
        // (a name that begins with `-` would be an option)
        ensure!(path.is_absolute(), "not a full path");
        ensure!(std::fs::metadata(path).with_context(|| path.display().to_string())?.is_file(), "not a file");
        let (info, draw) = programs().context("PDFs need the programs pdfinfo and pdftoppm (Poppler)")?;
        let mut pdf = Pdf { path: path.to_path_buf(), info, draw, count: 0, sizes: RefCell::default() };
        let said = pdf.ask_sizes(0)?;
        if !said.ok {
            return Err(if String::from_utf8_lossy(&said.err).contains("Incorrect password") { PdfError::Password } else { PdfError::Unreadable }.into());
        }
        let facts = facts_in(&String::from_utf8_lossy(&said.out));
        pdf.count = facts.count.ok_or(PdfError::Unreadable)?;
        pdf.keep(0, &facts);
        Ok(pdf)
    }

    pub fn page_count(&self) -> u32 {
        self.count
    }

    /// Page size in DIPs (1/96 inch), as the page is shown (rotation applied).
    pub fn page_size(&self, index: u32) -> anyhow::Result<(f32, f32)> {
        let p = self.page(index)?;
        Ok((p.w * 96. / 72., p.h * 96. / 72.))
    }

    /// Renders page `index` (0-based) `width` pixels wide, on white. A page so tall that it would not fit in memory comes narrower.
    pub fn render(&self, index: u32, width: u32) -> anyhow::Result<Bgra> {
        let page = self.page(index)?;
        let (w, h) = drawn_size((page.w, page.h), width);
        // Poppler takes the sides of a turned page as they are before the turn; its option `-scale-dimension-before-rotation` says
        // this was not always so, and the other order is tried where the first gives another picture.
        if page.turned
            && let Ok(img) = self.draw_page(index, (h, w), (w, h))
        {
            return Ok(img);
        }
        self.draw_page(index, (w, h), (w, h))
    }

    /// Page `index` with the sides `ask` given to Poppler, which must come out as `w` x `h`.
    fn draw_page(&self, index: u32, ask: (u32, u32), (w, h): (u32, u32)) -> anyhow::Result<Bgra> {
        let page = (index + 1).to_string();
        let mut args: Vec<OsString> = ["-q", "-singlefile", "-cropbox", "-f", &page, "-l", &page, "-scale-to-x", &ask.0.to_string(), "-scale-to-y", &ask.1.to_string()].map(OsString::from).into();
        args.push(self.path.clone().into());
        let said = thumbnailers::ask(&self.draw, &args, &self.path, w as u64 * h as u64 * 3 + 64, PATIENCE)?;
        ensure!(said.ok, "pdftoppm drew no page");
        picture_in(&said.out, (w, h))
    }

    /// `pdfinfo` about the pages from `from` (0-based) on.
    fn ask_sizes(&self, from: u32) -> anyhow::Result<Said> {
        let mut args: Vec<OsString> = vec!["-f".into(), (from + 1).to_string().into(), "-l".into(), from.saturating_add(SIZES).to_string().into()];
        args.push(self.path.clone().into());
        thumbnailers::ask(&self.info, &args, &self.path, MAX_FACTS, PATIENCE)
    }

    fn keep(&self, from: u32, facts: &Facts) {
        let mut sizes = self.sizes.borrow_mut();
        for i in from..from.saturating_add(SIZES).min(self.count) {
            sizes.insert(i, facts.sizes.get(&i).copied());
        }
    }

    fn page(&self, index: u32) -> anyhow::Result<Page> {
        ensure!(index < self.count, "no such page");
        let known = self.sizes.borrow().get(&index).copied();
        let size = match known {
            Some(s) => s,
            None => {
                // (a run that fails is kept as well: asked page by page, a damaged file would start a program for each)
                let facts = self.ask_sizes(index).ok().filter(|s| s.ok).map(|s| facts_in(&String::from_utf8_lossy(&s.out))).unwrap_or_default();
                self.keep(index, &facts);
                facts.sizes.get(&index).copied()
            }
        };
        size.context("the page's size can't be read")
    }
}

#[derive(Debug, Default, PartialEq)]
struct Facts {
    count: Option<u32>,
    /// By page (0-based).
    sizes: HashMap<u32, Page>,
}

/// Reads `pdfinfo -f … -l …`: `Pages:  2`, and for each page `Page    1 size:  300 x 200 pts (A4)` and `Page    1 rot:   90`, the size
/// being the one before the turn.
fn facts_in(text: &str) -> Facts {
    let mut facts = Facts::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let mut words = value.split_whitespace();
        if key == "Pages" {
            // (the last such line: a title comes before it, and could hold a line of its own that looks like one)
            facts.count = words.next().and_then(|n| n.parse().ok()).or(facts.count);
            continue;
        }
        let Some((page, what)) = key.strip_prefix("Page ").and_then(|k| k.trim().split_once(' ')) else { continue };
        let Some(i) = page.parse::<u32>().ok().and_then(|p| p.checked_sub(1)) else { continue };
        match what.trim() {
            "size" => {
                let side = |w: Option<&str>| w.and_then(|w| w.parse::<f32>().ok()).filter(|v| v.is_finite() && *v > 0. && *v < 1e6);
                if let (Some(w), Some("x"), Some(h)) = (side(words.next()), words.next(), side(words.next())) {
                    facts.sizes.insert(i, Page { w, h, turned: false });
                }
            }
            "rot" if words.next().and_then(|r| r.parse::<i32>().ok()).is_some_and(|r| r.rem_euclid(180) == 90) => {
                if let Some(p) = facts.sizes.get_mut(&i).filter(|p| !p.turned) {
                    *p = Page { w: p.h, h: p.w, turned: true };
                }
            }
            _ => {}
        }
    }
    facts
}

/// The pixels a page of this size is drawn at for the width asked.
fn drawn_size((pw, ph): (f32, f32), width: u32) -> (u32, u32) {
    let ratio = ph as f64 / pw as f64;
    let most = (MAX_PIXELS as f64 / ratio).sqrt().min(MAX_HEIGHT as f64 / ratio).max(1.) as u32;
    let w = width.clamp(16, MAX_WIDTH).min(most);
    let h = (w as f64 * ratio).round().clamp(1., MAX_HEIGHT as f64) as u32;
    (w, h)
}

/// The binary PPM `pdftoppm` writes, which must have the size it was asked for.
fn picture_in(ppm: &[u8], (w, h): (u32, u32)) -> anyhow::Result<Bgra> {
    let head = format!("P6\n{w} {h}\n255\n");
    let rgb = ppm.strip_prefix(head.as_bytes()).context("pdftoppm wrote another picture than the one asked for")?;
    ensure!(rgb.len() as u64 == w as u64 * h as u64 * 3, "the page came in part");
    let mut data = Vec::with_capacity(rgb.len() / 3 * 4);
    for p in rgb.chunks_exact(3) {
        data.extend_from_slice(&[p[2], p[1], p[0], 255]);
    }
    Ok(Bgra { width: w, height: h, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two pages, 200 x 100 pt with a filled rectangle: the first as it is, the second turned by 90 degrees and cropped to 100 x 50.
    fn small_pdf() -> Vec<u8> {
        let content = "0 0 1 rg 20 20 160 60 re f";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>".to_string(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /CropBox [50 25 150 75] /Rotate 90 /Contents 4 0 R >>".to_string(),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        let xref = out.len();
        out += &format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
        for o in offsets {
            out += &format!("{o:010} 00000 n \n");
        }
        out += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
        out.into_bytes()
    }

    #[test]
    fn pages_are_counted_measured_and_drawn() {
        if let Some(l) = lacking() {
            println!("NOT RUN: {l:?}");
            return;
        }
        let dir = std::env::temp_dir().join(format!("rf-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("-a b ไทย.pdf");
        std::fs::write(&file, small_pdf()).unwrap();
        let pdf = Pdf::open(&file, None).unwrap();
        assert_eq!(pdf.page_count(), 2);
        let near = |(w, h): (f32, f32), to: (f32, f32)| (w - to.0).abs() < 0.5 && (h - to.1).abs() < 0.5;
        assert!(near(pdf.page_size(0).unwrap(), (266.7, 133.3)));
        assert!(near(pdf.page_size(1).unwrap(), (66.7, 133.3)), "turned and cropped: {:?}", pdf.page_size(1));
        assert!(pdf.page_size(2).is_err() && pdf.render(2, 100).is_err());
        let img = pdf.render(0, 400).unwrap();
        assert_eq!((img.width, img.height, img.data.len()), (400, 200, 400 * 200 * 4));
        // the middle is the blue rectangle (BGRA), a corner is white
        let at = |x: usize, y: usize| &img.data[(y * 400 + x) * 4..][..4];
        assert_eq!((at(200, 100), at(2, 2)), (&[255, 0, 0, 255][..], &[255; 4][..]));
        let turned = pdf.render(1, 100).unwrap();
        assert_eq!((turned.width, turned.height), (100, 200));
        assert_eq!(&turned.data[..4], &[255, 0, 0, 255], "all of the cropped page is inside the rectangle");
        for broken in [&b"%PDF-1.4 broken"[..], b"", &small_pdf()[..60]] {
            std::fs::write(&file, broken).unwrap();
            assert_eq!(Pdf::open(&file, None).err().unwrap().downcast_ref::<PdfError>(), Some(&PdfError::Unreadable));
        }
        // (gone or replaced while it is open)
        assert!(pdf.render(0, 400).is_err());
        assert!(Pdf::open(&dir, None).is_err() && Pdf::open(Path::new("a.pdf"), None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_password_never_reaches_a_command_line() {
        let e = Pdf::open(Path::new("/a.pdf"), Some("secret")).err().unwrap();
        assert_eq!(e.downcast_ref::<PdfError>(), Some(&PdfError::Password));
    }

    #[test]
    fn what_pdfinfo_says_is_read() {
        let said = "Title:  x\nPages: 7\nPages:           3\nPage    1 size:  595.276 x 841.89 pts (A4)\nPage    1 rot:   0\nPage    2 size:  300 x 200 pts\n\
            Page    2 rot:   270\nPage    3 size:  nan x 200 pts\nPage    0 size:  1 x 1 pts\nPage 99999999999 size: 1 x 1 pts\nPage 4 rot: 90\nPage\n:\n";
        let facts = facts_in(said);
        assert_eq!(facts.count, Some(3));
        assert_eq!(facts.sizes, HashMap::from([(0, Page { w: 595.276, h: 841.89, turned: false }), (1, Page { w: 200., h: 300., turned: true })]));
        assert_eq!(facts_in("Pages: many\nPage 1 size: 0 x 5\nPage 1 size: 5 y 5"), Facts::default());
    }

    #[test]
    fn a_page_is_drawn_no_bigger_than_the_answer_carries() {
        assert_eq!(drawn_size((200., 100.), 400), (400, 200));
        assert_eq!(drawn_size((200., 100.), 1), (16, 8));
        assert_eq!(drawn_size((200., 100.), u32::MAX), (MAX_WIDTH, MAX_WIDTH / 2));
        for page in [(1., 999_999.), (999_999., 1.), (0.001, 999_999.), (200., 30_000.)] {
            let (w, h) = drawn_size(page, u32::MAX);
            assert!(w >= 1 && h >= 1 && h <= MAX_HEIGHT && w as u64 * h as u64 <= MAX_PIXELS, "{page:?}: {w} x {h}");
        }
    }

    #[test]
    fn only_the_whole_picture_asked_for_is_taken() {
        let ppm = b"P6\n2 1\n255\n\x01\x02\x03\x04\x05\x06";
        assert_eq!(picture_in(ppm, (2, 1)).unwrap().data, [3, 2, 1, 255, 6, 5, 4, 255]);
        assert!(picture_in(ppm, (1, 2)).is_err());
        assert!(picture_in(&ppm[..ppm.len() - 1], (2, 1)).is_err());
        assert!(picture_in(b"", (2, 1)).is_err());
    }

    #[test]
    fn fuzz_what_the_pdf_programs_say() {
        let said = "Title: Page 1 size: x\nPages:  2\nPage    1 size:  300 x 200 pts (A4)\nPage    1 rot:   90\nPage    2 size:  1e-30 x 999999 pts\n";
        crate::fuzz::changed_text(&[said], 5000, |t| {
            for p in facts_in(t).sizes.values() {
                for width in [0, 800, u32::MAX] {
                    let (w, h) = drawn_size((p.w, p.h), width);
                    assert!((1..=MAX_WIDTH).contains(&w) && (1..=MAX_HEIGHT).contains(&h) && w as u64 * h as u64 <= MAX_PIXELS as u64 * 2, "{p:?}: {w} x {h}");
                }
            }
        });
        crate::fuzz::changed(&[b"P6\n2 1\n255\nabcdef"], 3000, |b| assert!(picture_in(b, (2, 1)).is_ok_and(|p| p.data.len() == 8) || picture_in(b, (2, 1)).is_err()));
    }
}
