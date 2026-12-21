//! rf-win's `look::pdf`: PDF pages through Windows' own PDF engine. Linux has no PDF engine every system carries, and taking one
//! (Poppler, PDFium) is a new dependency the owner has not chosen yet, so no PDF opens here: the preview says it can't read it.

use std::path::Path;

use crate::thumbs::Bgra;

/// The widest page rendered, as in rf-win (rf-app clamps to it on every system).
pub const MAX_WIDTH: u32 = 4096;

/// An open document. None can be made here, so the methods are never reached.
pub struct Pdf {
    never: std::convert::Infallible,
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
    pub fn open(path: &Path, _password: Option<&str>) -> anyhow::Result<Pdf> {
        Err(anyhow::anyhow!("{}: Linux has no PDF engine yet", path.display()))
    }

    pub fn page_count(&self) -> u32 {
        match self.never {}
    }

    pub fn page_size(&self, _index: u32) -> anyhow::Result<(f32, f32)> {
        match self.never {}
    }

    pub fn render(&self, _index: u32, _width: u32) -> anyhow::Result<Bgra> {
        match self.never {}
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_pdf_opens() {
        let e = super::Pdf::open(std::path::Path::new("/tmp/a.pdf"), None).err().expect("refused");
        // not a password: rf-app shows it as a file it can't read
        assert!(e.downcast_ref::<super::PdfError>().is_none());
    }
}
