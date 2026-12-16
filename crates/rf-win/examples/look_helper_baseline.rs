//! Baseline for moving the PDF, picture and font readers into a helper process (docs/look-helper-progress.th.md, T0): how long
//! they take in this process today, and what a helper would add (starting one, sending the pixels back through a pipe).
//!
//! `cargo run --release -p rf-win --example look_helper_baseline [<rusty-explorer.exe>]`
//! Makes its own test files in the temp folder (no file of the user's is read) and prints one line a measure. With the path of a
//! built rusty-explorer.exe, it also times starting that exe as `--thumb-helper` until it ends on a closed stdin.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const RUNS: usize = 10;

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

/// The first call alone, then the median of `RUNS` more.
fn time<T>(mut f: impl FnMut() -> T) -> (Duration, Duration, T) {
    let t = Instant::now();
    let mut out = f();
    let first = t.elapsed();
    let mut runs = Vec::new();
    for _ in 0..RUNS {
        let t = Instant::now();
        out = f();
        runs.push(t.elapsed());
    }
    (first, median(runs), out)
}

/// A photo-like picture (smooth gradients and noise, so the JPEG is not trivially small).
fn picture(w: u32, h: u32) -> image::RgbImage {
    let mut seed = 0x2545_f491u32;
    image::RgbImage::from_fn(w, h, |x, y| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let n = (seed & 31) as u8;
        image::Rgb([((x * 255 / w) as u8).wrapping_add(n), ((y * 255 / h) as u8).wrapping_add(n), (((x + y) * 127 / (w + h)) as u8).wrapping_add(n)])
    })
}

