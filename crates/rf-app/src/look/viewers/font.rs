//! Font files (TTF, OTF, TTC): the family drawn at several sizes with a pangram, Turkish
//! letters and digits, plus its name, style and glyph count. The font is loaded into this
//! process only (not installed).

use std::borrow::Cow;

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::look::viewer::{Prepared, Probe, Viewer};

const EXTENSIONS: &[&str] = &["ttf", "otf", "ttc", "otc"];
const SIZES: &[f32] = &[12.0, 18.0, 24.0, 36.0, 48.0, 72.0];
/// The size of the alphabet line.
const ALPHABET_SIZE: f32 = 28.0;
const ALPHABET: &str = "AaBbCcÇçDdEeFfGgĞğHhIıİiJjKkLlMmNnOoÖöPpRrSsŞşTtUuÜüVvYyZz 0123456789";
const PANGRAM: &str = "Pijamalı hasta yağız şoföre çabucak güvendi. The quick brown fox jumps over the lazy dog.";
/// What the viewer draws in the font, for the look helper's check (`look_proc::font_check`).
pub(crate) const SAMPLES: &[&str] = &[ALPHABET, PANGRAM];

/// Whether the viewer takes a file of this (lowercase) extension.
pub(crate) fn handles_ext(ext: &str) -> bool {
    EXTENSIONS.contains(&ext)
}

/// The sizes the helper checks the font at: the viewer's, on a screen at 100% and at 200%.
pub(crate) fn probe_sizes() -> Vec<f32> {
    SIZES.iter().chain([&ALPHABET_SIZE]).flat_map(|s| [*s, s * 2.0]).collect()
}

#[derive(Default)]
pub struct FontViewer {
    view: Option<Entity<FontView>>,
}

/// The font, read on a background thread: up to 256 MB read and parsed on the window's thread held the window still (plan
/// item 3, docs/hardening-plan.th.md). It is handed to the text system on the window's thread, which that needs.
struct FontView {
    /// None while the file is being read.
    info: Option<Result<FontInfo, String>>,
}

struct FontInfo {
    family: SharedString,
    style: String,
    glyphs: u16,
}

/// Family and style names (English where the font has several), and the glyph count.
fn read_info(data: &[u8]) -> Option<FontInfo> {
    // ttf-parser 0.25 walks the table directory with a 16-bit index that it steps past the last entry (`LazyArrayIter16`,
    // "TODO: check"): a font that says it has 65 535 tables, and is long enough to hold them (a 1 MB font is), panicked in a
    // debug build (the fuzz test below). No real font has more than a few dozen tables.
    let font = if data.starts_with(b"ttcf") { u32::from_be_bytes(data.get(12..16)?.try_into().ok()?) as usize } else { 0 };
    if data.get(font + 4..font + 6)? == [0xFF, 0xFF] {
        return None;
    }
    let face = ttf_parser::Face::parse(data, 0).ok()?;
    let name = |ids: &[u16]| {
        for id in ids {
            let mut fallback = None;
            for n in face.names().into_iter().filter(|n| n.name_id == *id) {
                if let Some(s) = n.to_string() {
                    if n.language_id == 0x0409 {
                        return Some(s);
                    }
                    fallback.get_or_insert(s);
                }
            }
            if fallback.is_some() {
                return fallback;
            }
        }
        None
    };
    let family = name(&[ttf_parser::name_id::TYPOGRAPHIC_FAMILY, ttf_parser::name_id::FAMILY])?;
    let style = name(&[ttf_parser::name_id::TYPOGRAPHIC_SUBFAMILY, ttf_parser::name_id::SUBFAMILY]).unwrap_or_default();
    Some(FontInfo { family: family.into(), style, glyphs: face.number_of_glyphs() })
}

impl Viewer for FontViewer {
    fn name(&self) -> &'static str {
        "font"
    }
    fn priority(&self) -> i32 {
        -4
    }
    fn can_handle(&self, f: &Probe) -> bool {
        f.is_file() && handles_ext(&f.ext)
    }
    fn prepare(&mut self, f: &Probe, cx: &mut App) -> Prepared {
        let path = f.path.clone();
        self.view = Some(cx.new(|cx| {
            let task = cx.background_spawn(async move {
                let data = super::read_whole(&path)?;
                let info = read_info(&data).ok_or_else(|| crate::t!("Yazı tipi okunamadı").to_string())?;
                // DirectWrite (Windows' font reader, not our code) loads and draws the font in the look helper first: a font that
                // makes it crash or hang ends the helper, not DirectLook (hardening plan, item 3)
                match crate::look_proc::font_check(&path, &data) {
                    crate::look_proc::FontCheck::Passed | crate::look_proc::FontCheck::NoHelper => {}
                    crate::look_proc::FontCheck::Unreadable => return Err(crate::t!("Yazı tipi okunamadı").to_string()),
                    crate::look_proc::FontCheck::Refused => {
                        return Err(crate::t!("Windows'un yazı tipi okuyucusu bu dosyada durdu; dosya bozuk olabilir.").to_string());
                    }
                }
                Ok::<_, String>((data, info))
            });
            cx.spawn(async move |this, cx| {
                let read = task.await;
                let _ = this.update(cx, |v: &mut FontView, cx| {
                    v.info = Some(read.and_then(|(data, info)| cx.text_system().add_fonts(vec![Cow::Owned(data)]).map(|_| info).map_err(|e| e.to_string())));
                    cx.notify();
                });
            })
            .detach();
            FontView { info: None }
        }));
        Prepared::new((900.0, 760.0), super::file_name(&f.path))
    }
    fn render(&mut self, _window: &mut Window, _cx: &mut App) -> AnyElement {
        self.view.as_ref().map_or_else(|| div().into_any_element(), |v| v.clone().into_any_element())
    }
    fn cleanup(&mut self) {
        self.view = None;
    }
}

