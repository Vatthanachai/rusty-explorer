use std::ops::Range;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle};
use gpui_kit::{
    AbsoluteLength, AnyElement, App, Bounds, ContentMask, Context, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId,
    IntoElement, KeyDownEvent, LayoutId, Pixels, Point, SharedString, Size, TextRun, Window, component::input::InputState, fill, point, px, size,
};
use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};
use unicode_segmentation::UnicodeSegmentation;

pub fn display_text(text: &str) -> String {
    if text.starts_with('\u{2067}') && text.ends_with('\u{2069}') {
        return text.to_owned();
    }
    if first_strong_is_rtl(text) {
        format!("\u{2067}{text}\u{2069}")
    } else {
        text.to_owned()
    }
}

/// The hint of an empty text box. The box puts its caret where the hint's first letter is drawn: in Hebrew, Arabic or Persian that
/// is inside the hint, at the right, while what is typed starts at the left. A left-to-right mark and a hair space before the hint give
/// the caret its place at the left (the mark alone does not: DirectWrite has no glyph for it); the hint keeps its own direction
/// behind them (between RLE and PDF). In a mirrored window what is typed starts at the right as well, so the hint is left as it is.
pub fn hint(text: impl AsRef<str>) -> SharedString {
    let text = text.as_ref();
    if first_strong_is_rtl(text) && !mirrored() { format!("\u{200E}\u{200A}\u{202B}{text}\u{202C}").into() } else { text.to_owned().into() }
}

/// Whether the windows are laid out from the right: the interface's language is Hebrew, Arabic or Persian.
pub fn mirrored() -> bool {
    is_rtl_language(crate::i18n::active().code())
}

/// Whether the interface language `code` is written from the right.
pub fn is_rtl_language(code: &str) -> bool {
    ["ar", "he-IL", "fa-IR"].contains(&code)
}

/// Lays `window` out in the language's direction. Called at the start of its root view's render, so that a language chosen in
/// Settings turns the window at once. The dock, the desktop, the screenshot tool and DirectLook do not call it: they work out
/// places on the screen themselves.
pub fn set_direction(window: &mut Window) {
    window.set_right_to_left(mirrored());
}

/// `x`, of the pointer over a strip `width` wide from `left`, as if the strip ran from the left: a slider's or a scroll bar's share is
/// counted from the side the strip starts at.
pub fn along(x: f32, left: f32, width: f32) -> f32 {
    along_in(x, left, width, mirrored())
}

fn along_in(x: f32, left: f32, width: f32, mirrored: bool) -> f32 {
    if mirrored { 2. * left + width - x } else { x }
}

/// How much wider a column gets when its edge is dragged `dx` pixels to the right.
pub fn growth(dx: f32) -> f32 {
    if mirrored() { -dx } else { dx }
}

/// An arrow key by what it means along a row: in a mirrored window the next item is at the left.
pub fn key(key: &str) -> &str {
    match key {
        "left" if mirrored() => "right",
        "right" if mirrored() => "left",
        _ => key,
    }
}

/// An icon that points along a row (back, forward, open), pointing the right way in a mirrored window.
pub fn facing(icon: L) -> L {
    if !mirrored() {
        return icon;
    }
    match icon {
        L::ArrowLeft => L::ArrowRight,
        L::ArrowRight => L::ArrowLeft,
        L::ChevronLeft => L::ChevronRight,
        L::ChevronRight => L::ChevronLeft,
        L::PanelLeft => L::PanelRight,
        L::PanelRight => L::PanelLeft,
        other => other,
    }
}

/// A value in Latin letters and digits (a version, a path) inside a sentence of the interface: kept together and read from the left,
/// where a right-to-left sentence put its parts in the other order ("beta.2 · 27.12.2026 -1.3.0"). Embedded, as
/// rf-core does with a size: DirectWrite takes no notice of isolates.
pub fn isolated(value: &str) -> String {
    if mirrored() { format!("\u{202A}{value}\u{202C}\u{200F}") } else { value.to_owned() }
}

/// The vertical scroll bar of `handle`'s box, at the end of its rows: the right, or the left in a mirrored window (the toolkit puts it at
/// the right of the box it is given, so there it is given a strip at the left).
pub fn scrollbar<H: ScrollbarHandle + Clone>(handle: &H) -> Scrollbar {
    Scrollbar::vertical(&RowEnd(handle.clone()))
}

#[derive(Clone)]
struct RowEnd<H>(H);

