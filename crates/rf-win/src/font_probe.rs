//! A font file loaded and drawn with DirectWrite the way the interface's text system does it (gpui's `direct_write.rs`: an in-memory
//! font file in a font set, a collection made of the set, text laid out in it, glyphs rasterized one at a time), so that a font that
//! makes DirectWrite crash or hang does so in the look helper process that runs this, not in DirectLook (hardening plan, item 3).
//!
//! It is a check, not a guarantee: the text system may still take a path this does not (other sizes, colour glyphs, another
//! renderer), but the parts that read the font's tables (loading, shaping, the glyph outlines and their hinting) are all gone through.

use std::mem::ManuallyDrop;

use anyhow::{Context, anyhow};
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{Interface, PCWSTR, w};

/// The most pixels of one glyph's texture drawn here: a font may ask for any size, the check needs none that large.
const MAX_GLYPH_PIXELS: i64 = 4096 * 4096;

/// Loads `data` as fonts and draws `texts` with every face in it at every size in `sizes` (DIPs, the scale already in); the number
/// of faces (not the bold and oblique DirectWrite simulates), or an error when DirectWrite does not take the file as a font.
pub fn probe(data: &[u8], texts: &[&str], sizes: &[f32]) -> anyhow::Result<u32> {
    unsafe {
        // (isolated: this check's font set is not mixed into the process's shared factory, and the loader goes with it)
        let factory: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
        let loader = factory.CreateInMemoryFontFileLoader()?;
        factory.RegisterFontFileLoader(&loader)?;
        let result = probe_with(&factory, &loader, data, texts, sizes);
        let _ = factory.UnregisterFontFileLoader(&loader);
        result
    }
}

unsafe fn probe_with(factory: &IDWriteFactory5, loader: &IDWriteInMemoryFontFileLoader, data: &[u8], texts: &[&str], sizes: &[f32]) -> anyhow::Result<u32> {
    unsafe {
        let len = u32::try_from(data.len()).context("font too large")?;
        let file = loader.CreateInMemoryFontFileReference(factory, data.as_ptr().cast(), len, None)?;
        let builder: IDWriteFontSetBuilder1 = factory.CreateFontSetBuilder()?.cast()?;
        builder.AddFontFile(&file)?;
        let set = builder.CreateFontSet()?;
        let collection = factory.CreateFontCollectionFromFontSet(&set)?;
        let families = collection.GetFontFamilyCount();
        if families == 0 {
            return Err(anyhow!("no font in the file"));
        }
        let mut faces = 0u32;
        for f in 0..families {
            let family = collection.GetFontFamily(f)?;
            let names = family.GetFamilyNames()?;
            let mut name = vec![0u16; names.GetStringLength(0)? as usize + 1];
            names.GetString(0, &mut name)?;
            for i in 0..family.GetFontCount() {
                let font = family.GetFont(i)?;
                // (the bold and oblique DirectWrite makes up from a face read the same tables as the face itself: once is enough, and
                // it took three quarters of the time)
                if font.GetSimulations() != DWRITE_FONT_SIMULATIONS_NONE {
                    continue;
                }
                let face = font.CreateFontFace()?;
                faces += 1;
                for text in texts {
                    let wide: Vec<u16> = text.encode_utf16().collect();
                    // shaping: the font's layout tables (GSUB, GPOS, kerning), as the text system lays out a line (the same at
                    // every size: once, at the first)
                    let size = sizes.first().copied().unwrap_or(12.0);
                    let format = factory.CreateTextFormat(PCWSTR(name.as_ptr()), &collection, font.GetWeight(), font.GetStyle(), font.GetStretch(), size, w!("en-us"))?;
                    let layout = factory.CreateTextLayout(&wide, &format, 100_000.0, 10_000.0)?;
                    let mut metrics = DWRITE_TEXT_METRICS::default();
                    layout.GetMetrics(&mut metrics)?;
                    let points: Vec<u32> = text.chars().map(u32::from).collect();
                    let mut glyphs = vec![0u16; points.len()];
                    face.GetGlyphIndices(points.as_ptr(), points.len() as u32, glyphs.as_mut_ptr())?;
                    glyphs.sort_unstable();
                    glyphs.dedup();
                    for &glyph in &glyphs {
                        for &size in sizes {
                            rasterize(factory, &face, glyph, size);
                        }
                    }
                }
            }
        }
        Ok(faces)
    }
}

/// One glyph drawn as the text system draws it (in ClearType: grey antialiasing reads the same outline and runs the same hinting, and
/// drawing both doubled the check's time, 95 to 220 ms for a font then). A failure to draw is no failure of the check: only a crash or
/// a hang is what the check is for.
unsafe fn rasterize(factory: &IDWriteFactory5, face: &IDWriteFontFace, glyph: u16, size: f32) {
    let advance = 0.0f32;
    let offset = DWRITE_GLYPH_OFFSET::default();
    let run = DWRITE_GLYPH_RUN {
        fontFace: ManuallyDrop::new(Some(face.clone())),
        fontEmSize: size,
        glyphCount: 1,
        glyphIndices: &glyph,
        glyphAdvances: &advance,
        glyphOffsets: &offset,
        isSideways: false.into(),
        bidiLevel: 0,
    };
    for (mode, texture) in [(DWRITE_TEXT_ANTIALIAS_MODE_CLEARTYPE, DWRITE_TEXTURE_CLEARTYPE_3x1)] {
        let analysis = unsafe {
            factory.CreateGlyphRunAnalysis(&run, None, DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC, DWRITE_MEASURING_MODE_NATURAL, DWRITE_GRID_FIT_MODE_DEFAULT, mode, 0.0, 0.0)
        };
        let Ok(analysis) = analysis else { continue };
        let Ok(r) = (unsafe { analysis.GetAlphaTextureBounds(texture) }) else { continue };
        let (w, h) = (i64::from(r.right) - i64::from(r.left), i64::from(r.bottom) - i64::from(r.top));
        if w <= 0 || h <= 0 || w * h > MAX_GLYPH_PIXELS {
            continue;
        }
        let per_pixel = if texture == DWRITE_TEXTURE_CLEARTYPE_3x1 { 3 } else { 1 };
        let mut pixels = vec![0u8; (w * h) as usize * per_pixel];
        let _ = unsafe { analysis.CreateAlphaTexture(texture, &r, &mut pixels) };
    }
    // (the run's face is ours to release: the struct holds it in a ManuallyDrop)
    drop(ManuallyDrop::into_inner(run.fontFace));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A system font loads and draws; a file that is no font is an error, never a panic.
    #[test]
    fn a_font_is_drawn_and_a_file_that_is_none_is_an_error() {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        if let Ok(data) = std::fs::read(std::path::Path::new(&windir).join(r"Fonts\arial.ttf")) {
            // (one face in the file; the bold and oblique DirectWrite simulates from it are not counted)
            assert_eq!(probe(&data, &["The quick brown fox, Çç Ğğ İı Şş 0123"], &[12.0, 72.0]).unwrap(), 1);
        }
        assert!(probe(b"this is not a font at all", &["abc"], &[12.0]).is_err());
        assert!(probe(&[], &["abc"], &[12.0]).is_err());
        let mut cut = b"\x00\x01\x00\x00\x00\x10".to_vec();
        cut.resize(400, 0);
        assert!(probe(&cut, &["abc"], &[12.0]).is_err());
    }
}
