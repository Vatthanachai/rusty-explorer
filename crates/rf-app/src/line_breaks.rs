//! Tests of where GPUI breaks lines (our change in vendor/gpui-pre): they fail if an update of GPUI loses it.

use gpui_kit::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineFragment, LineLayout, NoopTextSystem, Pixels, PlatformTextSystem,
    RenderGlyphParams, ShapedGlyph, ShapedRun, Size, TextRenderingMode, TextRun, TextSystem, WindowTextSystem, font, point, px,
};
use std::borrow::Cow;
use std::sync::Arc;

/// `text` in lines of `width` characters, with a text system whose characters are all equally wide.
fn lines(text: &str, width: usize) -> Vec<&str> {
    let system = Arc::new(TextSystem::new(Arc::new(NoopTextSystem::new())));
    let mut wrapper = system.line_wrapper(font("any"), px(10.));
    // (600/1000 of the size is one character there)
    let ends: Vec<usize> = wrapper.wrap_line(&[LineFragment::text(text)], px(6. * width as f32 + 1.), Default::default()).map(|b| b.ix).collect();
    let mut from = 0;
    let mut out = Vec::new();
    for end in ends.into_iter().chain([text.len()]) {
        out.push(&text[from..end]);
        from = end;
    }
    out
}

#[test]
fn thai_breaks_between_words() {
    assert_eq!(lines("ผู้ใช้สามารถเปิดโฟลเดอร์งานได้", 14), ["ผู้ใช้สามารถ", "เปิดโฟลเดอร์", "งานได้"]);
    // the phrase after a space begins on the same line, where it used to move to the next one whole
    assert_eq!(lines("แอป เปิดโฟลเดอร์", 10), ["แอป เปิด", "โฟลเดอร์"]);
}

/// Lao, Khmer and Burmese are written without spaces between words as well, and have dictionaries of their own.
#[test]
fn lao_khmer_and_burmese_break_between_words() {
    // open | file | new
    assert_eq!(lines("ເປີດເອກະສານໃໝ່", 11), ["ເປີດເອກະສານ", "ໃໝ່"]);
    assert_eq!(lines("ເປີດເອກະສານໃໝ່", 9), ["ເປີດ", "ເອກະສານ", "ໃໝ່"]);
    assert_eq!(lines("បើកឯកសារថ្មី", 8), ["បើកឯកសារ", "ថ្មី"]);
    assert_eq!(lines("បើកឯកសារថ្មី", 7), ["បើក", "ឯកសារ", "ថ្មី"]);
    // computer | (object) | open
    assert_eq!(lines("ကွန်ပျူတာကိုဖွင့်", 12), ["ကွန်ပျူတာကို", "ဖွင့်"]);
}

#[test]
fn a_word_longer_than_the_line_is_still_cut() {
    assert!(lines("โฟลเดอร์", 4).len() > 1);
}

#[test]
fn other_text_breaks_as_before() {
    assert_eq!(lines("open the folder", 9), ["open the ", "folder"]);
    assert_eq!(lines("เปิด file.txt", 9), ["เปิด ", "file.txt"]);
}

/// A text system that places letters as the systems' own do: every letter 10 wide, the parts of a line in their order on the
/// screen by Unicode's rules for a left-to-right line. `falling`: the letters of a right-to-left part come in reading order,
/// from the right (DirectWrite); otherwise from the left (Linux).
struct Shaper {
    falling: bool,
}

