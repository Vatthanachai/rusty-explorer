//! PDF pages through Windows' own PDF engine (Windows.Data.Pdf, part of Windows 10 and 11):
//! no extra library. A page renders to PNG at the width asked for and is decoded to BGRA.
//!
//! WinRT calls block (`.get()`): use a worker thread, never the UI thread.

use std::path::Path;

use anyhow::{Context, anyhow};
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::core::HSTRING;

use crate::thumbs::Bgra;

/// Widest page we render (physical pixels); wider requests are capped.
pub const MAX_WIDTH: u32 = 4096;

/// What Windows' PDF engine multiplies the width it is asked for by, in thousandths (1000 until a page has been rendered).
///
/// WHY (found by the test `renders_a_page` on a PC at 150 % display scale): `PdfPageRenderOptions::DestinationWidth` is taken as
/// view pixels and scaled by the display (a page asked 400 wide came 560 wide there, 1.4 times, whatever the calling thread's DPI
/// awareness: measured unaware, system aware, and per-monitor aware v2 both for the thread and for the whole process as the app
/// is), while every caller asks for pixels: the viewer for the width it draws, the `.ai` thumbnail for the cache's size, the
/// converter for the dpi asked. The pictures came out about twice the pixels asked for. The factor is learned from the first
/// render and asked for in advance.
static ENGINE_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1000);

/// How many pixels the engine's rounding may leave a page off the width asked for: made right by [`fit_width`], not resampled.
const NEAR: u32 = 2;

/// The width to ask the engine for so that a page comes `want` pixels wide, with the engine's factor `scale` (thousandths).
fn width_to_ask(want: u32, scale: u32) -> u32 {
    ((want as u64 * 1000 + scale as u64 / 2) / scale.max(1) as u64).clamp(1, MAX_WIDTH as u64) as u32
}

/// `img` made exactly `want` wide by cutting columns off its right edge or adding white ones there; nothing else changes, so
/// the text stays as sharp as the engine drew it.
fn fit_width(img: Bgra, want: u32) -> Bgra {
    if img.width == want {
        return img;
    }
    let (w, nw) = (img.width as usize * 4, want as usize * 4);
    let keep = w.min(nw);
    let mut data = Vec::with_capacity(nw * img.height as usize);
    for row in img.data.chunks_exact(w.max(1)) {
        data.extend_from_slice(&row[..keep]);
        data.resize(data.len() + (nw - keep), 255);
    }
    Bgra { width: want, height: img.height, data }
}

/// An open PDF.
pub struct Pdf {
    doc: PdfDocument,
}