/// A PDF of `pages` A4 pages of text in a standard font.
fn text_pdf(path: &Path, pages: usize) {
    let mut objs: Vec<String> = vec![String::new(), String::new(), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string()];
    let mut kids = Vec::new();
    for p in 0..pages {
        let mut text = String::from("BT /F1 10 Tf 50 800 Td 12 TL\n");
        for line in 0..60 {
            text.push_str(&format!("(Page {} line {} the quick brown fox jumps over the lazy dog 0123456789) '\n", p + 1, line + 1));
        }
        text.push_str("ET");
        objs.push(format!("<< /Length {} >>\nstream\n{}\nendstream", text.len(), text));
        let content = objs.len();
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {content} 0 R >>"));
        kids.push(format!("{} 0 R", objs.len()));
    }
    objs[0] = "<< /Type /Catalog /Pages 2 0 R >>".to_string();
    objs[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages);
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

/// As a child: writes `n` bytes to stdout in 1 MB pieces, then ends.
fn source(n: usize) {
    let piece = vec![0x5au8; 1 << 20];
    let mut out = std::io::stdout().lock();
    let mut left = n;
    while left > 0 {
        let k = left.min(piece.len());
        out.write_all(&piece[..k]).unwrap();
        left -= k;
    }
}

/// Starts this exe as a child that sends `n` bytes: the time from the start to the last byte read, and from the first byte read to
/// the last (the bytes alone, without the child's start).
fn through_pipe(n: usize) -> (Duration, Duration) {
    let t = Instant::now();
    let mut child = Command::new(std::env::current_exe().unwrap()).args(["--source", &n.to_string()]).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = child.stdout.take().unwrap();
    let mut buf = vec![0u8; 1 << 20];
    let mut got = 0;
    let mut first_byte = None;
    loop {
        let k = out.read(&mut buf).unwrap();
        if k == 0 {
            break;
        }
        first_byte.get_or_insert_with(Instant::now);
        got += k;
    }
    let (took, bytes) = (t.elapsed(), first_byte.map_or(Duration::ZERO, |f| f.elapsed()));
    child.wait().unwrap();
    assert_eq!(got, n);
    (took, bytes)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--source") {
        source(args[2].parse().unwrap());
        return;
    }
    let dir: PathBuf = std::env::temp_dir().join(format!("rf-look-baseline-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    // pictures: a 24 MP JPEG and a 12 MP PNG
    let jpg = dir.join("photo-6000x4000.jpg");
    let png = dir.join("picture-4000x3000.png");
    let photo = picture(6000, 4000);
    let mut f = std::io::BufWriter::new(std::fs::File::create(&jpg).unwrap());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 90).encode_image(&photo).unwrap();
    drop(f);
    image::DynamicImage::ImageRgb8(picture(4000, 3000)).save(&png).unwrap();
    println!("files: {} ({} KB), {} ({} KB)", jpg.display(), std::fs::metadata(&jpg).unwrap().len() / 1024, png.display(), std::fs::metadata(&png).unwrap().len() / 1024);

    for (name, path) in [("JPEG 6000x4000", &jpg), ("PNG 4000x3000", &png)] {
        let (first, med, img) = time(|| rf_win::pane_picture::decode(path, 1000).unwrap());
        println!("preview pane picture (pane_picture::decode, 1000 px), {name}: first {}, median {} -> {}x{}, {} KB of BGRA", ms(first), ms(med), img.width, img.height, img.data.len() / 1024);
    }
    for (name, path) in [("JPEG 6000x4000", &jpg), ("PNG 4000x3000", &png)] {
        let (first, med, d) = time(|| rf_win::look::decode::decode_full(path, 8192).unwrap());
        let bytes: usize = d.frames.iter().map(|(b, _)| b.data.len()).sum();
        println!("DirectLook picture (decode_full, 8192), {name}: first {}, median {} -> {:?}, {} MB of BGRA", ms(first), ms(med), d.source, bytes >> 20);
    }

    // PDF: 30 pages of text, on a thread of its own as the viewer does
    let pdf_path = dir.join("text-30-pages.pdf");
    text_pdf(&pdf_path, 30);
    let p = pdf_path.clone();
    std::thread::spawn(move || {
        let (open_first, open_med, _) = time(|| rf_win::look::pdf::Pdf::open(&p, None).unwrap());
        println!("PDF open (30 pages of text): first {}, median {}", ms(open_first), ms(open_med));
        let pdf = rf_win::look::pdf::Pdf::open(&p, None).unwrap();
        let (first, med, img) = time(|| pdf.render(0, 1200).unwrap());
        println!("PDF page render (1200 px wide): first {}, median {} -> {}x{}, {} KB of BGRA", ms(first), ms(med), img.width, img.height, img.data.len() / 1024);
        let mut each = Vec::new();
        for page in 1..30 {
            let t = Instant::now();
            pdf.render(page, 1200).unwrap();
            each.push(t.elapsed());
        }
        println!("PDF pages 2-30 rendered once each: median {}", ms(median(each)));
    })
    .join()
    .unwrap();

    // a helper's cost: a child process started, and pixels sent back through its stdout
    let (first, med, _) = time(|| through_pipe(0).0);
    println!("start a small child exe and read its empty stdout to the end: first {}, median {}", ms(first), ms(med));
    for mb in [4usize, 32, 256] {
        let (first, med, _) = time(|| through_pipe(mb << 20).0);
        let bytes = median((0..RUNS).map(|_| through_pipe(mb << 20).1).collect());
        println!(
            "{mb} MB through a pipe (child start included): first {}, median {}; first to last byte, median {} ({:.1} GB/s)",
            ms(first),
            ms(med),
            ms(bytes),
            (mb as f64 / 1024.0) / bytes.as_secs_f64().max(1e-9)
        );
    }
    if let Some(exe) = args.get(1) {
        let (first, med, _) = time(|| {
            let mut c = Command::new(exe).arg("--thumb-helper").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            drop(c.stdin.take());
            c.wait().unwrap()
        });
        println!("start {exe} --thumb-helper and let it end on a closed stdin: first {}, median {}", ms(first), ms(med));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