impl Render for FontView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::Palette::for_window(window);
        let info = match &self.info {
            Some(Ok(info)) => info,
            Some(Err(e)) => return div().size_full().p_4().text_color(p.danger).child(e.clone()).into_any_element(),
            None => return div().size_full().p_6().text_sm().text_color(p.text_secondary).child(crate::t!("Açılıyor…")).into_any_element(),
        };
        let mut col = v_flex()
            .gap_3()
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(info.family.clone()))
                    .child(div().text_sm().text_color(p.text_secondary).child(format!("{} · {} {}", info.style, info.glyphs, crate::t!("glif")))),
            )
            .child(
                div()
                    .font_family(info.family.clone())
                    .text_size(px(ALPHABET_SIZE))
                    .child(ALPHABET),
            );
        for size in SIZES {
            col = col.child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_3()
                    .child(div().w(px(36.)).flex_shrink_0().text_xs().text_color(p.text_tertiary).child(format!("{size}")))
                    .child(
                        div()
                            .font_family(info.family.clone())
                            .text_size(px(*size))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(PANGRAM),
                    ),
            );
        }
        div()
            .id("dl-font")
            .size_full()
            .overflow_y_scroll()
            .bg(p.content_bg)
            .text_color(p.text)
            .p_8()
            .child(col)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_a_system_font() {
        let path = std::path::Path::new(r"C:\Windows\Fonts\segoeui.ttf");
        let Ok(data) = std::fs::read(path) else { return };
        let info = super::read_info(&data).expect("Segoe UI parses");
        assert_eq!(&*info.family, "Segoe UI");
        assert!(info.glyphs > 1000);
    }

    /// Changed fonts read as something or nothing, never panic: the window's thread reads the name before the font goes to
    /// the text system, and a panic there ends the program. Windows' own fonts are the start (skipped where there are none);
    /// the changes go mostly into the table directory and the 'name' table the viewer reads. Fixed seed: a failure repeats.
    #[test]
    fn fuzz_a_changed_font_reads_without_a_panic() {
        let fonts = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).unwrap_or_default();
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as usize
        };
        for name in ["arial.ttf", "segoeui.ttf", "cambria.ttc"] {
            let Ok(src) = std::fs::read(fonts.join(name)) else {
                eprintln!("skipped: no {name}");
                continue;
            };
            assert!(super::read_info(&src).is_some(), "{name} reads before it is changed");
            // where the 'name' table is, from the table directory (a collection's first font)
            let font = if src.starts_with(b"ttcf") { u32::from_be_bytes(src[12..16].try_into().unwrap()) as usize } else { 0 };
            let tables = u16::from_be_bytes(src[font + 4..font + 6].try_into().unwrap()) as usize;
            let name_at = (0..tables)
                .map(|k| font + 12 + k * 16)
                .find(|&r| &src[r..r + 4] == b"name")
                .map_or(0, |r| u32::from_be_bytes(src[r + 8..r + 12].try_into().unwrap()) as usize);
            let mut panics = Vec::new();
            for case in 0..3000 {
                let mut b = src.clone();
                for _ in 0..1 + next(6) {
                    let i = match next(3) {
                        0 => font + next(12 + tables * 16),
                        1 => name_at + next(512),
                        _ => next(b.len()),
                    }
                    .min(b.len() - 1);
                    if next(4) == 0 {
                        let end = (i + 4).min(b.len());
                        b[i..end].fill(0xFF);
                    } else {
                        b[i] = next(256) as u8;
                    }
                }
                if std::panic::catch_unwind(|| super::read_info(&b)).is_err() {
                    panics.push(case);
                }
            }
            assert!(panics.is_empty(), "{name}: {} panics, the first in cases {:?}", panics.len(), &panics[..panics.len().min(10)]);
        }
    }
}