/// Why a PDF can't be shown.
#[derive(Debug, PartialEq, Eq)]
pub enum PdfError {
    /// Protected with a password.
    Password,
    /// Not readable as a PDF (damaged, or not a PDF).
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

/// WinRT needs the calling thread in an apartment; a worker thread may have none yet.
fn ensure_apartment() {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    // S_FALSE / RPC_E_CHANGED_MODE (already initialized, maybe as STA) are fine for WinRT
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

impl Pdf {
    pub fn open(path: &Path, password: Option<&str>) -> anyhow::Result<Pdf> {
        ensure_apartment();
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
            .and_then(|op| op.join())
            .with_context(|| path.display().to_string())?;
        let opened = match password {
            Some(p) => PdfDocument::LoadFromFileWithPasswordAsync(&file, &HSTRING::from(p)).and_then(|op| op.join()),
            None => PdfDocument::LoadFromFileAsync(&file).and_then(|op| op.join()),
        };
        match opened {
            Ok(doc) => Ok(Pdf { doc }),
            // 0x8007052B ERROR_WRONG_PASSWORD
            Err(e) if e.code().0 as u32 == 0x8007_052B => Err(PdfError::Password.into()),
            Err(_) => Err(PdfError::Unreadable.into()),
        }
    }

    pub fn page_count(&self) -> u32 {
        self.doc.PageCount().unwrap_or(0)
    }

    /// Page size in DIPs (1/96 inch), as the page is shown (rotation applied).
    pub fn page_size(&self, index: u32) -> anyhow::Result<(f32, f32)> {
        let s = self.doc.GetPage(index)?.Size()?;
        Ok((s.Width, s.Height))
    }

    /// Renders page `index` (0-based) `width` pixels wide, on white: exactly that wide, whatever the display's scale
    /// (see [`ENGINE_SCALE`]).
    pub fn render(&self, index: u32, width: u32) -> anyhow::Result<Bgra> {
        use std::sync::atomic::Ordering;
        let want = width.clamp(16, MAX_WIDTH);
        let asked = width_to_ask(want, ENGINE_SCALE.load(Ordering::Relaxed));
        let mut img = self.render_asking(index, asked)?;
        if img.width.abs_diff(want) > NEAR && img.width > 0 {
            // the first page at this scale: the factor is learned and the page made again at the width that comes out right,
            // not resampled, which blurs the text (review of pull request 1819)
            let scale = ((img.width as u64 * 1000 + asked as u64 / 2) / asked as u64) as u32;
            ENGINE_SCALE.store(scale, Ordering::Relaxed);
            let again = width_to_ask(want, scale);
            if again != asked {
                img = self.render_asking(index, again)?;
            }
        }
        if img.width.abs_diff(want) <= NEAR {
            // the engine's rounding leaves a pixel or two: cut off or added in white at the right edge, the rest untouched
            return Ok(fit_width(img, want));
        }
        // still far off (only when the width to ask was capped at MAX_WIDTH): scaled, which beats a picture of the wrong size
        let height = ((img.height as u64 * want as u64 + img.width as u64 / 2) / img.width.max(1) as u64).max(1) as u32;
        let rgba = image::RgbaImage::from_raw(img.width, img.height, std::mem::take(&mut img.data)).ok_or_else(|| anyhow!("page image"))?;
        let resized = image::imageops::resize(&rgba, want, height, image::imageops::FilterType::Triangle);
        Ok(Bgra { width: want, height, data: resized.into_raw() })
    }

    /// The engine's own render, `asked` wide in its terms (the result can be wider: [`ENGINE_SCALE`]).
    fn render_asking(&self, index: u32, asked: u32) -> anyhow::Result<Bgra> {
        let page = self.doc.GetPage(index)?;
        let stream = InMemoryRandomAccessStream::new()?;
        let opts = PdfPageRenderOptions::new()?;
        opts.SetDestinationWidth(asked)?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)?.join()?;
        let size = u32::try_from(stream.Size()?).map_err(|_| anyhow!("page image too large"))?;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.join()?;
        let mut png = vec![0u8; size as usize];
        reader.ReadBytes(&mut png)?;
        let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png)?.into_rgba8();
        let (w, h) = img.dimensions();
        let mut data = img.into_raw();
        for px in data.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        Ok(Bgra { width: w, height: h, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF, 200 x 100 pt, with a filled rectangle.
    fn tiny_pdf(path: &Path) {
        let content = b"0 0 1 rg 20 20 160 60 re f";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>".to_string(),
            format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), std::str::from_utf8(content).unwrap()),
        ];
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

    #[test]
    fn the_width_asked_for_undoes_the_engines_factor() {
        assert_eq!(width_to_ask(400, 1000), 400);
        assert_eq!(width_to_ask(400, 1400), 286);
        assert_eq!(width_to_ask(400, 1500), 267);
        assert_eq!(width_to_ask(16, 2000), 8);
        assert_eq!(width_to_ask(MAX_WIDTH, 500), MAX_WIDTH, "never more than the widest page");
        assert_eq!(width_to_ask(400, 0), MAX_WIDTH, "a factor of nothing is taken as one thousandth");
    }

    #[test]
    fn a_page_a_pixel_off_is_cut_or_padded_in_white_not_resampled() {
        // two rows of three pixels: 1 2 3 / 4 5 6, each pixel its number in all four bytes
        let img = || Bgra { width: 3, height: 2, data: [1u8, 2, 3, 4, 5, 6].iter().flat_map(|&v| [v; 4]).collect() };
        let px = |b: &Bgra| b.data.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>();
        let cut = fit_width(img(), 2);
        assert_eq!((cut.width, cut.height, px(&cut)), (2, 2, vec![1, 2, 4, 5]));
        let padded = fit_width(img(), 4);
        assert_eq!((padded.width, padded.height, px(&padded)), (4, 2, vec![1, 2, 3, 255, 4, 5, 6, 255]));
        assert_eq!(&padded.data[12..16], &[255; 4], "white and opaque");
        assert_eq!(px(&fit_width(img(), 3)), vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn renders_a_page() {
        let p = std::env::temp_dir().join(format!("rf-pdf-{}.pdf", std::process::id()));
        tiny_pdf(&p);
        let pdf = Pdf::open(&p, None).unwrap();
        assert_eq!(pdf.page_count(), 1);
        let (w, h) = pdf.page_size(0).unwrap();
        // 200 x 100 pt = 266.7 x 133.3 DIP
        assert!((w - 266.7).abs() < 1.0 && (h - 133.3).abs() < 1.0, "{w} x {h}");
        let img = pdf.render(0, 400).unwrap();
        assert_eq!((img.width, img.height), (400, 200));
        // and again, now asked with the engine's factor known
        let again = pdf.render(0, 300).unwrap();
        assert_eq!((again.width, again.height), (300, 150));
        // the middle is the blue rectangle (BGRA), a corner is white
        let at = |x: u32, y: u32| &img.data[((y * img.width + x) * 4) as usize..][..3];
        assert_eq!(at(200, 100), &[255, 0, 0]);
        assert_eq!(at(2, 2), &[255, 255, 255]);
        let _ = std::fs::remove_file(&p);
        let bad = std::env::temp_dir().join(format!("rf-pdf-bad-{}.pdf", std::process::id()));
        std::fs::write(&bad, b"%PDF-1.4 bozuk").unwrap();
        let e = Pdf::open(&bad, None).err().unwrap();
        assert_eq!(e.downcast_ref::<PdfError>(), Some(&PdfError::Unreadable));
        let _ = std::fs::remove_file(&bad);
    }
}