impl<H: ScrollbarHandle> ScrollbarHandle for RowEnd<H> {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        let mut bounds = self.0.viewport_bounds();
        if mirrored() {
            // (the toolkit's track is as wide)
            bounds.size.width = bounds.size.width.min(px(16.));
        }
        bounds
    }

    fn offset(&self) -> Point<Pixels> {
        self.0.offset()
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.0.set_offset(offset);
    }

    fn content_size(&self) -> Size<Pixels> {
        self.0.content_size()
    }

    fn start_drag(&self) {
        self.0.start_drag();
    }

    fn end_drag(&self) {
        self.0.end_drag();
    }
}

/// `child` laid out from the left also in a mirrored window: a file's own text, a film's time line, the convert ring.
pub fn left_to_right(child: impl IntoElement) -> LeftToRight {
    LeftToRight(child.into_any_element())
}

pub struct LeftToRight(AnyElement);

impl IntoElement for LeftToRight {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for LeftToRight {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (window.with_right_to_left(false, |window| self.0.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        window.with_right_to_left(false, |window| self.0.prepaint(window, cx));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        window.with_right_to_left(false, |window| self.0.paint(window, cx));
    }
}

pub fn handle_key_down<T: 'static>(
    state: &Entity<InputState>,
    ev: &KeyDownEvent,
    cx: &mut Context<T>,
) {
    let modifiers = &ev.keystroke.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform {
        return;
    }

    let key = match ev.keystroke.key.as_str() {
        "left" => VisualDirection::Left,
        "right" => VisualDirection::Right,
        _ => return,
    };
    let text = state.read(cx).value();
    let Some((range, reversed)) = move_selection(
        &text,
        state.read(cx).selected_range(),
        state.read(cx).cursor(),
        state.read(cx).is_selection_reversed(),
        key,
        modifiers.shift,
    ) else {
        return;
    };

    state.update(cx, |input, cx| {
        input.set_selected_range_with_direction(range, reversed, cx)
    });
    cx.stop_propagation();
}

#[derive(Clone, Copy)]
enum VisualDirection {
    Left,
    Right,
}

pub fn first_strong_is_rtl(text: &str) -> bool {
    text.chars()
        .find_map(|c| match bidi_class(c) {
            BidiClass::R | BidiClass::AL => Some(true),
            BidiClass::L => Some(false),
            _ => None,
        })
        .unwrap_or(false)
}

pub fn has_rtl(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(bidi_class(c), BidiClass::R | BidiClass::AL))
}

fn visual_boundaries(text: &str) -> Vec<usize> {
    let base_level = if first_strong_is_rtl(text) {
        Level::rtl()
    } else {
        Level::ltr()
    };
    let bidi = BidiInfo::new(text, Some(base_level));
    if bidi.paragraphs.is_empty() {
        return vec![0];
    }
    let mut boundaries = Vec::with_capacity(text.len() + 1);
    for paragraph in &bidi.paragraphs {
        let mut line_end = paragraph.range.end;
        while line_end > paragraph.range.start {
            let Some(ch) = text[paragraph.range.start..line_end].chars().next_back() else {
                break;
            };
            if bidi_class(ch) == BidiClass::B {
                line_end -= ch.len_utf8();
            } else {
                break;
            }
        }
        let line_range = paragraph.range.start..line_end;
        if line_range.is_empty() {
            if boundaries.last() != Some(&line_range.start) {
                boundaries.push(line_range.start);
            }
            continue;
        }
        let levels = bidi.reordered_levels(paragraph, line_range.clone());
        let para_text = &text[line_range.clone()];
        let graphemes: Vec<(usize, usize, Level)> = para_text
            .grapheme_indices(true)
            .map(|(rel_start, grapheme)| {
                let start = line_range.start + rel_start;
                (start, start + grapheme.len(), levels[start])
            })
            .collect();
        let g_levels: Vec<Level> = graphemes.iter().map(|(_, _, level)| *level).collect();
        let order = BidiInfo::reorder_visual(&g_levels);

        for index in order {
            let (start, end, level) = graphemes[index];
            let pair = if level.is_rtl() {
                [end, start]
            } else {
                [start, end]
            };
            for boundary in pair {
                if boundaries.last() != Some(&boundary) {
                    boundaries.push(boundary);
                }
            }
        }
    }
    if boundaries.is_empty() {
        boundaries.push(0);
    }
    boundaries
}