impl PlatformTextSystem for Shaper {
    fn add_fonts(&self, _: Vec<Cow<'static, [u8]>>) -> gpui_kit::Result<()> {
        Ok(())
    }
    fn all_font_names(&self) -> Vec<String> {
        NoopTextSystem::new().all_font_names()
    }
    fn font_id(&self, f: &Font) -> gpui_kit::Result<FontId> {
        NoopTextSystem::new().font_id(f)
    }
    fn font_metrics(&self, f: FontId) -> FontMetrics {
        NoopTextSystem::new().font_metrics(f)
    }
    fn typographic_bounds(&self, f: FontId, g: GlyphId) -> gpui_kit::Result<Bounds<f32>> {
        NoopTextSystem::new().typographic_bounds(f, g)
    }
    fn advance(&self, f: FontId, g: GlyphId) -> gpui_kit::Result<Size<f32>> {
        NoopTextSystem::new().advance(f, g)
    }
    fn glyph_for_char(&self, f: FontId, c: char) -> Option<GlyphId> {
        NoopTextSystem::new().glyph_for_char(f, c)
    }
    fn glyph_raster_bounds(&self, p: &RenderGlyphParams) -> gpui_kit::Result<Bounds<DevicePixels>> {
        NoopTextSystem::new().glyph_raster_bounds(p)
    }
    fn rasterize_glyph(&self, p: &RenderGlyphParams, b: Bounds<DevicePixels>) -> gpui_kit::Result<(Size<DevicePixels>, Vec<u8>)> {
        NoopTextSystem::new().rasterize_glyph(p, b)
    }
    fn recommended_rendering_mode(&self, f: FontId, s: Pixels) -> TextRenderingMode {
        NoopTextSystem::new().recommended_rendering_mode(f, s)
    }
    fn layout_line(&self, text: &str, font_size: Pixels, fonts: &[FontRun]) -> LineLayout {
        assert_eq!(fonts.iter().map(|r| r.len).sum::<usize>(), text.len(), "the fonts cover the text");
        let bidi = unicode_bidi::BidiInfo::new(text, Some(unicode_bidi::Level::ltr()));
        let mut runs = Vec::new();
        let mut x = px(0.);
        for para in &bidi.paragraphs {
            let (levels, parts) = bidi.visual_runs(para, para.range.clone());
            for part in parts {
                let rtl = levels[part.start].is_rtl();
                let mut letters: Vec<usize> = text[part.clone()].char_indices().map(|(i, _)| part.start + i).collect();
                if rtl {
                    letters.reverse();
                }
                let mut glyphs = Vec::new();
                for index in letters {
                    glyphs.push(ShapedGlyph { id: GlyphId(1), position: point(x, px(0.)), index, is_emoji: false });
                    if !matches!(text[index..].chars().next(), Some('\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')) {
                        x += px(10.);
                    }
                }
                if rtl && self.falling {
                    glyphs.reverse();
                }
                runs.push(ShapedRun { font_id: FontId(1), glyphs });
            }
        }
        LineLayout { font_size, width: x, ascent: px(8.), descent: px(2.), runs, len: text.len() }
    }
}

/// The rows of `text` as they stand on the screen, letter by letter from the left, in a box of `width` letters. Checks that
/// every letter is drawn inside the box.
fn drawn_rows(text: &str, width: usize, max_lines: Option<usize>, falling: bool) -> Vec<String> {
    let system = WindowTextSystem::new(Arc::new(TextSystem::new(Arc::new(Shaper { falling }))));
    let run = TextRun { len: text.len(), font: font("any"), color: Default::default(), background_color: None, underline: None, strikethrough: None };
    let lines = system.shape_text(text.to_string().into(), px(10.), &[run], Some(px(10. * width as f32)), max_lines).unwrap();
    let line = &lines[0];
    let mut rows = vec![String::new()];
    let mut row_x = px(0.);
    for (run_ix, run) in line.runs().iter().enumerate() {
        for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
            if line.wrap_boundaries().iter().any(|b| (b.run_ix, b.glyph_ix) == (run_ix, glyph_ix)) {
                rows.push(String::new());
                row_x = glyph.position.x;
            }
            let x = glyph.position.x - row_x;
            assert!(x >= px(0.) && (max_lines.is_some() || x < px(10. * width as f32)), "a letter of {text:?} is drawn at {x:?}");
            rows.last_mut().unwrap().extend(text[glyph.index..].chars().next());
        }
    }
    rows
}

/// A long Hebrew paragraph lost most of its text on Windows, and on Linux its rows stood from the last to the first.
#[test]
fn a_right_to_left_paragraph_wraps_in_reading_order() {
    let back = |s: &str| s.chars().rev().collect::<String>();
    for falling in [true, false] {
        assert_eq!(drawn_rows("אבג דהו זחט יכל.", 8, None, falling), [back("אבג דהו"), back("זחט יכל.")]);
        assert_eq!(drawn_rows("ابت ثجح خدذ", 7, None, falling), [back("ابت ثجح"), back("خدذ")]);
        // a Latin name keeps its own direction, and the words after it go on to its left
        assert_eq!(drawn_rows("אבג דהו zip זח טי", 11, None, falling), ["zip והד גבא", "יט חז"]);
        // a word longer than the row is cut
        assert_eq!(drawn_rows("אבגדהוזחט", 5, None, falling), [back("אבגדה"), back("וזחט")]);
        // a left-to-right sentence with a Hebrew name in it
        assert_eq!(drawn_rows("open the אבג דהו folder", 12, None, falling), ["open the גבא", "והד folder"]);
        // no more rows than asked for
        assert_eq!(drawn_rows("אבג דהו זחט יכל", 4, Some(2), falling).len(), 2);
        // what fits stays one line
        assert_eq!(drawn_rows("open אבג", 8, None, falling).len(), 1);
    }
}
