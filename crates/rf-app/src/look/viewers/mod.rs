//! The viewers. The priorities are QuickLook's: picture 0, video −3, archive −5, text −5,
//! the Info card last. For equal priority the registration order counts (archive before text).

pub mod archive;
/// (not in `all`: made for two files, see `LookManager::compare`)
pub mod compare;
pub mod csv;
pub mod document;
pub mod email;
pub mod font;
pub mod hex;
pub mod image;
pub mod info;
pub mod markdown;
pub mod pdf;
#[cfg(windows)]
pub mod rd_video;
// (rustdecoder plays through D3D11 and a Win32 popup: not on Linux)
#[cfg(not(windows))]
#[path = "rd_video/off.rs"]
pub mod rd_video;
pub(crate) mod rtl_markdown;
pub mod text;
mod text_select;
pub mod video;
pub mod zoom;

use super::viewer::Viewer;

pub fn all() -> Vec<Box<dyn Viewer>> {
    vec![
        Box::new(image::ImageViewer::default()),
        Box::new(video::VideoViewer::default()),
        Box::new(pdf::PdfViewer::default()),
        // (before the archive viewer: a docx is a zip, and equal priorities go in this order)
        Box::new(document::DocumentViewer::default()),
        Box::new(archive::ArchiveViewer::default()),
        Box::new(markdown::MarkdownViewer::default()),
        Box::new(csv::CsvViewer::default()),
        Box::new(email::EmailViewer::default()),
        Box::new(font::FontViewer::default()),
        Box::new(hex::HexViewer::default()),
        Box::new(text::TextViewer::default()),
    ]
}

pub(crate) fn file_name(p: &std::path::Path) -> String {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned());
    crate::rtl::display_text(&name)
}

/// The most a viewer reads in one piece when it needs the whole file (a font, a notebook): above the largest real ones (a CJK font
/// collection is about 120 MB).
pub(crate) const WHOLE_MAX: u64 = 256 << 20;

/// The whole file, if it is at most [`WHOLE_MAX`] long. A viewer prepares on the interface thread: `std::fs::read` of a huge file
/// named `.ttf` or `.ipynb` read all of it there (1 GB: 0.38 s from a local disk, minutes from a slow share) and kept it in memory.
pub(crate) fn read_whole(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut buf = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(WHOLE_MAX + 1).read_to_end(&mut buf)).map_err(|e| e.to_string())?;
    if buf.len() as u64 > WHOLE_MAX {
        return Err(crate::t!("The size is too large").to_string());
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_above_the_limit_is_refused_without_reading_it_all() {
        let dir = std::env::temp_dir().join(format!("rf-read-whole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (small, big) = (dir.join("a.ttf"), dir.join("b.ttf"));
        std::fs::write(&small, b"font").unwrap();
        // (a sparse length: nothing is written)
        std::fs::File::create(&big).unwrap().set_len(super::WHOLE_MAX + 1).unwrap();
        assert_eq!(super::read_whole(&small).unwrap(), b"font");
        assert!(super::read_whole(&big).is_err());
        assert!(super::read_whole(&dir.join("missing.ttf")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