fn move_selection(
    text: &str,
    range: Range<usize>,
    cursor: usize,
    reversed: bool,
    direction: VisualDirection,
    extend: bool,
) -> Option<(Range<usize>, bool)> {
    if !has_rtl(text) {
        return None;
    }

    let boundaries = visual_boundaries(text);
    let step = match direction {
        VisualDirection::Left => -1isize,
        VisualDirection::Right => 1,
    };

    if !extend && !range.is_empty() {
        let edge = boundaries
            .iter()
            .enumerate()
            .filter(|(_, offset)| range.start <= **offset && **offset <= range.end)
            .map(|(position, offset)| (position, *offset));
        let edge = match step {
            -1 => edge.min_by_key(|(position, _)| *position),
            _ => edge.max_by_key(|(position, _)| *position),
        }
        .map(|(_, offset)| offset)
        .unwrap_or(cursor);
        return Some((edge..edge, false));
    }

    let positions: Vec<usize> = boundaries
        .iter()
        .enumerate()
        .filter_map(|(i, offset)| (*offset == cursor).then_some(i))
        .collect();
    let position = if step < 0 {
        positions.iter().rev().copied().find(|i| *i > 0)
    } else {
        positions
            .iter()
            .copied()
            .find(|i| *i + 1 < boundaries.len())
    };
    let next = position
        .and_then(|i| i.checked_add_signed(step))
        .map(|i| boundaries[i])
        .unwrap_or(cursor);

    let anchor = if extend {
        if range.is_empty() {
            cursor
        } else if reversed {
            range.end
        } else {
            range.start
        }
    } else {
        next
    };
    let (start, end) = if extend {
        (anchor.min(next), anchor.max(next))
    } else {
        (next, next)
    };
    Some((start..end, extend && next < anchor))
}

/// The selection of a text box whose text has right-to-left letters, drawn by us (see [`selection_spans`]).
///
/// gpui-base paints a selection as one band from the x of its first byte to the x of its last (`layout_range_corners`,
/// through `x_for_index`). In right-to-left text reading order runs the other way on the screen, so F2 on
/// "מסמך חדש 2.png" lit only the "מ" beside ".png" although the whole name was selected (typing replaced all of it).
/// This wraps the box: under it, the selected letters are lit where they are drawn, and the toolkit's band is made clear
/// for that frame. Boxes without right-to-left letters are left to the toolkit as before.
pub fn selection<E: IntoElement>(state: &Entity<InputState>, font_size: impl Into<AbsoluteLength>, input: E) -> RtlSelection {
    RtlSelection { state: state.clone(), font_size: font_size.into(), child: input.into_any_element() }
}

pub struct RtlSelection {
    state: Entity<InputState>,
    /// The box's text size (the kit's box takes the size given to it, which its parent does not see).
    font_size: AbsoluteLength,
    child: AnyElement,
}

impl IntoElement for RtlSelection {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for RtlSelection {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        // (the box's own layout: this element adds none; its text as in the list, whose names are laid out from the left)
        (gpui_kit::with_lines_as_typed(|| self.child.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        gpui_kit::with_lines_as_typed(|| self.child.prepaint(window, cx));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        // (after the box's prepaint, which placed its text for this frame, and before its paint, so the band lies under the letters)
        if let Some((bands, view)) = gpui_kit::with_lines_as_typed(|| self.bands(window, cx)) {
            let color = gpui_kit::component::theme::Theme::global(cx).selection;
            // (a long name scrolled in its box: only the part inside the box)
            window.with_content_mask(Some(ContentMask { bounds: view }), |window| {
                for band in bands {
                    window.paint_quad(fill(band, color));
                }
            });
            let style = kit_input_style(Hsla { a: 0.001, ..color }, cx);
            self.state.update(cx, |s, _| s.set_editor_style(style));
        }
        gpui_kit::with_lines_as_typed(|| self.child.paint(window, cx));
    }
}

impl RtlSelection {
    /// Where the selected letters are drawn, in window coordinates, and the box's text area; `None` leaves the
    /// selection to the toolkit.
    fn bands(&self, window: &mut Window, cx: &App) -> Option<(Vec<Bounds<Pixels>>, Bounds<Pixels>)> {
        let s = self.state.read(cx);
        let text = s.value();
        let range = s.selected_range();
        // (the toolkit shows a selection only in the active window and while the box or its menu has the keyboard)
        if range.is_empty() || !has_rtl(&text) || !window.is_window_active() || !s.has_selection_focus(window, cx) {
            return None;
        }
        // The caret of this frame gives the line's place (scroll and alignment included): the toolkit puts it at the
        // line's origin plus `x_for_index(cursor)` of the same shaped line.
        let caret = s.prepaint_caret_geometry()?;
        let style = window.text_style();
        let run = TextRun { len: text.len(), font: style.font(), color: style.color, background_color: None, underline: None, strikethrough: None };
        let font_size = self.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(text, font_size, &[run], None);
        let origin_x = caret.cursor_bounds().left() - line.x_for_index(s.cursor());
        let top = caret.cursor_bounds().center().y - caret.line_height() / 2.;
        let glyphs = line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| (g.index, g.position.x)));
        let bands = selection_spans(glyphs, line.width, range)
            .into_iter()
            .map(|span| Bounds::new(point(origin_x + span.start, top), size(span.end - span.start, caret.line_height())))
            .collect();
        Some((bands, caret.input_bounds()))
    }
}

/// The style gpui-component's `Input` gives its box on every render (gpui-component 0.9.0, `input.rs`), with another
/// selection colour: gpui-base offers no way to read the style back, only to set all of it.
fn kit_input_style(selection: Hsla, cx: &App) -> gpui_kit::base::input::InputEditorStyle {
    let t = gpui_kit::component::theme::Theme::global(cx);
    let hl = &t.highlight_theme;
    gpui_kit::base::input::InputEditorStyle {
        foreground: t.foreground,
        muted_foreground: t.muted_foreground,
        background: hl.style.editor_background.unwrap_or_else(|| t.input_background()),
        border: t.border,
        selection,
        caret: t.caret,
        diagnostics: gpui_kit::base::input::DiagnosticColors {
            error: hl.style.status.error(cx),
            warning: hl.style.status.warning(cx),
            info: hl.style.status.info(cx),
            hint: hl.style.status.hint(cx),
        },
        highlight_styles: hl.clone(),
        editor_invisible: hl.style.editor_invisible,
        editor_active_line: hl.style.editor_active_line,
        editor_gutter_background: hl.style.editor_gutter_background,
        // (a one-line box has nothing to fold)
        fold_icon_renderer: None,
    }
}

/// The x ranges (from the line's origin) where the glyphs of the byte range `range` are drawn, left to right, joined
/// where they touch.
///
/// `glyphs` are the shaped line's (byte index, left x) pairs. A glyph reaches to the next glyph's left edge on the
/// screen, or to the line's end: in a right-to-left run the shaper gives each glyph's left edge too, so this holds in
/// both directions without knowing the runs' levels.
fn selection_spans(glyphs: impl Iterator<Item = (usize, Pixels)>, width: Pixels, range: Range<usize>) -> Vec<Range<Pixels>> {
    let glyphs: Vec<(usize, Pixels)> = glyphs.collect();
    let mut edges: Vec<Pixels> = glyphs.iter().map(|(_, x)| *x).collect();
    edges.push(width);
    edges.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    edges.dedup();
    let mut spans: Vec<Range<Pixels>> = glyphs
        .iter()
        .filter(|(index, _)| range.contains(index))
        .map(|(_, x)| *x..edges.iter().copied().find(|e| e > x).unwrap_or(width))
        .filter(|span| span.end > span.start)
        .collect();
    spans.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
    let mut joined: Vec<Range<Pixels>> = Vec::with_capacity(spans.len());
    for span in spans {
        match joined.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => joined.push(span),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::px;

    /// (byte index, left x) of a line drawn with every glyph 10 px wide, given in the order the shaper lists them.
    fn line(order: &[usize]) -> Vec<(usize, Pixels)> {
        order.iter().enumerate().map(|(i, ix)| (*ix, px(10. * i as f32))).collect()
    }

    #[test]
    fn a_right_to_left_name_is_lit_where_its_letters_are_drawn() {
        // "אבג.png": the shaper lists the Hebrew run in reading order with its x running right to left
        // (bytes 0, 2, 4 drawn at 20, 10, 0), then ".png" left to right
        let glyphs = vec![(0, px(20.)), (2, px(10.)), (4, px(0.)), (6, px(30.)), (7, px(40.)), (8, px(50.)), (9, px(60.))];
        // the name without its extension: all three letters, one band (the toolkit drew only the "א", 20..30)
        assert_eq!(selection_spans(glyphs.clone().into_iter(), px(70.), 0..6), vec![px(0.)..px(30.)]);
        // one letter in the middle: where it is drawn
        assert_eq!(selection_spans(glyphs.clone().into_iter(), px(70.), 2..4), vec![px(10.)..px(20.)]);
        // the last letter and the extension, side by side in reading order but apart on the screen: two bands
        assert_eq!(selection_spans(glyphs.into_iter(), px(70.), 4..10), vec![px(0.)..px(10.), px(30.)..px(70.)]);
    }

    #[test]
    fn a_left_to_right_name_keeps_one_band_from_start_to_end() {
        let glyphs = line(&[0, 1, 2, 3, 4, 5]);
        assert_eq!(selection_spans(glyphs.clone().into_iter(), px(60.), 0..3), vec![px(0.)..px(30.)]);
        // the last glyph reaches the line's end
        assert_eq!(selection_spans(glyphs.into_iter(), px(60.), 4..6), vec![px(40.)..px(60.)]);
    }

    #[test]
    fn a_selection_split_by_the_screen_order_gives_two_bands() {
        // "ab אב": bytes 3 and 5 are drawn in the reverse order, a selection of "b א" lies in two places
        let glyphs = vec![(0, px(0.)), (1, px(10.)), (2, px(20.)), (3, px(40.)), (5, px(30.))];
        assert_eq!(selection_spans(glyphs.into_iter(), px(50.), 1..5), vec![px(10.)..px(30.), px(40.)..px(50.)]);
    }

    #[test]
    fn isolates_only_rtl_first_strong_display_text() {
        assert_eq!(display_text("سلام"), "\u{2067}سلام\u{2069}");
        assert_eq!(display_text("\u{2067}سلام\u{2069}"), "\u{2067}سلام\u{2069}");
        assert_eq!(display_text("Folder سلام"), "Folder سلام");
        assert_eq!(display_text("123 سلام"), "\u{2067}123 سلام\u{2069}");
    }

    #[test]
    fn horizontal_caret_moves_in_visual_order_for_rtl_and_mixed_text() {
        let arabic = "ابت";
        assert_eq!(visual_boundaries(arabic), vec![arabic.len(), 4, 2, 0]);
        assert_eq!(
            move_selection(
                arabic,
                arabic.len()..arabic.len(),
                arabic.len(),
                false,
                VisualDirection::Right,
                false
            ),
            Some((4..4, false))
        );

        let mixed = "a אב";
        let boundaries = visual_boundaries(mixed);
        assert_eq!(boundaries.first(), Some(&0));
        assert!(
            boundaries
                .iter()
                .all(|offset| mixed.is_char_boundary(*offset))
        );
        assert!(move_selection(mixed, 0..0, 0, false, VisualDirection::Right, false).is_some());

        let combining = "שָ";
        assert_eq!(visual_boundaries(combining), vec![combining.len(), 0]);

        // Multi-paragraph RTL text must keep each paragraph in logical top-to-bottom order
        // without duplicating newline offsets or inverting paragraph 2 ahead of paragraph 1.
        let multiline = "ابت\nجحخ";
        assert_eq!(visual_boundaries(multiline), vec![6, 4, 2, 0, 13, 11, 9, 7]);
    }

    /// Only the right-to-left languages turn the window, with the arrow keys, the icons and the pointer's share of a strip.
    #[test]
    fn a_right_to_left_language_mirrors_the_window() {
        // (this thread's language only; the lock is for the words rf-core formats, which are the process's)
        let _language = crate::i18n::hold_language();
        for (code, on) in [("he-IL", true), ("ar", true), ("fa-IR", true), ("en", false), ("tr", false), ("de-DE", false)] {
            crate::i18n::set(crate::i18n::Lang::from_code(code));
            assert_eq!(mirrored(), on, "{code}");
            assert_eq!([key("left"), key("right"), key("down")], if on { ["right", "left", "down"] } else { ["left", "right", "down"] });
            assert_eq!(facing(L::ArrowLeft).path(), if on { L::ArrowRight } else { L::ArrowLeft }.path());
            assert_eq!(facing(L::Copy).path(), L::Copy.path());
            assert_eq!(growth(5.), if on { -5. } else { 5. });
            assert_eq!(isolated("1.3.0"), if on { "\u{202A}1.3.0\u{202C}\u{200F}" } else { "1.3.0" });
        }
        crate::i18n::set(crate::i18n::Lang::Tr);
        // a strip 200 wide from 100: its start is the right end when mirrored
        assert_eq!([along_in(300., 100., 200., true), along_in(150., 100., 200., true), along_in(150., 100., 200., false)], [100., 250., 150.]);
    }

    #[test]
    fn shift_and_selection_keep_the_active_caret_endpoint() {
        let text = "אב";
        let (range, reversed) =
            move_selection(text, 0..0, 0, false, VisualDirection::Left, true).unwrap();
        assert_eq!(range, 0..2);
        assert!(!reversed);

        let (collapsed, reversed) =
            move_selection(text, 0..2, 2, false, VisualDirection::Left, false).unwrap();
        assert_eq!(collapsed, 2..2);
        assert!(!reversed);
    }
}
