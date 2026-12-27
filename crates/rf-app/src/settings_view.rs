//! Settings page (Location::Settings), laid out like Files: a navigation column on the left,
//! one page of cards on the right. Every card is one setting: icon, title, optional
//! description, and its control (a switch, a drop-down that opens our Acrylic menu, buttons) —
//! or an expander with child settings.

use std::collections::HashSet;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
#[cfg(windows)]
use gpui_windows::hybrid;

use crate::fluent_menu::{self, Item, Menu, MenuIcon};
use crate::select_box::{Choice, select_box};
use crate::i18n::Lang;
use crate::settings::{
    self, AnimPref, BackdropPref, ClickPref, DatePref, DefaultView, DeletePref, IconThemePref, IdePref, PlaceholderIconsPref, ProgramCommands, RendererPref,
    Settings, StartupPref, ThemePref, UpdateChannel,
};
use crate::settings_nav::{self as nav, Cat, Place, Sub};
use crate::t;
use crate::look::config::LookSettings;
use crate::theme::{self, Palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Appearance,
    Dock,
    Desktop,
    Layout,
    Files,
    FileTypes,
    Actions,
    Tags,
    Look,
    Ferry,
    Search,
    Addons,
    Advanced,
    Speed,
    Organizer,
    About,
}

const PAGES: [(Page, L, &str); 17] = [
    (Page::General, L::Settings, "General"),
    (Page::Appearance, L::Palette, "Appearance"),
    (Page::Dock, L::PanelBottom, "Dock"),
    (Page::Desktop, L::Monitor, "Desktop"),
    (Page::Layout, L::LayoutGrid, "Layout"),
    (Page::Files, L::Folder, "Files and folders"),
    (Page::FileTypes, L::FileType, "File types"),
    (Page::Actions, L::Keyboard, "Actions"),
    (Page::Tags, L::Tag, "Tags"),
    (Page::Look, L::Eye, "DirectLook"),
    (Page::Search, L::Search, "HyperSearch"),
    (Page::Ferry, L::Send, "Ferry"),
    (Page::Addons, L::Package, "Add-ons"),
    (Page::Advanced, L::Wrench, "Advanced"),
    (Page::Speed, L::Gauge, "Speed test"),
    (Page::Organizer, L::WandSparkles, "File organizer"),
    (Page::About, L::Info, "About"),
];

/// The pages that are experimental: marked with a small "Deneysel" pill in the page list and "(deneysel)" in their title. The mark is
/// NOT part of the page name in [`PAGES`], so the search and the translations still know the pages as "Dock" and "Masaüstü".
fn experimental(page: Page) -> bool {
    // (the Dock and the desktop are no longer experimental since 1.0.7)
    matches!(page, Page::Ferry)
}

/// The heading of a page: its name, and "(deneysel)" after it for an experimental page.
fn page_title(page: Page, name: &str) -> String {
    if experimental(page) { format!("{name} ({})", t!("experimental")) } else { name.to_string() }
}

/// The quiet pill next to an experimental page's name in the page list (the same for every such page).
fn experimental_pill(p: &Palette) -> Div {
    div().flex_shrink_0().whitespace_nowrap().px(px(6.)).py(px(1.)).rounded_full().border_1().border_color(p.border).text_size(px(10.)).text_color(p.text_secondary).child(t!("Experimental"))
}

/// Which page is shown and which expanders are open (kept while the app runs).
struct Ui {
    /// Where Settings stands: a category, and a sub-page in it or its list of cards (`settings_nav`).
    at: Place,
    /// The search box's text at the last paint (Back needs to know whether the results are on screen).
    query_now: String,
    /// The query a search result was picked for: its page is shown with the query kept in the box (D1268); Back, or a change of
    /// the query, shows the results again.
    result_for: Option<String>,
    open: HashSet<&'static str>,
    /// The search box above the pages (made at the first draw: it needs a window).
    search: Option<Entity<gpui_kit::component::input::InputState>>,
    /// One focus handle per HyperGlass slider (made at the first draw, kept so the arrow keys have something to be focused on).
    hg_focus: Vec<FocusHandle>,
    /// How wide the Settings pane was at its last paint, logical px (0: not painted yet). The list of pages is drawn as a strip of
    /// icons when the pane is narrow ([`nav_is_strip`]).
    pane_w: f32,
}
impl Global for Ui {}

/// The pane's width under which the list of pages is a strip of icons, and the widths of the list in its two forms.
const NAV_STRIP_BELOW: f32 = 640.0;
const NAV_W: f32 = 232.0;
const NAV_STRIP_W: f32 = 60.0;

/// Whether the list of pages is drawn as a strip of icons: the pane is narrow, and the full list (232 px) would leave the settings
/// themselves a column too thin to read (the user's pictures: the app's sidebar and this list took 464 px of a 736 px window, and the
/// settings had 200). A pane that has not been measured yet gets the full list.
pub(crate) fn nav_is_strip(pane_w: f32) -> bool {
    pane_w > 0.0 && pane_w < NAV_STRIP_BELOW
}

fn ui(cx: &mut App) -> &mut Ui {
    if !cx.has_global::<Ui>() {
        cx.set_global(Ui { at: Place::sub(Sub::GeneralLanguage), query_now: String::new(), result_for: None, open: HashSet::new(), search: None, hg_focus: Vec::new(), pane_w: 0.0 });
    }
    cx.global_mut::<Ui>()
}

/// A setting found while every page is built for the search: its texts and where it is.
#[derive(Debug, Clone, PartialEq)]
struct Found {
    title: String,
    desc: Option<String>,
    sub: Sub,
    /// The expander it is inside (opened when the result is picked).
    expander: Option<&'static str>,
}

thread_local! {
    /// Some while the pages are being built to list their settings (see [`collect`]).
    static COLLECT: std::cell::RefCell<Option<Vec<Found>>> = const { std::cell::RefCell::new(None) };
    static COLLECT_AT: std::cell::Cell<(Sub, Option<&'static str>)> = const { std::cell::Cell::new((Sub::GeneralLanguage, None)) };
}

thread_local! {
    /// The setting a search result was picked for (issue 126): its row is marked, and the page is scrolled to it once.
    static FIND: std::cell::RefCell<Option<FindTarget>> = const { std::cell::RefCell::new(None) };
    /// The settings page's scroll, for that one scroll (set by every [`render`]).
    static PAGE_SCROLL: std::cell::RefCell<Option<ScrollHandle>> = const { std::cell::RefCell::new(None) };
}

struct FindTarget {
    title: String,
    scrolled: bool,
}

thread_local! {
    /// The descriptions opened in full by a click (their settings' titles). Cleared when another page is opened: a page shows its
    /// long descriptions shortened again.
    static DESC_OPEN: std::cell::RefCell<HashSet<String>> = std::cell::RefCell::new(HashSet::new());
}

/// A description this long or shorter is shown whole; a longer one is cut between `DESC_CUT_FROM` and here (the user, 2026-12-07:
/// "the descriptions should not take so much room", with a reasonable and somewhat flexible character limit rather than one line).
const DESC_FULL: usize = 160;
const DESC_CUT_FROM: usize = 120;
/// Less than this would be hidden: the whole text is shown (a click for a few words is not worth it).
const DESC_HIDDEN_MIN: usize = 40;

/// Where a long description is cut, as the length in bytes of the part shown (on a character boundary); `None`: shown whole. At the
/// last sentence end between the 120th and the 160th character, else at the last space there, else at the 160th character.
pub(crate) fn desc_cut(text: &str) -> Option<usize> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let total = chars.len();
    if total <= DESC_FULL {
        return None;
    }
    let sentence = (DESC_CUT_FROM - 1..DESC_FULL)
        .rev()
        .find(|&i| matches!(chars[i].1, '.' | '!' | '?') && chars.get(i + 1).is_some_and(|c| c.1.is_whitespace()))
        .map(|i| i + 1);
    let n = sentence.or_else(|| (DESC_CUT_FROM..=DESC_FULL).rev().find(|&i| chars[i].1.is_whitespace())).unwrap_or(DESC_FULL);
    if total - n < DESC_HIDDEN_MIN {
        return None;
    }
    Some(chars.get(n).map_or(text.len(), |c| c.0))
}

/// The shown part of a cut description: `…` after it when the cut is inside a sentence; none after a full stop (the arrow beside it
/// says there is more).
fn desc_short(text: &str, at: usize) -> String {
    let part = text[..at].trim_end();
    if part.ends_with(['.', '!', '?']) { part.to_string() } else { format!("{part}…") }
}

/// The settings whose description is a warning that must stay whole (what the switch does to Windows' sign-in or asks the
/// administrator for).
fn never_cut(title: &str) -> bool {
    [t!("Features that need administrator rights"), t!("rustyfiles as the Windows shell (experimental)")].contains(&title)
}

/// A setting's description: whole when short, else cut (`desc_cut`) with an arrow; a click on it opens or closes the rest. A setting
/// a search result was picked for shows its description whole.
/// `text` written so that Markdown shows it as it is: every punctuation mark Markdown could read is escaped, and a line break stays
/// one. Pure.
fn md_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '{' | '}' | '[' | ']' | '(' | ')' | '#' | '+' | '-' | '.' | '!' | '|' | '<' | '>' | '~' | '&' => {
                out.push('\\');
                out.push(c);
            }
            // (a backslash at the end of a line is Markdown's line break)
            '\n' => out.push_str("\\\n"),
            _ => out.push(c),
        }
    }
    out
}

/// A setting's description as text that can be selected and copied (the user, 2026-12-08: "buradaki adres kopyalanamıyor veya
/// seçilemiyor. hiç bir açıklama seçilemiyor": the add-on's folder path, written in its description, could not be copied).
fn selectable(id: String, text: &str) -> AnyElement {
    gpui_kit::component::text::TextView::markdown(SharedString::from(id), md_literal(text)).selectable(true).into_any_element()
}

fn desc_view(p: &Palette, title: &str, desc: SharedString) -> AnyElement {
    let text = div().text_xs().text_color(p.text_secondary);
    let Some(at) = desc_cut(&desc).filter(|_| !never_cut(title)) else {
        return text.child(selectable(format!("desc-text-{title}"), &desc)).into_any_element();
    };
    let open = DESC_OPEN.with(|o| o.borrow().contains(title)) || FIND.with(|f| f.borrow().as_ref().is_some_and(|t| t.title == title));
    let shown: SharedString = if open { desc.clone() } else { desc_short(&desc, at).into() };
    let key = title.to_string();
    h_flex()
        .id(SharedString::from(format!("desc-{title}")))
        .items_end()
        .gap_1()
        .cursor_pointer()
        .on_click(move |ev, window, cx| {
            // The press started a text selection, which the window's selection layer ends on this same mouse-up; stopping the event
            // here kept it from getting there, so the selection went on following the pointer with no button held (issue 1518). It is
            // ended first.
            gpui_kit::base::TextSelection::end(window, cx);
            // (the row around it may have a click of its own, an expander's header: this one is the description's: review)
            cx.stop_propagation();
            // a drag or a double click selects words in it: that does not fold it
            if let ClickEvent::Mouse(m) = ev {
                let moved = m.up.position - m.down.position;
                if moved.x.abs() > px(3.) || moved.y.abs() > px(3.) || m.up.click_count > 1 {
                    return;
                }
            }
            DESC_OPEN.with(|o| {
                let mut o = o.borrow_mut();
                if !o.remove(&key) {
                    o.insert(key.clone());
                }
            });
            window.refresh();
        })
        .child(text.flex_1().min_w_0().child(selectable(format!("desc-text-{title}"), &shown)))
        .child(Icon::new(if open { L::ChevronUp } else { L::ChevronDown }).size(px(12.)).flex_shrink_0().text_color(p.text_secondary))
        .into_any_element()
}

/// How long the picked setting's row stays marked.
const FIND_MARK_FOR: std::time::Duration = std::time::Duration::from_millis(1600);

/// A setting's row as drawn: when a search result was picked for it, with a soft accent wash, and the page scrolled (at its first paint)
/// so that the row stands near the top.
fn found_mark(title: &str, p: &Palette, row: Div) -> Div {
    if collecting() || !FIND.with(|f| f.borrow().as_ref().is_some_and(|t| t.title == title)) {
        return row;
    }
    row.relative().rounded(theme::RADIUS).bg(p.accent.opacity(0.18)).child(
        canvas(
            |_, _, _| (),
            |bounds, _, window, _| {
                let first = FIND.with(|f| f.borrow_mut().as_mut().is_some_and(|t| !std::mem::replace(&mut t.scrolled, true)));
                if let (true, Some(scroll)) = (first, PAGE_SCROLL.with(|s| s.borrow().clone())) {
                    let (view, offset) = (scroll.bounds(), scroll.offset());
                    let y = offset.y - (bounds.top() - view.top() - px(24.));
                    scroll.set_offset(point(offset.x, y.min(px(0.))));
                    window.refresh();
                }
            },
        )
        .absolute()
        .size_full(),
    )
}

fn collecting() -> bool {
    COLLECT.with(|c| c.borrow().is_some())
}

/// Notes a setting's texts (the card and row builders call it; a no-op outside a search).
fn note_setting(title: &str, desc: Option<&str>) {
    COLLECT.with(|c| {
        if let Some(list) = c.borrow_mut().as_mut() {
            let (sub, expander) = COLLECT_AT.with(|a| a.get());
            list.push(Found { title: title.to_string(), desc: desc.map(str::to_string), sub, expander });
        }
    });
}

/// The settings whose title or description has every word of `query` (case-insensitive).
fn matching(all: Vec<Found>, query: &str) -> Vec<Found> {
    let words: Vec<String> = query.split_whitespace().map(rf_core::entry::fold_case).collect();
    let mut seen = HashSet::new();
    all.into_iter()
        .filter(|f| {
            // (the English name too, in any other language: issue 381, a setting known from an English issue or changelog)
            let desc = f.desc.as_deref().unwrap_or("");
            let english = [crate::i18n::english_of(&f.title), crate::i18n::english_of(desc)];
            let text = rf_core::entry::fold_case(&format!("{} {} {}", f.title, desc, english.iter().flatten().copied().collect::<Vec<_>>().join(" ")));
            !words.is_empty() && words.iter().all(|w| text.contains(w.as_str()))
        })
        // (a setting drawn twice on a page is one result)
        .filter(|f| seen.insert((f.title.clone(), f.sub)))
        .collect()
}

/// Every setting of every page: the pages are built once with the builders noting their texts.
fn collect(p: &Palette, s: &Settings, cx: &mut App) -> Vec<Found> {
    COLLECT.with(|c| *c.borrow_mut() = Some(Vec::new()));
    // every old page once: its marks say which sub-page each row is noted under
    for (page, _, _) in PAGES {
        let _ = page_parts(page, p, s, cx);
    }
    COLLECT.with(|c| c.borrow_mut().take()).unwrap_or_default()
}

/// The old flat page a sub-page is the home of (`nav::from_old`'s other way): its experimental mark and Ferry's "seen" come from it.
fn old_page_of(sub: Sub) -> Option<Page> {
    PAGES.iter().map(|x| x.0).find(|&pg| nav::from_old(pg).sub == Some(sub))
}

thread_local! {
    /// The sub-page whose rows a page function is making now (`part_at`): a heading that only repeats its name is left out.
    static CURRENT_PART: std::cell::Cell<Option<Sub>> = const { std::cell::Cell::new(None) };
}

/// Whether a page's old heading only repeats the name of the sub-page it is on now ("Sağ tık menüsü" on Sağ tık menüsü, "SOL ADA" on
/// "Dock: sol ada"): one name is a part of the other, case aside.
fn heading_repeats(heading: &str, sub_name: &str) -> bool {
    let (h, n) = (rf_core::entry::fold_case(heading), rf_core::entry::fold_case(sub_name));
    !h.is_empty() && (n.contains(&h) || h.contains(&n))
}

thread_local! {
    /// The marks of the page being built (`part_at`): from this row of its list on, the rows are this sub-page's.
    static PARTS: std::cell::RefCell<Vec<(usize, Sub)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// From row `len` of a page function's list on, its rows are `sub`'s; the search notes the rows made from here on there too.
pub(crate) fn part_at(len: usize, sub: Sub) {
    PARTS.with(|x| x.borrow_mut().push((len, sub)));
    CURRENT_PART.with(|c| c.set(Some(sub)));
    note_as(sub);
}

/// The rows made from here on are noted by the search under `sub` (a row made before it is put into its page's list).
pub(crate) fn note_as(sub: Sub) {
    if collecting() {
        COLLECT_AT.with(|a| a.set((sub, None)));
    }
}

/// The old pages that give rows to sub-pages, and to which (in the order a sub-page shows rows from several pages). A page not in
/// the list gives all its rows to its own sub-page (`nav::from_old`).
const SOURCES: &[(Page, &[Sub])] = &[
    (Page::General, &[Sub::GeneralLanguage, Sub::GeneralStartup, Sub::Tabs, Sub::ContextMenu, Sub::TwinPane, Sub::Scrolling, Sub::Shortcuts]),
    (Page::Files, &[Sub::FilesView, Sub::FilesBehaviour, Sub::FilesDelete, Sub::FilesArchives, Sub::FilesCopy, Sub::FileSearch, Sub::GeneralLanguage, Sub::FilesSizes, Sub::AppearanceSidebar, Sub::Aliases]),
    (Page::Appearance, &[Sub::AppearanceTheme, Sub::AppearanceWindow, Sub::Tabs, Sub::AppearanceBars, Sub::AppearanceSidebar, Sub::FilesView, Sub::FilesPreview, Sub::AppearanceHome]),
    (Page::Advanced, &[Sub::FilesArchives, Sub::GeneralBackup, Sub::GeneralStartup, Sub::GeneralOps, Sub::FilesCopy, Sub::FilesDelete, Sub::Performance, Sub::Integration, Sub::Admin, Sub::ContextMenu, Sub::Diagnostics, Sub::Developer]),
    (Page::Look, &[Sub::LookWindow, Sub::LookContent, Sub::LookTypes]),
    (Page::Dock, &[Sub::DockGeneral, Sub::DockLeft, Sub::DockMiddle, Sub::DockRight]),
];

/// The subs an old page gives rows to.
fn sources_of(page: Page) -> Vec<Sub> {
    SOURCES.iter().find(|x| x.0 == page).map_or_else(|| nav::from_old(page).sub.into_iter().collect(), |x| x.1.to_vec())
}

/// An old page's rows, cut at its marks into the parts of its sub-pages (in the page's order; a sub-page may have several parts).
fn page_parts(page: Page, p: &Palette, s: &Settings, cx: &mut App) -> Vec<(Sub, Vec<AnyElement>)> {
    let home = nav::from_old(page).sub.unwrap_or(Sub::GeneralLanguage);
    PARTS.with(|x| x.borrow_mut().clear());
    CURRENT_PART.with(|c| c.set(Some(home)));
    note_as(home);
    let rows = build_page(page, p, s, cx);
    CURRENT_PART.with(|c| c.set(None));
    let marks = PARTS.with(|x| std::mem::take(&mut *x.borrow_mut()));
    let mut parts: Vec<(Sub, Vec<AnyElement>)> = vec![(home, Vec::new())];
    let mut next = marks.into_iter().peekable();
    for (i, row) in rows.into_iter().enumerate() {
        while next.peek().is_some_and(|m| m.0 <= i) {
            let (_, sub) = next.next().unwrap();
            parts.push((sub, Vec::new()));
        }
        parts.last_mut().unwrap().1.push(row);
    }
    parts
}

/// A sub-page's settings: its parts of every old page that gives it rows.
fn build_sub(sub: Sub, p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    let mut out = Vec::new();
    for page in PAGES.iter().map(|x| x.0).filter(|&pg| sources_of(pg).contains(&sub)) {
        for (part, rows) in page_parts(page, p, s, cx) {
            if part == sub {
                out.extend(rows);
            }
        }
    }
    out
}

/// Whether a sub-page is experimental (marked in its title and on its card).
fn experimental_sub(sub: Sub) -> bool {
    old_page_of(sub).is_some_and(experimental)
}

fn build_page(page: Page, p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    match page {
        Page::General => general(p, s, cx),
        Page::Appearance => appearance(p, s, cx),
        #[cfg(windows)]
        Page::Dock => {
            let size = crate::dock::size_slider::control(p, s, cx);
            let side = crate::dock::side_card::card(p, s, cx);
            // a part of the dock that could not start tells the page so (a look in the background; not while the search builds pages)
            if !collecting() {
                crate::dock::parts_status::poll(cx);
            }
            // (the weather-from-position card is part of the page, directly under the weather city's row: `dock_page::page`)
            crate::dock_page::page(p, s, Some(size), Some(side))
        }
        #[cfg(windows)]
        Page::Desktop => crate::desktop_page::page(p, s),
        // (Windows' alone: not listed on Linux either, see settings_nav::SUBS)
        #[cfg(not(windows))]
        Page::Dock | Page::Desktop => Vec::new(),
        Page::Layout => layout(p, s, cx),
        Page::Files => files(p, s, cx),
        Page::FileTypes => crate::open_rules_page::page(p, s),
        Page::Actions => actions(p, s, cx),
        Page::Tags => tags(p, cx),
        Page::Look => look(p, s, cx),
        Page::Ferry => crate::ferry::page(p, s, cx),
        Page::Search => quick_search_cards(p, s, cx),
        Page::Addons => crate::addons_page::page(p, cx),
        // the developer tools are a part of Gelişmiş (they had a page of their own)
        Page::Advanced => {
            let mut v = advanced(p, s, cx);
            part_at(v.len(), Sub::Developer);
            v.push(section(p, t!("Developer tools")));
            v.extend(dev(p, s, cx));
            v
        }
        Page::Speed => crate::bench_view::page(p, cx),
        Page::Organizer => crate::organizer::page::page(p, cx),
        Page::About => about(p, cx),
    }
}

/// The message a second launch with `--settings=<page>` sends to the running copy: this, then the page's name.
pub const OPEN_PAGE_PREFIX: &str = "rusty-explorer-settings-page:";

/// The page `--settings=<name>` asks for (an unknown name: DirectLook's, what the argument was first made for).
pub fn page_from_arg(name: &str) -> Page {
    match name {
        "speed" => Page::Speed,
        "general" => Page::General,
        "appearance" => Page::Appearance,
        "dock" => Page::Dock,
        "filetypes" => Page::FileTypes,
        "hypersearch" => Page::Search,
        "advanced" => Page::Advanced,
        "addons" => Page::Addons,
        "about" => Page::About,
        _ => Page::Look,
    }
}

pub fn open_page(page: Page, cx: &mut App) {
    open_place(nav::from_old(page), cx);
}

/// Opens a place of Settings. A category with one sub-page opens that sub-page (it has no list of cards).
pub fn open_place(place: Place, cx: &mut App) {
    let subs = nav::subs(place.cat);
    let place = match place.sub {
        None if subs.len() == 1 => Place::sub(subs[0].sub),
        _ => place,
    };
    if ui(cx).at != place {
        DESC_OPEN.with(|o| o.borrow_mut().clear());
        // Each page starts at its top (issue 335: the page picked next stood where the last one had been scrolled to). A setting
        // picked from the search is scrolled to afterwards, at its first paint.
        PAGE_SCROLL.with(|s| {
            if let Some(scroll) = s.borrow().as_ref() {
                scroll.set_offset(Point::default());
            }
        });
    }
    ui(cx).at = place;
}

/// Whether Settings shows a page (else the search's results): no query, or a result picked for this very query.
fn shows_page(query: &str, result_for: Option<&str>) -> bool {
    query.is_empty() || result_for == Some(query)
}

/// What Back does in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackStep {
    /// From a page opened from the search back to its results.
    Results,
    /// One level up (a sub-page to its category's cards).
    To(Place),
    /// Out of Settings: the tab's own Back (the results themselves are on screen, or Settings is at its top).
    Leave,
}

fn back_step(query: &str, result_for: Option<&str>, at: Place) -> BackStep {
    if !query.is_empty() {
        // a picked result's page, or the results (going up a level behind them would be a Back nobody sees: review)
        return if result_for == Some(query) { BackStep::Results } else { BackStep::Leave };
    }
    nav::up(at).map_or(BackStep::Leave, BackStep::To)
}

/// The picked result's query, while it still stands: a box cleared since ends it (else typing the same word again showed the old
/// page instead of the results: review).
fn result_for_now(query: &str, result_for: Option<&str>) -> Option<String> {
    if query.is_empty() { None } else { result_for.map(str::to_string) }
}

/// Back in Settings (the tab's Back, Alt+Left, the mouse's back button): from a page opened from the search back to its results;
/// else one level up, from a sub-page to its category's cards. False when the tab's own Back is to go on.
pub fn go_up(cx: &mut App) -> bool {
    let step = { let u = ui(cx); back_step(&u.query_now, u.result_for.as_deref(), u.at) };
    if step == BackStep::Results {
        ui(cx).result_for = None;
        // (the results from their top, not where the page was scrolled to)
        PAGE_SCROLL.with(|s| {
            if let Some(scroll) = s.borrow().as_ref() {
                scroll.set_offset(Point::default());
            }
        });
        return true;
    }
    match step {
        BackStep::To(place) => {
            open_place(place, cx);
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------- controls

/// A Windows 11 switch with its state word ("Açık"/"Kapalı") on the left. Over glass the track and the thumb are the liquid ones
/// (`liquid::switch_track`); the word and the click are the same.
pub(crate) fn switch(id: impl Into<ElementId>, p: &Palette, on: bool, toggle: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    let id: ElementId = id.into();
    let track: AnyElement = if p.liquid {
        crate::liquid::switch_track(id, p, on, false, toggle)
    } else {
        let knob = if on { p.accent_text } else { p.text_secondary };
        h_flex()
            .id(id)
            .w(px(40.))
            .h(px(20.))
            .px(px(3.))
            .items_center()
            .rounded_full()
            .border_1()
            // Tab reaches the switch, Enter / Space flips it
            .tab_index(0)
            .when(on, |d| d.bg(p.accent).border_color(p.accent).justify_end())
            .when(!on, |d| d.border_color(p.text_secondary).hover(|s| s.bg(p.hover)))
            .child(div().size(px(12.)).rounded_full().bg(knob))
            .on_click(move |_, window, cx| toggle(window, cx))
            .into_any_element()
    };
    h_flex()
        .gap_3()
        .items_center()
        .child(div().text_sm().text_color(p.text_secondary).child(if on { t!("On") } else { t!("Off") }))
        .child(track)
        .into_any_element()
}

/// Switch bound to a boolean setting.
pub(crate) fn sw(id: &'static str, p: &Palette, on: bool, set: fn(&mut Settings, bool)) -> AnyElement {
    switch(id, p, on, move |_, cx| settings::update(cx, |s| set(s, !on)))
}

/// A button showing the current value; clicking opens the choices in our menu.
/// The size steps of the list's rows or of the grid's tiles, by their height in pixels (names like "Medium" read as other
/// things in some languages: "Orta" had become "Fair"); the default step is marked.
fn size_steps<const N: usize>(px: [f32; N], default: u8) -> Vec<(u8, String)> {
    (0..N as u8)
        .map(|i| {
            let mut label = format!("{} px", px[i as usize] as u32);
            if i == default {
                label = format!("{label} ({})", t!("default"));
            }
            (i, label)
        })
        .collect()
}

pub(crate) fn dropdown<T: Copy + PartialEq + 'static>(id: &'static str, p: &Palette, current: T, options: Vec<(T, String)>, set: fn(&mut Settings, T)) -> AnyElement {
    dropdown_with_disabled(id, p, current, options, |_| false, set)
}

pub(crate) fn dropdown_with_disabled<T: Copy + PartialEq + 'static>(
    id: &'static str,
    p: &Palette,
    current: T,
    options: Vec<(T, String)>,
    is_disabled: impl Fn(T) -> bool + Copy + 'static,
    set: fn(&mut Settings, T),
) -> AnyElement {
    let label = options.iter().find(|(v, _)| *v == current).map(|(_, l)| l.clone()).unwrap_or_default();
    select_box(id, p, label, move |_| {
        options
            .iter()
            .map(|(v, l)| {
                let v = *v;
                let disabled = is_disabled(v);
                Choice::new(l.clone(), v == current, move |_, cx| {
                    if !disabled {
                        settings::update(cx, |s| set(s, v));
                    }
                })
                .disabled(disabled)
            })
            .collect()
    })
}

/// Picks a freedesktop pack from `%APPDATA%\rustyfiles\icon-themes`. Picking one switches the icon theme to it; "None" goes back
/// to the system pictures. The pack list is read when the menu opens, so a newly installed pack shows without a restart.
fn icon_pack_dropdown(p: &Palette) -> AnyElement {
    let current = settings::icon_theme_pack();
    let label: SharedString = if current.is_empty() {
        t!("Native (default)").into()
    } else {
        current.clone().into()
    };
    select_box("icon-theme-pack", p, label, move |_| {
        crate::icon_theme::refresh_packs();
        let none_label: SharedString = t!("Native (default)").into();
        let mut out = vec![Choice::new(none_label, current.is_empty(), |_, cx| {
            settings::update(cx, |s| {
                s.icon_theme = IconThemePref::Windows;
                s.icon_theme_pack.clear();
            });
        })];
        for name in crate::icon_theme::available_packs() {
            let selected = name == current;
            let pack = name.clone();
            out.push(Choice::new(name, selected, move |_, cx| {
                settings::update(cx, |s| {
                    s.icon_theme = IconThemePref::Freedesktop;
                    s.icon_theme_pack = pack.clone();
                });
            }));
        }
        out
    })
}

/// Helper to open the themes folder using the OpenIconThemesFolder action.
fn open_icon_themes_folder(window: &mut Window, cx: &mut App) {
    if let Some(d) = settings::app_dir() {
        let d = d.join("icon-themes");
        let _ = std::fs::create_dir_all(&d);
        window.dispatch_action(Box::new(crate::actions::OpenIconThemesFolder), cx);
    }
}

/// Variant picker for theme families such as Papirus / Papirus-Dark. Hidden when the selected
/// pack has no installed siblings. The pack name itself is the stored variant.
fn icon_variant_dropdown(p: &Palette) -> Option<AnyElement> {
    let current = settings::icon_theme_pack();
    let variants = crate::icon_theme::theme_variants(&current);
    if variants.len() < 2 {
        return None;
    }
    let selected_label: SharedString = variants
        .iter()
        .find(|(_, pack)| pack == &current)
        .map(|(label, _)| label.clone())
        .unwrap_or_else(|| current.clone())
        .into();
    let label: SharedString = format!("{}: {}", t!("Variant"), selected_label).into();
    Some(select_box("icon-theme-variant", p, label, move |_| {
        crate::icon_theme::refresh_packs();
        variants
            .iter()
            .map(|(label, pack)| {
                let selected = pack == &current;
                let pack = pack.clone();
                let label: SharedString = label.clone().into();
                Choice::new(label, selected, move |_, cx| {
                    settings::update(cx, |s| {
                        s.icon_theme = IconThemePref::Freedesktop;
                        s.icon_theme_pack = pack.clone();
                    });
                })
            })
            .collect()
    }))
}

pub(crate) fn button(id: impl Into<ElementId>, p: &Palette, label: impl Into<SharedString>, run: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    div()
        .id(id)
        .h(px(32.))
        .px_4()
        .flex()
        .items_center()
        .rounded(theme::RADIUS_SM)
        .bg(p.hover)
        .border_1()
        .border_color(p.border)
        .text_sm()
        .cursor_pointer()
        // Tab reaches the button, Enter / Space presses it
        .tab_index(0)
        .hover(|s| s.bg(p.pressed))
        .active(|s| s.opacity(0.8))
        .child(label.into())
        .on_click(move |_, window, cx| run(window, cx))
        .into_any_element()
}

fn icon_button(id: impl Into<ElementId>, p: &Palette, icon: L, tip: impl Into<SharedString>, run: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    let tip: SharedString = tip.into();
    let dark = p.dark;
    let base = div()
        .id(id)
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tab_index(0)
        .active(|s| s.opacity(0.8));
    let styled = if p.liquid {
        base.rounded_full()
            .bg(crate::liquid::dropdown_fill(dark, false))
            .hover(move |s| s.bg(crate::liquid::dropdown_fill(dark, true)))
    } else {
        base.rounded(theme::RADIUS_SM)
            .bg(p.hover)
            .border_1()
            .border_color(p.border)
            .hover(|s| s.bg(p.pressed))
    };
    styled
        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
        .child(Icon::new(icon).size(px(16.)).text_color(p.text_secondary))
        .on_click(move |_, window, cx| run(window, cx))
        .into_any_element()
}

// ---------------------------------------------------------------- layout pieces

/// The narrowest a setting's words (its title and the line under it) are drawn, logical px.
///
/// WHY (the General page in a narrow window looked broken). A setting's row was: picture, words, control, side by side, and the words were what gave way: the
/// control kept its width (a list is never narrower than 180 px), so in a narrow window the words were pressed into a column one
/// letter wide and a title stood letter under letter. Now the words never go under this width. When the row has no room for the words
/// and the control side by side, the CONTROL goes to a line of its own under them ([`beside`]), as a form does on a narrow page.
pub(crate) const WORDS_MIN: f32 = 120.0;

/// A setting's control, placed after its words: it keeps its own width, stays at the right end, and wraps to a line of its own when
/// the row is too narrow for both (the row is a wrapping one). It is never wider than the row.
pub(crate) fn beside(control: AnyElement) -> Div {
    h_flex().flex_shrink_0().max_w_full().ml_auto().child(control)
}

pub(crate) fn card_body(p: &Palette, icon: L, title: SharedString, desc: Option<SharedString>, control: Option<AnyElement>) -> Div {
    note_setting(&title, desc.as_deref());
    let marked = title.clone();
    let row = h_flex()
        .min_h(px(64.))
        .px_4()
        .py_3()
        .gap_x_4()
        .gap_y_2()
        .items_center()
        .flex_wrap()
        .child(
            // (the picture and the words stay together: it is the control that wraps)
            h_flex()
                .flex_1()
                .min_w(px(WORDS_MIN + 34.))
                .gap_4()
                .items_center()
                .child(Icon::new(icon).size(px(18.)).flex_shrink_0().text_color(p.text))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(div().text_sm().child(title.clone()))
                        .children(desc.map(|d| desc_view(p, &title, d))),
                ),
        )
        .children(control.map(beside));
    found_mark(&marked, p, row)
}

pub(crate) fn shell(p: &Palette) -> Div {
    v_flex().w_full().rounded(theme::RADIUS).bg(p.hover).border_1().border_color(p.border)
}

/// One setting row.
pub(crate) fn card(p: &Palette, icon: L, title: &str, desc: Option<&str>, control: AnyElement) -> AnyElement {
    shell(p)
        .child(card_body(p, icon, title.to_string().into(), desc.map(|d| d.to_string().into()), Some(control)))
        .into_any_element()
}

/// A disk kind's name, as Settings shows it.
fn disk_kind_name(kind: rf_win::drives::DiskKind) -> &'static str {
    use rf_win::drives::DiskKind::*;
    match kind {
        Hdd => t!("Hard disk (HDD)"),
        SataSsd => t!("SATA SSD"),
        NvmeSsd => t!("NVMe SSD"),
        DramlessSsd => t!("DRAM-less NVMe SSD"),
        UsbStick => t!("USB stick, memory card"),
        Network => t!("Network"),
        Unknown => t!("Unknown"),
    }
}

/// What to say when the kind chosen by hand is not the one Windows reports: what the choice costs.
fn disk_kind_warning(detected: rf_win::drives::DiskKind, chosen: rf_win::drives::DiskKind) -> Option<&'static str> {
    use rf_win::drives::DiskKind::*;
    if detected == chosen || detected == Unknown {
        return None;
    }
    Some(match (detected, chosen) {
        (Hdd, _) => t!("Windows reports this as a spinning disk: copying several files at once makes its head jump between them and can slow copies down a lot."),
        (DramlessSsd, NvmeSsd) => t!("Windows reports this as a DRAM-less SSD: in big copies the speed can drop once the disk's cache is full."),
        (_, Hdd) => t!("Windows doesn't report this as a spinning disk: files are copied one at a time, and copies are slower than they need to be."),
        _ => t!("Windows reports this drive as another kind; copying is set up for the kind you chose."),
    })
}

/// The drives the copy engine sizes its work for, each with what Windows reports (read once a minute at most: a query per drive is
/// a few device calls, not something to do on every frame).
fn detected_disks() -> Vec<(String, String, rf_win::drives::DiskKind)> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static SEEN: Mutex<Option<(Instant, Vec<(String, String, rf_win::drives::DiskKind)>)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((when, list)) = seen.as_ref()
        && when.elapsed() < Duration::from_secs(60)
    {
        return list.clone();
    }
    let list: Vec<(String, String, rf_win::drives::DiskKind)> = rf_win::drives::list_drives()
        .into_iter()
        .filter(|d| matches!(d.kind, rf_win::drives::DriveKind::Fixed | rf_win::drives::DriveKind::Removable))
        .map(|d| {
            let info = rf_win::drives::disk_info(&d.root);
            let name = info.model.clone().unwrap_or_else(|| d.label.clone());
            (format!("{}:", d.letter.to_ascii_uppercase()), name, rf_win::drives::kind_from(&info))
        })
        .collect();
    *seen = Some((Instant::now(), list.clone()));
    list
}

/// Settings › Advanced › Disk kinds for copying: each drive, what Windows reports, and the kind the copy engine uses (Automatic, or
/// one chosen by hand, with a warning when it is not what Windows reports).
fn disk_kinds(p: &Palette, s: &Settings, cx: &mut App) -> AnyElement {
    let chosen = s.copy_disk_kinds.clone();
    let pp = *p;
    expander(
        "disk-kinds",
        p,
        L::HardDrive,
        t!("Disk kinds for copying"),
        Some(t!("The copy engine chooses how many files it copies at once on each drive by the kind of disk: one at a time on a spinning disk, many on an SSD. Automatic uses what Windows reports.")),
        None,
        move || {
            detected_disks()
                .into_iter()
                .map(|(drive, model, detected)| {
                    let current = chosen.get(&drive).copied();
                    let label: SharedString = match current {
                        None => format!("{} ({})", t!("Automatic"), disk_kind_name(detected)).into(),
                        Some(k) => disk_kind_name(k).into(),
                    };
                    let key = drive.clone();
                    let picker = select_box(SharedString::from(format!("disk-kind-{drive}")), &pp, label, move |_| {
                        let mut out = vec![{
                            let key = key.clone();
                            Choice::new(format!("{} ({})", t!("Automatic"), disk_kind_name(detected)), current.is_none(), move |_, cx| {
                                let key = key.clone();
                                settings::update(cx, move |s| {
                                    s.copy_disk_kinds.remove(&key);
                                })
                            })
                        }];
                        for kind in rf_win::drives::DiskKind::CHOICES {
                            let key = key.clone();
                            out.push(Choice::new(disk_kind_name(kind).to_string(), current == Some(kind), move |_, cx| {
                                let key = key.clone();
                                settings::update(cx, move |s| {
                                    s.copy_disk_kinds.insert(key, kind);
                                })
                            }));
                        }
                        out
                    });
                    let mut desc = format!("{model} · {}: {}", t!("What Windows reports"), disk_kind_name(detected));
                    if let Some(w) = current.and_then(|c| disk_kind_warning(detected, c)) {
                        desc = format!("{desc}\n⚠ {w}");
                    }
                    card(&pp, L::HardDrive, &drive, Some(&desc), picker)
                })
                .collect()
        },
        cx,
    )
}

/// A card that opens to show `children` (state kept per `key`).
fn expander(key: &'static str, p: &Palette, icon: L, title: &str, desc: Option<&str>, control: Option<AnyElement>, children: impl FnOnce() -> Vec<AnyElement>, cx: &mut App) -> AnyElement {
    let open = ui(cx).open.contains(key);
    let chevron = div()
        .id(SharedString::from(format!("exp-chev-{key}")))
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SM)
        .child(Icon::new(if open { L::ChevronUp } else { L::ChevronDown }).size(px(14.)));
    // The whole header opens and closes the card, as Windows 11's own Settings do (issue 392: only the small arrow did). A control
    // in the header (a switch, a list) keeps its press to itself, or using it would also open or close the card.
    let control = control.map(|c| div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(c));
    let header_control = h_flex().gap_2().items_center().children(control).child(chevron).into_any_element();
    let body = div()
        .id(SharedString::from(format!("exp-head-{key}")))
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .hover(|s| s.bg(p.pressed))
        .on_click(move |_, window, cx| {
            let u = ui(cx);
            if !u.open.remove(key) {
                u.open.insert(key);
            }
            window.refresh();
        })
        .child(card_body(p, icon, title.to_string().into(), desc.map(|d| d.to_string().into()), Some(header_control)));
    // (a search looks inside closed expanders too)
    let kids = if open || collecting() {
        let at = COLLECT_AT.with(|a| a.get());
        COLLECT_AT.with(|a| a.set((at.0, Some(key))));
        let kids = children();
        COLLECT_AT.with(|a| a.set(at));
        Some(kids)
    } else {
        None
    };
    shell(p).child(body).when_some(kids.filter(|_| open), |d, kids| d.child(div().h(px(1.)).bg(p.divider)).child(v_flex().py_1().children(kids))).into_any_element()
}

/// A child row inside an expander (no icon, indented like Files).
pub(crate) fn sub(p: &Palette, title: &str, desc: Option<&str>, control: AnyElement) -> AnyElement {
    note_setting(title, desc);
    let row = h_flex()
        .min_h(px(48.))
        .pl(px(56.))
        .pr_4()
        .py_2()
        .gap_x_4()
        .gap_y_2()
        .items_center()
        .flex_wrap()
        .child(
            v_flex()
                .flex_1()
                .min_w(px(WORDS_MIN))
                .child(div().text_sm().child(title.to_string()))
                .children(desc.map(|d| desc_view(p, title, d.to_string().into()))),
        )
        .child(beside(control));
    found_mark(title, p, row).into_any_element()
}

/// [`sub`] with the picture of what it is about in front of its words (the toolbar's buttons, discussion 676: "show each command's
/// actual toolbar icon to the left of its name").
fn sub_icon(p: &Palette, icon: L, title: &str, desc: Option<&str>, control: AnyElement) -> AnyElement {
    note_setting(title, desc);
    let row = h_flex()
        .min_h(px(48.))
        .pl(px(30.))
        .pr_4()
        .py_2()
        .gap_x_4()
        .gap_y_2()
        .items_center()
        .flex_wrap()
        .child(div().w(px(16.)).flex_shrink_0().child(Icon::new(icon).size(px(16.)).text_color(p.text_secondary)))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(WORDS_MIN))
                .child(div().text_sm().child(title.to_string()))
                .children(desc.map(|d| desc_view(p, title, d.to_string().into()))),
        )
        .child(beside(control));
    found_mark(title, p, row).into_any_element()
}

/// The picture a toolbar button has on the bar, by its key (Settings › Toolbar buttons lists them with it).
fn toolbar_icon_of(key: &str) -> L {
    match key {
        "new" => L::CirclePlus,
        "newfolder" => L::FolderPlus,
        "cut" => L::Scissors,
        "copy" => L::Copy,
        "paste" => L::ClipboardPaste,
        "rename" => L::TextCursorInput,
        "share" => L::Share2,
        "delete" => L::Trash,
        "props" => L::Wrench,
        "edit" => L::FilePen,
        "terminal" => L::SquareTerminal,
        "terminaladmin" => L::ShieldCheck,
        "hidden" => L::Eye,
        "extensions" => L::FileType,
        "dual" => L::Columns2,
        "shelf" => L::Inbox,
        "refresh" => L::RotateCw,
        "undo" => L::Undo2,
        "redo" => L::Redo2,
        "selectall" => L::SquareCheck,
        "selectnone" => L::Square,
        "invertsel" => L::ArrowLeftRight,
        "selectsame" => L::Files,
        "compress" => L::Archive,
        "extract" => L::FolderOutput,
        "more" => L::Ellipsis,
        "filter" => L::ListFilter,
        "sort" => L::ArrowUpDown,
        "view" => L::LayoutGrid,
        "preview" => crate::rtl::facing(L::PanelRight),
        _ => L::Settings,
    }
}

pub(crate) fn section(p: &Palette, title: &str) -> AnyElement {
    // (the sub-page's own title says it already)
    if CURRENT_PART.with(|c| c.get()).is_some_and(|sub| heading_repeats(title, crate::i18n::t(nav::info(sub).shown_name()))) {
        return div().into_any_element();
    }
    div().pt_5().pb_1().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title.to_string()).into_any_element()
}

fn link_row(p: &Palette, id: &'static str, icon: L, title: &str, desc: Option<&str>, run: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    shell(p)
        .id(id)
        .hover(|s| s.bg(p.pressed))
        .on_click(move |_, window, cx| run(window, cx))
        .child(card_body(
            p,
            icon,
            title.to_string().into(),
            desc.map(|d| d.to_string().into()),
            Some(Icon::new(L::SquareArrowOutUpRight).size(px(14.)).text_color(p.text_secondary).into_any_element()),
        ))
        .into_any_element()
}

// ---------------------------------------------------------------- page

/// `lens_owner`: this page owns the window's settings lens (see `FolderView::lens_owner`); only then is the selected entry glass.
pub fn render(p: &Palette, window: &mut Window, cx: &mut App, lens_owner: bool, scroll: &ScrollHandle) -> AnyElement {
    use gpui_kit::component::input::InputState;
    let at = ui(cx).at;
    let page = at.sub.and_then(old_page_of);
    PAGE_SCROLL.with(|h| *h.borrow_mut() = Some(scroll.clone()));
    let s = cx.global::<Settings>().clone();
    let search = match ui(cx).search.clone() {
        Some(e) => e,
        None => {
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(crate::rtl::hint(t!("Search settings"))));
            // typing redraws the page (the box is not part of a view of its own)
            cx.observe(&e, |_, cx| cx.refresh_windows()).detach();
            ui(cx).search = Some(e.clone());
            e
        }
    };
    let query = search.read(cx).value().trim().to_string();
    // In a narrow pane the list of pages is a strip of icons (each with its name as a tip), so that the settings keep a readable
    // width; the title and the search box are the full list's.
    let strip = nav_is_strip(ui(cx).pane_w);
    // (scrolls: the 13 entries need more than the 420 px the window may be as low as)
    let mut nav = v_flex().id("settings-nav").w(px(if strip { NAV_STRIP_W } else { NAV_W })).flex_shrink_0().h_full().overflow_y_scroll().px_3().pt_5().gap_0p5();
    if !strip {
        nav = nav.child(div().px_2().pb_3().text_xl().font_weight(FontWeight::SEMIBOLD).child(t!("Settings"))).child(
            h_flex()
                .h(px(32.))
                .mb_2()
                .px_2()
                .gap_1()
                .items_center()
                .rounded(theme::RADIUS_SM)
                .bg(p.hover)
                .border_1()
                .border_color(p.border)
                .child(Icon::new(L::Search).size(px(14.)).flex_shrink_0().text_color(p.text_secondary))
                .child(crate::text_menu::input(&search).appearance(false).cleanable(true)),
        );
    }
    // Over glass the selected entry is a lens the engine draws behind the scene (slot 1): no fill and no accent bar, a probe that
    // reports the row's place on every paint instead. The page is only built for the active tab; the workspace names the one pane that
    // owns the lens and takes the lens out when no pane does.
    let lens = lens_owner && crate::glass::shown(crate::look::window::hwnd_of(window));
    // (a category with no sub-page ready yet is not listed: the pages are moved into their places one by one)
    for (i, (cat, icon, label)) in nav::CATS.iter().copied().filter(|c| !nav::subs(c.0).is_empty()).enumerate() {
        let on = cat == at.cat;
        nav = nav.child(
            h_flex()
                .id(("set-nav", i))
                .h(px(36.))
                .when(!strip, |d| d.px_3())
                .when(strip, |d| {
                    let tip: SharedString = crate::i18n::t(label).into();
                    d.justify_center().tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
                })
                .gap_3()
                .items_center()
                .relative()
                .rounded(if lens { crate::glass::row_radius(36.) } else { theme::RADIUS_SM })
                .text_sm()
                .when(on && !lens, |d| d.bg(p.selection).child(theme::selection_pill(p)))
                .when(on && lens && crate::glass::lens_phase(crate::look::window::hwnd_of(window), crate::glass::SLOT_SETTINGS) != crate::glass::LensPhase::Rest, |d| {
                    d.child(crate::glass::lens_stand_in(p.dark, 36.))
                })
                .when(on && lens, |d| d.child(crate::glass::lens_probe(crate::glass::SLOT_SETTINGS, crate::glass::key_of(&i))))
                .when(!on, |d| d.hover(|s| s.bg(p.hover)))
                .child(Icon::new(icon).size(px(16.)).text_color(if on { p.accent } else { p.text_secondary }))
                .when(!strip, |d| {
                    // (the pill never shrinks; a long page name gives way, with "…": the Russian pill was cut, a Discord report)
                    d.child(
                        h_flex()
                            .min_w_0()
                            .gap_2()
                            .items_center()
                            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(crate::i18n::t(label))),
                    )
                })
                .on_click({
                    let search = search.clone();
                    move |_, window, cx| {
                        open_place(Place::cat(cat), cx);
                        ui(cx).result_for = None;
                        // (a page picked by hand ends the search)
                        search.update(cx, |s, cx| s.set_value("", window, cx));
                        window.refresh();
                    }
                }),
        );
    }
    // (Ferry's page on screen shows this PC to everyone while it is: `ferry::page_seen`)
    {
        let u = ui(cx);
        u.result_for = result_for_now(&query, u.result_for.as_deref());
        u.query_now = query.clone();
    }
    let page_shown = shows_page(&query, ui(cx).result_for.as_deref());
    if page_shown && page == Some(Page::Ferry) {
        crate::ferry::page_seen(window.window_handle(), cx);
    }
    let cat_name = nav::CATS.iter().find(|c| c.0 == at.cat).map(|c| crate::i18n::t(c.2)).unwrap_or_default();
    let mut path: Option<AnyElement> = None;
    let (title, body): (String, Vec<AnyElement>) = if page_shown {
        match at.sub {
            // a category: the cards of its sub-pages
            None => (cat_name.to_string(), nav::subs(at.cat).into_iter().enumerate().map(|(i, info)| sub_card(p, i, info)).collect()),
            Some(sub) => {
                let info = nav::info(sub);
                // the path on top, when the category has a list to go back to
                if nav::up(at).is_some() {
                    path = Some(path_row(p, at.cat, cat_name));
                }
                let name = crate::i18n::t(info.shown_name());
                let title = if experimental_sub(sub) { format!("{name} ({})", t!("experimental")) } else { name.to_string() };
                let mut body = build_sub(sub, p, &s, cx);
                body.extend(related_rows(p, sub));
                (title, body)
            }
        }
    } else {
        let found = matching(collect(p, &s, cx), &query);
        let mut rows: Vec<AnyElement> = Vec::new();
        if found.is_empty() {
            rows.push(div().py_4().text_sm().text_color(p.text_secondary).child(t!("No setting matches")).into_any_element());
        }
        for (i, f) in found.into_iter().enumerate() {
            let (sub, key, target, query_now) = (f.sub, f.expander, f.title.clone(), query.clone());
            let page_label = path_text(sub);
            rows.push(
                shell(p)
                    .id(("set-found", i))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.pressed))
                    .on_click(move |_, window, cx| {
                        open_place(Place::sub(sub), cx);
                        if let Some(k) = key {
                            ui(cx).open.insert(k);
                        }
                        // the page opens scrolled to the setting, which is marked for a moment (issue 126)
                        mark_found(target.clone(), window, cx);
                        ui(cx).result_for = Some(query_now.clone());
                        window.refresh();
                    })
                    .child(
                        h_flex()
                            .min_h(px(52.))
                            .px_4()
                            .py_2()
                            .gap_4()
                            .items_center()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(div().text_sm().child(f.title))
                                    .children(f.desc.map(|d| div().text_xs().text_color(p.text_secondary).child(d))),
                            )
                            .child(div().flex_shrink_0().text_xs().text_color(p.text_secondary).child(page_label))
                            .child(Icon::new(crate::rtl::facing(L::ChevronRight)).size(px(14.)).flex_shrink_0().text_color(p.text_secondary)),
                    )
                    .into_any_element(),
            );
        }
        (t!("Search results").to_string(), rows)
    };
    h_flex()
        .size_full()
        .relative()
        // (the pane's own width, measured at paint: when it crosses the limit the pane is drawn again with the other form of the list)
        .child(
            canvas(
                move |bounds, _, cx| {
                    let w = f32::from(bounds.size.width);
                    let u = ui(cx);
                    if (u.pane_w - w).abs() > 0.5 {
                        let was = nav_is_strip(u.pane_w);
                        u.pane_w = w;
                        if nav_is_strip(w) != was {
                            // (after this paint: a window that is being drawn does not take a request to be drawn again)
                            cx.defer(|cx| cx.refresh_windows());
                        }
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .child(nav)
        .child(
            // the page scrolls with a scrollbar over its right edge (issue 86: on Windows 10 nothing showed there was more below)
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(
                    div().id("settings-page").size_full().overflow_y_scroll().track_scroll(scroll).child(
                        v_flex()
                            .w_full()
                            .max_w(px(980.))
                            .px_6()
                            .pt_5()
                            .pb_8()
                            .gap_2()
                            .children(path)
                            .child(div().pb_2().text_xl().font_weight(FontWeight::SEMIBOLD).child(title))
                            .children(body),
                    ),
                )
                .child(
                    crate::rtl::scrollbar(scroll)
                        .id("settings-scrollbar")
                        .mode(crate::folder_view::scrollbar_mode()),
                ),
        )
        .into_any_element()
}

/// Marks a setting's row for a moment and scrolls the page to it at its first paint (a search result or a related setting was
/// picked: issue 126).
fn mark_found(title: String, window: &mut Window, cx: &mut App) {
    FIND.with(|f| *f.borrow_mut() = Some(FindTarget { title, scrolled: false }));
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(FIND_MARK_FOR).await;
            let _ = cx.update(|window, _| {
                FIND.with(|f| *f.borrow_mut() = None);
                window.refresh();
            });
        })
        .detach();
}

/// "İlgili ayarlar" at the end of a sub-page (`settings_related`): each a row with the setting's title and where it is; a click
/// opens that sub-page with the row marked.
fn related_rows(p: &Palette, sub: Sub) -> Vec<AnyElement> {
    // (not to a page this system does not have: on Linux the Dock's, which Appearance links to)
    let ready = |to: Sub| crate::settings_nav::SUBS.iter().any(|i| i.sub == to && i.ready);
    let links: Vec<_> = crate::settings_related::related(sub).iter().filter(|(to, _)| ready(*to)).collect();
    if links.is_empty() {
        return Vec::new();
    }
    let mut out = vec![section(p, t!("Related settings"))];
    for (i, &&(to, title)) in links.iter().enumerate() {
        let shown = crate::i18n::t(title);
        out.push(
            shell(p)
                .id(("settings-related", i))
                .cursor_pointer()
                .hover(|s| s.bg(p.pressed))
                .on_click(move |_, window, cx| {
                    open_place(Place::sub(to), cx);
                    mark_found(shown.to_string(), window, cx);
                    window.refresh();
                })
                .child(
                    h_flex()
                        .min_h(px(48.))
                        .px_4()
                        .py_2()
                        .gap_4()
                        .items_center()
                        .child(Icon::new(crate::rtl::facing(nav::info(to).icon)).size(px(16.)).flex_shrink_0().text_color(p.text_secondary))
                        .child(div().flex_1().min_w_0().text_sm().child(shown))
                        .child(div().flex_shrink_0().text_xs().text_color(p.text_secondary).child(path_text(to)))
                        .child(Icon::new(crate::rtl::facing(L::ChevronRight)).size(px(14.)).flex_shrink_0().text_color(p.text_secondary)),
                )
                .into_any_element(),
        );
    }
    out
}

/// "Dosyalar › Arşivler": where a sub-page is, for a search result.
fn path_text(sub: Sub) -> String {
    let info = nav::info(sub);
    let cat = nav::CATS.iter().find(|c| c.0 == info.cat).map(|c| crate::i18n::t(c.2)).unwrap_or_default();
    if nav::subs(info.cat).len() > 1 { format!("{cat} › {}", crate::i18n::t(info.shown_name())) } else { cat.to_string() }
}

/// The path above a sub-page's title: its category's name, a click away from the category's cards.
fn path_row(p: &Palette, cat: Cat, cat_name: &str) -> AnyElement {
    h_flex()
        .id("settings-path")
        .gap_1()
        .items_center()
        .text_sm()
        .text_color(p.text_secondary)
        .cursor_pointer()
        .hover(|s| s.text_color(p.text))
        .on_click(move |_, window, cx| {
            open_place(Place::cat(cat), cx);
            window.refresh();
        })
        .child(Icon::new(crate::rtl::facing(L::ChevronLeft)).size(px(14.)))
        .child(cat_name.to_string())
        .into_any_element()
}

/// A sub-page's card in its category: icon, name, one line on what is in it; a click opens it.
fn sub_card(p: &Palette, i: usize, info: &'static nav::SubInfo) -> AnyElement {
    let sub = info.sub;
    let name = crate::i18n::t(info.shown_name());
    let title = if experimental_sub(sub) { format!("{name} ({})", t!("experimental")) } else { name.to_string() };
    shell(p)
        .id(("settings-sub", i))
        .cursor_pointer()
        .hover(|s| s.bg(p.pressed))
        .on_click(move |_, window, cx| {
            open_place(Place::sub(sub), cx);
            window.refresh();
        })
        .child(card_body(
            p,
            crate::rtl::facing(info.icon),
            title.into(),
            Some(crate::i18n::t(info.blurb).into()),
            Some(Icon::new(crate::rtl::facing(L::ChevronRight)).size(px(14.)).text_color(p.text_secondary).into_any_element()),
        ))
        .into_any_element()
}

/// Quick search: on/off, its shortcut (recorded like the keyboard shortcuts), web engine,
/// bookmarks.
fn quick_search_cards(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    let capture = crate::quick_search::CAPTURE_ACTION;
    let waiting = crate::keymap_editor::capturing(cx).as_deref() == Some(capture);
    let shown: SharedString = if waiting { t!("Press keys…").into() } else { crate::keymap_editor::pretty(&s.quick_search_keys).into() };
    let keys_desc = match crate::quick_search::problem() {
        Some(rf_win::hotkey::HotkeyError::Taken) if s.quick_search => t!("Another app uses this shortcut (ChatGPT, Gemini, PowerToys…): choose another one"),
        Some(rf_win::hotkey::HotkeyError::Invalid) if s.quick_search => t!("This shortcut can't be used: choose a key with Ctrl, Alt, Shift or Win"),
        #[cfg(target_os = "linux")]
        Some(rf_win::hotkey::HotkeyError::Unsupported) if s.quick_search => {
            t!("Only KDE lets a program have such a shortcut. On another desktop, add one in its keyboard settings that runs this program with --quick-search")
        }
        _ => t!("Click and press the new keys to change it"),
    };
    let warn = s.quick_search && crate::quick_search::problem().is_some();
    let pill = div()
        .id("qs-keys")
        .px_3()
        .py_1()
        .rounded(px(4.))
        .border_1()
        .border_color(if warn { p.danger } else { p.border })
        .text_sm()
        .cursor_pointer()
        .text_color(if waiting { p.accent } else { p.text })
        .hover(|d| d.bg(p.pressed))
        .when(waiting, |d| d.bg(p.selection))
        .child(shown)
        .on_click(move |_, window, cx| {
            crate::keymap_editor::start(capture.to_string(), cx);
            window.refresh();
        })
        .into_any_element();
    vec![
        card(
            p,
            L::Search,
            "HyperSearch",
            Some(if s.run_in_background {
                t!("A shortcut from anywhere: apps, files, folders, bookmarks and the web")
            } else {
                t!("A shortcut from anywhere: apps, files, folders, bookmarks and the web. To use it with no window open, turn on running in the background under Advanced")
            }),
            sw("quick-search", p, s.quick_search, |s, v| s.quick_search = v),
        ),
        card(p, L::Keyboard, t!("Shortcut"), Some(keys_desc), pill),
        card(
            p,
            L::Globe,
            t!("Web search"),
            None,
            dropdown(
                "web-search",
                p,
                s.web_search,
                vec![
                    (crate::settings::WebSearch::Google, "Google".into()),
                    (crate::settings::WebSearch::Bing, "Bing".into()),
                    (crate::settings::WebSearch::DuckDuckGo, "DuckDuckGo".into()),
                    (crate::settings::WebSearch::Yandex, "Yandex".into()),
                ],
                |s, v| s.web_search = v,
            ),
        ),
        card(
            p,
            L::Bookmark,
            t!("Search Chrome and Edge bookmarks too"),
            Some(t!("Bookmarks are read on this PC and sent nowhere")),
            sw("qs-bookmarks", p, s.quick_search_bookmarks, |s, v| s.quick_search_bookmarks = v),
        ),
        card(
            p,
            L::Clock,
            t!("Show recent items when empty"),
            Some(t!("When off, HyperSearch stays empty until something is typed")),
            sw("qs-recent", p, s.quick_search_recent, |s, v| s.quick_search_recent = v),
        ),
    ]
}

fn general(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    let mut v = vec![
        card(
            p,
            L::Languages,
            t!("Language"),
            None,
            dropdown(
                "lang",
                p,
                s.language,
                std::iter::once((Lang::System, t!("Use system setting").to_string()))
                    .chain(Lang::all().into_iter().map(|l| (l, l.native_name().to_string())))
                    .collect(),
                |s, v| s.language = v,
            ),
        ),
        card(
            p,
            L::CalendarClock,
            t!("Date format"),
            Some(if cfg!(windows) { t!("Application: recent times as \"5 min ago\", older ones in Windows' format; System: always Windows' date and time format; Universal: 2026-11-05 13:45") } else { t!("Application: recent times as \"5 min ago\", older ones in the system's format; System: always the system's date and time format; Universal: 2026-11-05 13:45") }),
            dropdown(
                "datefmt",
                p,
                s.date_format,
                vec![
                    (DatePref::Application, t!("Application").into()),
                    (DatePref::System, t!("System").into()),
                    (DatePref::Universal, t!("Universal").into()),
                ],
                |s, v| s.date_format = v,
            ),
        ),
    ];
    let startup_dd = dropdown(
        "startup",
        p,
        s.startup,
        vec![
            (StartupPref::Continue, t!("Continue where you left off").into()),
            (StartupPref::NewTab, t!("Open a new tab").into()),
            (StartupPref::Pages, t!("Open specific pages").into()),
        ],
        |s, v| s.startup = v,
    );
    let pages = s.startup_pages.clone();
    let pp = *p;
    part_at(v.len(), Sub::GeneralStartup);
    v.push(expander(
        "startup",
        p,
        L::Power,
        t!("Startup settings"),
        None,
        Some(startup_dd),
        move || {
            let mut rows: Vec<AnyElement> = pages
                .iter()
                .enumerate()
                .map(|(i, page)| {
                    let shown = if page.is_empty() { t!("Home #2").to_string() } else { page.clone() };
                    sub(
                        &pp,
                        &shown,
                        None,
                        button(("sp-del", i), &pp, t!("Remove"), move |_, cx| settings::update(cx, |s| {
                            if i < s.startup_pages.len() {
                                s.startup_pages.remove(i);
                            }
                        })),
                    )
                })
                .collect();
            rows.push(sub(
                &pp,
                t!("Specific pages"),
                Some(t!("Opens when \"Open specific pages\" is selected.")),
                button("sp-use", &pp, t!("Use currently open tabs"), |_, cx| {
                    settings::update(cx, |s| {
                        s.startup_pages = s.session_tabs.clone();
                        s.startup = StartupPref::Pages;
                    })
                }),
            ));
            rows
        },
        cx,
    ));
    // the suggestions (suggest.rs): Quick setup on Home, the tips' strip
    #[cfg(windows)]
    v.push(card(
        p,
        L::Wand,
        t!("Quick setup"),
        Some(t!("At the top of Home, what we suggest to get the most out of rustyfiles")),
        button("quick-setup", p, t!("Show on Home"), |_, cx| settings::update(cx, |s| s.quick_setup_closed = false)),
    ));
    #[cfg(windows)]
    v.push(card(
        p,
        L::Sparkles,
        t!("Suggestions"),
        Some(t!("A one-line suggestion at the window's foot when it would help: each once, at most one a day")),
        sw("tips", p, !s.tips_off, |s, v| s.tips_off = !v),
    ));
    part_at(v.len(), Sub::Tabs);
    v.push(card(
        p,
        L::Plus,
        t!("A new tab opens"),
        Some(t!("Ctrl+T, the + button and the tab menu. Duplicate tab (Ctrl+Shift+K) always opens the same folder.")),
        dropdown(
            "new-tab-opens",
            p,
            s.new_tab_opens,
            vec![
                (crate::settings::NewTabOpens::Home, t!("Home").to_string()),
                (crate::settings::NewTabOpens::Current, t!("The current folder").to_string()),
                (crate::settings::NewTabOpens::Folder, t!("A folder of my choice").to_string()),
            ],
            |s, v| s.new_tab_opens = v,
        ),
    ));
    // the folder of "Seçtiğim klasör" (D532 on GitHub Discussions)
    if s.new_tab_opens == crate::settings::NewTabOpens::Folder {
        let shown = if s.new_tab_folder.is_empty() { t!("None chosen yet: new tabs open Home").to_string() } else { s.new_tab_folder.clone() };
        v.push(card(
            p,
            L::FolderOpen,
            t!("The new tab's folder"),
            Some(&shown),
            button("new-tab-folder", p, t!("Choose a folder…"), |_, cx| {
                // (on the shell thread, never inside the click: see the index's "Klasör ekle…")
                let (tx, rx) = futures::channel::oneshot::channel::<Option<std::path::PathBuf>>();
                let title = t!("The new tab's folder").to_string();
                rf_win::sta::run(move |owner| {
                    let _ = tx.send(rf_win::dialogs::pick(owner, &title, rf_win::dialogs::Pick::Folder));
                });
                cx.spawn(async move |cx| {
                    let Ok(Some(dir)) = rx.await else { return };
                    let d = dir.to_string_lossy().to_string();
                    cx.update(|cx| settings::update(cx, |s| s.new_tab_folder = d));
                })
                .detach();
            }),
        ));
    }
    v.push(card(
        p,
        L::X,
        t!("When the last tab is closed"),
        Some(t!("Ctrl+W or the tab's X button, with one tab left in the window")),
        dropdown(
            "last-tab-close",
            p,
            s.last_tab_close,
            vec![(crate::settings::LastTabClose::Window, t!("Close window").to_string()), (crate::settings::LastTabClose::Home, t!("Go to Home").to_string())],
            |s, v| s.last_tab_close = v,
        ),
    ));
    v.push(card(p, L::SquarePlus, t!("Always switch to the newly opened tab"), None, sw("focus-tab", p, s.focus_new_tab, |s, v| s.focus_new_tab = v)));
    part_at(v.len(), Sub::ContextMenu);
    v.push(card(
        p,
        L::PanelLeftOpen,
        t!("Variants as buttons beside their command"),
        Some(t!("In the right-click menu, running as administrator, opening in a new tab, turning left and moving to the other pane are small buttons at the left of their main command's row. Off, each is a row of its own.")),
        sw("menu-side", p, s.menu_side_buttons, |s, v| s.menu_side_buttons = v),
    ));
    v.push(card(
        p,
        L::ListPlus,
        t!("Always show every command in the right-click menu"),
        Some(t!("Off, the commands needed less often (Duplicate, Programs using it, Delete permanently, Create shortcut, alias, disk usage…) are left out of the menu; Shift+right-click shows them all.")),
        sw("menu-all", p, s.menu_show_all, |s, v| s.menu_show_all = v),
    ));
    part_at(v.len(), Sub::Tabs);
    v.push(card(
        p,
        L::X,
        t!("Close buttons on tabs"),
        Some(t!("Off, the room goes to the tab's name; a tab closes with a middle click or Ctrl+W")),
        sw("tab-close-btn", p, s.tab_close_buttons, |s, v| s.tab_close_buttons = v),
    ));
    v.push(card(
        p,
        L::ArrowUpToLine,
        t!("Tabs reach the top of the screen when the window is maximized"),
        Some(t!("Throw the pointer to the very top of the screen and click a tab. Off, the strip above the tabs stays for grabbing the window.")),
        sw("tabs-reach-top", p, s.tabs_reach_top, |s, v| s.tabs_reach_top = v),
    ));
    v.push(card(
        p,
        L::TextCursorInput,
        t!("Type in the address bar of a new tab"),
        Some(t!("Ctrl+T and the + button: type or paste a path at once")),
        sw("new-tab-address", p, s.new_tab_address, |s, v| s.new_tab_address = v),
    ));
    v.push(card(
        p,
        L::Keyboard,
        t!("Switch tabs with Ctrl+1–9"),
        Some(t!("Ctrl+1–8 jumps to that tab; Ctrl+9 jumps to the last or 9th tab.")),
        sw("ctrl-number-tabs", p, s.ctrl_number_tabs, |s, v| s.ctrl_number_tabs = v),
    ));
    if s.ctrl_number_tabs {
        v.push(card(
            p,
            L::ArrowRight,
            t!("Ctrl+9 switches to the last tab"),
            Some(t!("When off, Ctrl+9 switches to the 9th tab.")),
            sw("ctrl-9-last-tab", p, s.ctrl_9_last_tab, |s, v| s.ctrl_9_last_tab = v),
        ));
    }
    v.push(card(
        p,
        L::Settings,
        t!("Open Settings and the Recycle Bin in a new tab"),
        Some(t!("The open folder stays where it is. From Home or from one of the two pages they open in the same tab.")),
        sw("pages-new-tab", p, s.pages_in_new_tab, |s, v| s.pages_in_new_tab = v),
    ));
    v.push(card(
        p,
        L::AppWindow,
        t!("Open folders from other programs in a new window"),
        Some(t!("When Win+E, the desktop or another program opens a folder, it gets a new window instead of a new tab in the open window.")),
        sw("launch-newwin", p, s.launch_in_new_window, |s, v| s.launch_in_new_window = v),
    ));
    v.push(card(
        p,
        L::Save,
        t!("Open saved sessions in this window"),
        Some(t!("A session opened from the tab menu replaces this window's tabs instead of opening a new window (the closed tabs come back with Ctrl+Shift+T).")),
        sw("session-here", p, s.sessions_in_this_window, |s, v| s.sessions_in_this_window = v),
    ));

    part_at(v.len(), Sub::TwinPane);
    v.push(section(p, t!("Dual pane #2")));
    v.push(card(p, L::Columns2, t!("Open new tabs in dual pane"), None, sw("dual-new", p, s.dual_pane_new_tabs, |s, v| s.dual_pane_new_tabs = v)));
    {
        use crate::settings::DualPaneClose as C;
        v.push(card(
            p,
            L::PanelRightClose,
            t!("Pane that closes when dual pane is switched off"),
            None,
            dropdown(
                "dual-close",
                p,
                s.dual_pane_close,
                vec![(C::Right, t!("The right one").to_string()), (C::Left, t!("The left one").to_string()), (C::Inactive, t!("The one not in use").to_string())],
                |s, v| s.dual_pane_close = v,
            ),
        ));
    }
    if s.dual_pane_new_tabs {
        v.push(card(
            p,
            L::Square,
            t!("Open \"Show in folder\" requests in a single pane"),
            Some(t!("When another program (a browser's downloads, for example) asks to show a file in its folder, the tab opens with one pane, so the selected file is easy to see")),
            sw("reveal-single", p, s.reveal_single_pane, |s, v| s.reveal_single_pane = v),
        ));
    }
    v.push(card(
        p,
        L::FolderOpen,
        t!("Each pane's path in dual pane"),
        Some(t!("Each pane shows its own folder's path above it; the address bar shows only the active pane's")),
        sw("dual-paths", p, s.dual_pane_paths, |s, v| s.dual_pane_paths = v),
    ));
    v.push(card(
        p,
        L::Columns2,
        t!("Dual pane: both panes' folders on the tab"),
        Some(t!("A dual-pane tab shows both panes' folders in its title, left pane first; the focused pane's part is highlighted")),
        sw("dual-tab-titles", p, s.dual_pane_tab_titles, |s, v| s.dual_pane_tab_titles = v),
    ));
    v.push(card(
        p,
        L::SquareSplitHorizontal,
        t!("Dual pane orientation"),
        None,
        dropdown(
            "dual-dir",
            p,
            s.dual_pane_vertical,
            vec![(true, t!("Side by side").into()), (false, t!("Stacked #2").into())],
            |s, v| s.dual_pane_vertical = v,
        ),
    ));

    part_at(v.len(), Sub::ContextMenu);
    v.push(section(p, t!("Context menu")));
    let m = s.menu.clone();
    let pp = *p;
    v.push(expander(
        "ctx",
        p,
        L::SquareMenu,
        t!("Context menu options"),
        Some(t!("Which commands appear in the menu")),
        None,
        move || {
            type Set = fn(&mut Settings, bool);
            let rows: [(&str, bool, Set); 19] = [
                (t!("Open in new tab"), m.open_in_new_tab, |s, v| s.menu.open_in_new_tab = v),
                (t!("Open in new tab in background"), m.open_in_background_tab, |s, v| s.menu.open_in_background_tab = v),
                (t!("Open in new window"), m.open_in_new_window, |s, v| s.menu.open_in_new_window = v),
                (t!("Copy item path"), m.copy_path, |s, v| s.menu.copy_path = v),
                (t!("Create shortcut"), m.create_shortcut, |s, v| s.menu.create_shortcut = v),
                (t!("Pin to sidebar"), m.pin, |s, v| s.menu.pin = v),
                (t!("Compress / Extract"), m.compress, |s, v| s.menu.compress = v),
                (t!("Convert"), m.convert, |s, v| s.menu.convert = v),
                (t!("Tags"), m.tags, |s, v| s.menu.tags = v),
                (t!("Select"), m.select, |s, v| s.menu.select = v),
                (t!("Add to shelf"), m.shelf, |s, v| s.menu.shelf = v),
                (t!("Open in terminal"), m.terminal, |s, v| s.menu.terminal = v),
                (t!("Send to"), m.send_to, |s, v| s.menu.send_to = v),
                (t!("Print"), m.print, |s, v| s.menu.print = v),
                (t!("Move to a folder"), m.move_to, |s, v| s.menu.move_to = v),
                (t!("Open"), m.open, |s, v| s.menu.open = v),
                (t!("Properties"), m.properties, |s, v| s.menu.properties = v),
                (t!("Refresh"), m.refresh, |s, v| s.menu.refresh = v),
                (t!("Show hidden items"), m.show_hidden, |s, v| s.menu.show_hidden = v),
            ];
            rows.into_iter()
                .enumerate()
                .map(|(i, (label, on, set))| {
                    // (Create shortcut is one of the seldom-used commands, which come with Shift+F10 (Shift+right-click is Windows' classic menu, issue 833): said here, where its switch is, since
                    // a Discord report took the switch for broken)
                    let hint = (label == t!("Create shortcut")).then(|| t!("Comes with Shift+right-click or Shift+F10, or with \"Always show every command in the right-click menu\" on"));
                    sub(&pp, label, hint, switch(("ctx-sw", i), &pp, on, move |_, cx| settings::update(cx, |s| set(s, !on))))
                })
                .collect()
        },
        cx,
    ));
    v.push(card(
        p,
        L::Replace,
        t!("Convert ring"),
        Some(t!("Middle-click a file, or pause for a moment while dragging files over the folder they came from, and their formats open around the pointer. Stay on a format to open its conversion settings.")),
        sw("convert-ring", p, s.menu.convert_ring, |s, v| s.menu.convert_ring = v),
    ));
    // (what follows is about the commands and pictures of Windows' own menus: a menu on Linux has only ours)
    #[cfg(windows)]
    v.push(card(
        p,
        L::Ellipsis,
        t!("Move shell extensions to a submenu"),
        Some(t!("When off, items from other apps are listed at the end of the menu.")),
        sw("shell-sub", p, s.menu.shell_submenu, |s, v| s.menu.shell_submenu = v),
    ));
    // Windows' pictures in the menus without the rest of the Explorer look (issue 407); in that look they are there already
    #[cfg(windows)]
    if !s.windows_file_explorer_theme {
        v.push(card(
            p,
            L::Image,
            t!("Windows icons in menus"),
            Some(t!("Windows File Explorer's icons in the right-click menus, with the rest of the look unchanged")),
            sw("menu-win-icons", p, s.menu_windows_icons, |s, v| s.menu_windows_icons = v),
        ));
    }
    #[cfg(windows)]
    v.push(card(
        p,
        L::ListFilter,
        t!("When a command is in both menus, show the classic one"),
        Some(t!("Some programs (NanaZip, for one) add their commands to Windows 11's new menu and to the classic one; the menu lists only one of them. Off keeps the new menu's, on keeps the classic one.")),
        sw("classic-cmds", p, s.menu.prefer_classic_commands, |s, v| s.menu.prefer_classic_commands = v),
    ));
    #[cfg(windows)]
    v.push(card(
        p,
        L::Layers,
        t!("Programs' commands"),
        Some(t!("Those of Windows 11's new menu, those of the classic one, or both.")),
        dropdown(
            "program-cmds",
            p,
            s.menu.program_commands,
            vec![
                (ProgramCommands::Both, t!("Both").to_string()),
                (ProgramCommands::NewMenu, t!("Only the new menu").to_string()),
                (ProgramCommands::Classic, t!("Only the classic menu").to_string()),
            ],
            |s, v| s.menu.program_commands = v,
        ),
    ));
    #[cfg(windows)]
    v.push(hidden_commands_card(p, s));
    #[cfg(windows)]
    v.push(card(
        p,
        L::Menu,
        t!("Always the classic Windows menu"),
        Some(t!("A right click opens Windows' classic menu instead of rustyfiles' menu")),
        sw("always-classic", p, s.menu.always_classic, |s, v| s.menu.always_classic = v),
    ));
    // (Shift+right-click opened the classic menu until issue 833; kept as a choice, off)
    #[cfg(windows)]
    v.push(card(
        p,
        L::Menu,
        t!("Shift+right-click opens Windows' classic menu"),
        Some(t!("Off, Shift+right-click opens rustyfiles' menu with every command.")),
        sw("shift-classic", p, s.menu.shift_classic, |s, v| s.menu.shift_classic = v),
    ));
    #[cfg(windows)]
    v.push(card(
        p,
        L::Clock,
        t!("rustyfiles' menu on Recent items"),
        Some(t!("A right click on Home's recent items opens rustyfiles' menu instead of Windows' own")),
        sw("home-recent-menu", p, s.menu.home_recent_own_menu, |s, v| s.menu.home_recent_own_menu = v),
    ));
    #[cfg(windows)]
    v.push(card(
        p,
        L::Zap,
        t!("Prepare the menu ahead"),
        Some(t!("When the pointer rests on an item, its menu is built in the background, so that a right click opens it at once. Windows' shell extensions then run for items never right-clicked too.")),
        sw("prepare-menu", p, s.menu.prepare_on_hover, |s, v| s.menu.prepare_on_hover = v),
    ));
    #[cfg(windows)]
    v.push(card(
        p,
        L::Gauge,
        t!("Write the menu's timings to the log"),
        Some(t!("Each right click writes one line to the log file with how long the menu waited at each step: if the menu opens at once but Windows' commands come late, add that line to your bug report.")),
        sw("menu-timings", p, s.menu.log_timings, |s, v| s.menu.log_timings = v),
    ));

    part_at(v.len(), Sub::Scrolling);
    v.push(section(p, t!("Scrolling")));
    v.push(card(p, L::ChevronsUpDown, t!("Smooth scrolling"), None, sw("smooth", p, s.smooth_scroll, |s, v| s.smooth_scroll = v)));
    part_at(v.len(), Sub::Shortcuts);
    #[cfg(windows)]
    v.extend(crate::snip::settings_cards(p, s));
    v
}

/// Background tint presets (Files' "Background color").
const TINTS: [(&str, u32); 15] = [
    ("Goldenrod", 0xC19C00),
    ("Orange", 0xCA5010),
    ("Brick red", 0xA4262C),
    ("Red", 0xD13438),
    ("Rose", 0xE3008C),
    ("Purple", 0x881798),
    ("Iris", 0x8764B8),
    ("Blue", 0x0078D4),
    ("Sea", 0x038387),
    ("Mint", 0x00B294),
    ("Green", 0x107C10),
    ("Camouflage", 0x486860),
    ("Storm", 0x4C4A48),
    ("Blue gray", 0x515C6B),
    ("Gray", 0x7A7574),
];

/// The background material card. While Glass is in use (chosen, or forced for this run) a note under it says what the material
/// costs; if the engine gave up on a window, another note says why that window is on Mica.
/// The letter of a drive's root ("V:" or "V:\"), in capitals; `None` for any other path.
pub(crate) fn drive_letter(path: &std::path::Path) -> Option<char> {
    let s = path.to_string_lossy();
    let rest = s.strip_suffix(['\\', '/']).unwrap_or(&s);
    let mut c = rest.chars();
    match (c.next(), c.next(), c.next()) {
        (Some(l), Some(':'), None) if l.is_ascii_alphabetic() => Some(l.to_ascii_uppercase()),
        _ => None,
    }
}

/// Hides a drive from the lists of places, or shows it again: the setting's letters, each once, in order.
pub(crate) fn set_drive_hidden(s: &mut Settings, letter: char, hide: bool) {
    let mut mask = rf_win::drives::mask_of_letters(&s.hidden_drives);
    if let Some(bit) = rf_win::drives::letter_bit(letter) {
        if hide { mask |= bit } else { mask &= !bit }
    }
    s.hidden_drives = rf_win::drives::letters_of_mask(mask).into_iter().map(String::from).collect();
}

/// Which drives are listed: a button per drive letter that is there now (and per letter the setting names, there or not), pressed
/// in while the drive is hidden.
fn hidden_drives_card(p: &Palette, s: &Settings) -> AnyElement {
    let hidden = rf_win::drives::mask_of_letters(&s.hidden_drives);
    let by_explorer = rf_win::drives::policy_hidden();
    let present = rf_win::drives::drive_mask();
    let mut row = h_flex().flex_wrap().gap_2().items_center().justify_end();
    for (i, letter) in rf_win::drives::letters_of_mask(present | hidden).into_iter().enumerate() {
        let bit = rf_win::drives::letter_bit(letter).unwrap_or(0);
        let (off, forced) = (hidden & bit != 0, by_explorer & bit != 0);
        row = row.child(
            h_flex()
                .id(("drive-hide", i))
                .h(px(28.))
                .px_2p5()
                .gap_1p5()
                .items_center()
                .rounded(theme::RADIUS_SM)
                .border_1()
                .border_color(if off { p.accent } else { p.border })
                .bg(p.hover)
                .text_sm()
                .when(off || forced, |d| d.text_color(p.text_secondary))
                .cursor_pointer()
                .hover(|d| d.bg(p.pressed))
                .child(Icon::new(if off || forced { L::EyeOff } else { L::Eye }).size(px(14.)))
                .child(format!("{letter}:"))
                .on_click(move |_, _, cx| settings::update(cx, move |s| set_drive_hidden(s, letter, !off))),
        );
    }
    card(
        p,
        L::HardDrive,
        t!("Hidden drives"),
        Some(t!("A drive you hide is not shown in the sidebar, on the Home page or in the address bar's list of drives; you can still open it by typing its address. Drives that Explorer hides are hidden here too.")),
        row.into_any_element(),
    )
}

/// Programs' commands left out of the right-click menu one by one: a button per command seen in a menu since rustyfiles started (and
/// per command hidden, seen or not), pressed in while it is hidden; a click hides or shows it.
/// The More menu's commands, each a button that leaves it out of the menu or brings it back (issue 406: a command switched off on the
/// bar falls into More, as it always did; this is for the ones not wanted anywhere). Exit has its own switch above.
fn more_hidden_row(p: &Palette, bar_hidden: &[String]) -> AnyElement {
    const MORE: [(&str, &str); 8] = [
        ("undo", "Undo"),
        ("redo", "Redo"),
        ("selectall", "Select all"),
        ("selectnone", "Select none"),
        ("invertsel", "Invert selection"),
        ("selectsame", "Select the same type"),
        ("props", "Properties"),
        ("settings", "Settings"),
    ];
    let mut row = h_flex().flex_wrap().gap_2().items_center().justify_end();
    for (i, (key, label)) in MORE.into_iter().enumerate() {
        let name = format!("{}{key}", crate::ctx_menu::MORE_HIDE_PREFIX);
        let off = bar_hidden.iter().any(|h| *h == name);
        row = row.child(
            h_flex()
                .id(("more-hide", i))
                .h(px(28.))
                .px_2p5()
                .gap_1p5()
                .items_center()
                .rounded(theme::RADIUS_SM)
                .border_1()
                .border_color(if off { p.accent } else { p.border })
                .bg(p.hover)
                .text_sm()
                .when(off, |d| d.text_color(p.text_secondary))
                .cursor_pointer()
                .hover(|d| d.bg(p.pressed))
                .child(Icon::new(if off { L::EyeOff } else { L::Eye }).size(px(14.)))
                .child(crate::i18n::t(label).to_string())
                .on_click(move |_, _, cx| {
                    let name = name.clone();
                    settings::update(cx, move |s| {
                        if off {
                            s.toolbar_hidden.retain(|h| *h != name);
                        } else if !s.toolbar_hidden.contains(&name) {
                            s.toolbar_hidden.push(name);
                        }
                    })
                }),
        );
    }
    sub(p, t!("Hidden from the More menu"), Some(t!("Click a command to leave it out of the More menu; click it again to bring it back. Commands taken off the bar go into More.")), row.into_any_element())
}

#[cfg(windows)]
fn hidden_commands_card(p: &Palette, s: &Settings) -> AnyElement {
    use crate::ctx_menu::CommandOrigin;
    let mut all: Vec<(String, String, Option<CommandOrigin>)> = crate::ctx_menu::seen_commands().into_iter().map(|(k, shown, o)| (k, shown, Some(o))).collect();
    for h in &s.menu.hidden_commands {
        if !all.iter().any(|(k, _, _)| k == h) {
            all.push((h.clone(), h.clone(), None));
        }
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let mut row = h_flex().flex_wrap().gap_2().items_center().justify_end();
    if all.is_empty() {
        row = row.child(div().text_sm().text_color(p.text_tertiary).child(t!("No menu has been opened yet")));
    }
    for (i, (key, shown, origin)) in all.into_iter().enumerate() {
        let off = s.menu.hidden_commands.contains(&key);
        let tip: SharedString = match origin {
            Some(CommandOrigin::NewMenu) => t!("From Windows 11's new menu").into(),
            Some(CommandOrigin::Classic) => t!("From the classic menu").into(),
            None => t!("Hidden").into(),
        };
        row = row.child(
            h_flex()
                .id(("cmd-hide", i))
                .h(px(28.))
                .px_2p5()
                .gap_1p5()
                .items_center()
                .rounded(theme::RADIUS_SM)
                .border_1()
                .border_color(if off { p.accent } else { p.border })
                .bg(p.hover)
                .text_sm()
                .when(off, |d| d.text_color(p.text_secondary))
                .cursor_pointer()
                .hover(|d| d.bg(p.pressed))
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
                .child(Icon::new(if off { L::EyeOff } else { L::Eye }).size(px(14.)))
                .child(div().max_w(px(260.)).overflow_hidden().text_ellipsis().whitespace_nowrap().child(shown))
                .on_click(move |_, _, cx| {
                    let key = key.clone();
                    settings::update(cx, move |s| {
                        if off {
                            s.menu.hidden_commands.retain(|h| *h != key);
                        } else if !s.menu.hidden_commands.contains(&key) {
                            s.menu.hidden_commands.push(key);
                        }
                    })
                }),
        );
    }
    card(
        p,
        L::EyeOff,
        t!("Hidden commands"),
        Some(t!("Click a command to leave it out of the right-click menu, and again to show it. Listed: the commands seen in menus since rustyfiles started, and the hidden ones.")),
        row.into_any_element(),
    )
}

/// The cloud and WSL places hidden from the sidebar one by one (its menu: "Hide this place"): a click shows one again.
fn hidden_places_card(p: &Palette, s: &Settings) -> AnyElement {
    let mut row = h_flex().flex_wrap().gap_2().items_center().justify_end();
    for (i, path) in s.hidden_places.iter().enumerate() {
        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
        let key = path.clone();
        row = row.child(
            h_flex()
                .id(("place-hide", i))
                .h(px(28.))
                .px_2p5()
                .gap_1p5()
                .items_center()
                .rounded(theme::RADIUS_SM)
                .border_1()
                .border_color(p.accent)
                .bg(p.hover)
                .text_sm()
                .text_color(p.text_secondary)
                .cursor_pointer()
                .hover(|d| d.bg(p.pressed))
                .child(Icon::new(L::EyeOff).size(px(14.)))
                .child(name)
                .on_click(move |_, _, cx| {
                    let key = key.clone();
                    settings::update(cx, move |s| s.hidden_places.retain(|h| *h != key))
                }),
        );
    }
    card(
        p,
        L::Cloud,
        t!("Places hidden from the sidebar"),
        Some(t!("The places you hid from the sidebar one by one. Click one to show it again.")),
        row.into_any_element(),
    )
}

/// The colours offered for the accent (Fluent's own set): blue, purple, magenta, red, orange, yellow, green, teal, grey.
pub(crate) const ACCENT_CHOICES: [u32; 9] = [0x0078D4, 0x8764B8, 0xE3008C, 0xE81123, 0xF7630C, 0xFFB900, 0x107C10, 0x00B7C3, 0x69797E];

/// What the accent setting holds after the user wrote a colour of their own: the colour as it is kept, or what to tell them.
pub(crate) fn accent_answer(text: &str) -> Result<String, String> {
    rf_win::accent::parse_hex(text).map(rf_win::accent::to_hex).ok_or_else(|| t!("Write the color as #RRGGBB, for example #F7630C.").to_string())
}

/// The accent colour: Windows' own, one of a few, or any colour written as #RRGGBB.
fn accent_card(p: &Palette, s: &Settings) -> AnyElement {
    let current = rf_win::accent::parse_hex(&s.accent_color);
    let chip = |id: &'static str, label: &'static str, on: bool, p: &Palette| {
        div()
            .id(id)
            .h(px(28.))
            .px_3()
            .flex()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .border_1()
            .border_color(if on { p.accent } else { p.border })
            .bg(p.hover)
            .text_sm()
            .cursor_pointer()
            .hover(|d| d.bg(p.pressed))
            .child(label)
    };
    let mut row = h_flex().flex_wrap().gap_2().items_center().justify_end().child(chip("accent-windows", if cfg!(windows) { t!("Windows' color") } else { t!("The desktop's color") }, current.is_none(), p).on_click(|_, _, cx| settings::update(cx, |s| s.accent_color.clear())));
    // the swatches as one block: on a narrow window they go down a line together, not one by one (Discord, 2026-12-01: "the accent
    // colour row wraps too much")
    let mut swatches = h_flex().flex_shrink_0().gap_2().items_center();
    for (i, c) in ACCENT_CHOICES.into_iter().enumerate() {
        let on = current == Some(c);
        swatches = swatches.child(
            div()
                .id(("accent-choice", i))
                .size(px(24.))
                .rounded_full()
                .bg(gpui_kit::rgb(c))
                .border_2()
                .border_color(if on { p.text } else { gpui_kit::transparent_black() })
                .cursor_pointer()
                .on_click(move |_, _, cx| settings::update(cx, move |s| s.accent_color = rf_win::accent::to_hex(c))),
        );
    }
    row = row.child(swatches);
    let custom = current.is_some_and(|c| !ACCENT_CHOICES.contains(&c));
    let shown = s.accent_color.clone();
    row = row.child(chip("accent-own", t!("My own color…"), custom, p).on_click(move |_, window, cx| {
        crate::prompt::show(
            t!("Accent color"),
            Some(t!("Write the color as #RRGGBB, for example #F7630C.").to_string()),
            Some((shown.clone(), "#F7630C".to_string())),
            vec![
                crate::prompt::Button::new(t!("Save"), crate::prompt::Kind::Primary, |text, _, cx| {
                    let color = accent_answer(&text.unwrap_or_default())?;
                    settings::update(cx, move |s| s.accent_color = color);
                    Ok(())
                }),
                crate::prompt::Button::cancel(),
            ],
            window,
            cx,
        );
    }));
    card(
        p,
        L::Palette,
        t!("Accent color"),
        Some(if cfg!(windows) { t!("The color of buttons, the selection and highlights: Windows' own, one of these, or a color you write yourself.") } else { t!("The color of buttons, the selection and highlights: the desktop's own, one of these, or a color you write yourself.") }),
        row.into_any_element(),
    )
}

fn backdrop_card(p: &Palette, s: &Settings) -> AnyElement {
    // On a Windows without materials (before Windows 11 22H2, issue 24) the windows are "Solid" whatever was chosen, and that is the
    // one choice shown: a list of four materials that all look the same would be a lie.
    let choices = if crate::settings::materials_available() {
        vec![
            (BackdropPref::Mica, "Mica".into()),
            (BackdropPref::MicaAlt, "Mica Alt".into()),
            (BackdropPref::Acrylic, t!("Acrylic").into()),
            (BackdropPref::Solid, t!("Solid").into()),
            // a product name: only the "(experimental)" is translated
            (BackdropPref::Glass, "HyperGlass".into()),
        ]
    } else if !cfg!(windows) {
        vec![(BackdropPref::Solid, t!("Solid").into())]
    } else {
        // Windows 10: Acrylic and HyperGlass for the main window only (issue 78); Mica left the window see-through there
        vec![
            (BackdropPref::Solid, t!("Solid").into()),
            (BackdropPref::Acrylic, t!("Acrylic").into()),
            (BackdropPref::Glass, "HyperGlass".into()),
        ]
    };
    let control = dropdown("backdrop", p, s.backdrop_in_use(), choices, |s, v| s.backdrop = v);
    let mut notes: Vec<String> = Vec::new();
    if !crate::settings::materials_available() && s.backdrop_in_use() != BackdropPref::Solid {
        notes.push(t!("On this version of Windows the material is for the main window only; menus and pop-ups stay plain.").to_string());
    }
    if s.backdrop_in_use() == BackdropPref::Glass || crate::glass::forced() {
        notes.push(t!("Bends and frosts what is behind the window like real glass. It watches the screen live and redraws on every change, so it uses more GPU and battery than Mica.").to_string());
        // Only where the windows really are hidden from screenshots: with a capture session (Windows 11 24H2 and the border-free capture
        // permission) they are not, and the line would be untrue. Before the engine has chosen (no window has glass yet) the mode is
        // Off and the line is left out; the page is drawn again once the glass is on the window.
        if rf_win::glass::capture_mode() == rf_win::glass::CaptureMode::Affinity {
            notes.push(t!("On this version of Windows, or while the screenshot border permission is off, rustyfiles windows do not appear in screenshots, recordings or screen sharing.").to_string());
        }
        if let Some(why) = crate::glass::failure() {
            notes.push(t!("Glass could not start: {reason}. Mica is used instead.").replace("{reason}", &why));
        }
    }
    shell(p)
        // (the line about Mica is left out where Windows has no Mica to choose)
        .child(card_body(
            p,
            L::Layers,
            t!("Background material").into(),
            crate::settings::materials_available().then(|| t!("Mica takes a tint from the desktop color; Mica Alt is more colorful.").into()),
            Some(control),
        ))
        .children(notes.into_iter().map(|n| div().pl(px(56.)).pr_4().pb_3().text_xs().text_color(p.text_secondary).child(n)))
        // with Solid: ClearType text (opaque windows; Mica under it otherwise, so that a switch back is instant)
        .when(cfg!(windows) && s.backdrop_in_use() == BackdropPref::Solid, |d| {
            d.child(sub(
                p,
                t!("ClearType text"),
                Some(t!("Windows and solid menus become opaque, and their text is drawn with Windows' ClearType smoothing. Applies to windows opened after the change.")),
                sw("solid-cleartype", p, s.solid_cleartype, |s, v| s.solid_cleartype = v),
            ))
        })
        .into_any_element()
}

// ---------------------------------------------------------------- HyperGlass settings

/// The five HyperGlass values, in the order of the card. The number is also the slider's id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hg {
    Frost,
    Tint,
    Refraction,
    Saturation,
    Surface,
}

impl Hg {
    const ALL: [Hg; 5] = [Hg::Frost, Hg::Tint, Hg::Refraction, Hg::Saturation, Hg::Surface];

    fn get(self, s: &Settings) -> u8 {
        match self {
            Hg::Frost => s.hg_frost,
            Hg::Tint => s.hg_tint,
            Hg::Refraction => s.hg_refraction,
            Hg::Saturation => s.hg_saturation,
            Hg::Surface => s.hg_surface,
        }
        .min(100)
    }

    fn set(self, s: &mut Settings, v: u8) {
        let v = v.min(100);
        match self {
            Hg::Frost => s.hg_frost = v,
            Hg::Tint => s.hg_tint = v,
            Hg::Refraction => s.hg_refraction = v,
            Hg::Saturation => s.hg_saturation = v,
            Hg::Surface => s.hg_surface = v,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Hg::Frost => t!("Frost"),
            Hg::Tint => t!("Tint"),
            Hg::Refraction => t!("Edge refraction"),
            Hg::Saturation => t!("Colour saturation"),
            Hg::Surface => t!("Surface wash"),
        }
    }

    fn desc(self) -> &'static str {
        match self {
            Hg::Frost => t!("How blurred the picture behind the glass is. At the far left the glass is clear."),
            Hg::Tint => t!("How much of the theme's tone lies over the picture. In the dark theme it also dims the picture."),
            Hg::Refraction => t!("How much the edges of the glass bend the picture behind them."),
            Hg::Saturation => t!("How vivid the colours seen through the glass are."),
            Hg::Surface => t!("How strongly the app's own surfaces cover the glass. At the far left there is no cover and text can be hard to read."),
        }
    }
}

/// Width of a slider's track and the thumb's size, in logical px.
const SLIDER_W: f32 = 220.;
const THUMB: f32 = 18.;

/// The value (0..=100) under the pointer: `left` and `width` are the slider's box, the thumb's centre travels from half a thumb
/// inside the left edge to half a thumb inside the right one. `thumb` is the thumb's width AT REST (the classic round one, or the
/// liquid capsule): a thumb that grows while it is held keeps its centre, so the mapping does not change under the pointer.
#[cfg(test)]
fn slider_value_at(x: f32, left: f32, width: f32, thumb: f32) -> u8 {
    slider_position_at(x, left, width, thumb, 100)
}

/// [`slider_value_at`] for a slider over the positions 0..=`max`.
fn slider_position_at(x: f32, left: f32, width: f32, thumb: f32, max: u8) -> u8 {
    let run = (width - thumb).max(1.0);
    (((x - left - thumb / 2.0) / run).clamp(0.0, 1.0) * f32::from(max)).round() as u8
}

/// The slider being dragged right now (its id), `usize::MAX` for none. Together with `cx.has_active_drag()` it says whether to draw
/// the thumb as the held glass lens: the press state of the element is cleared by GPUI when a drag starts.
static HG_DRAG: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);

/// The slider the pointer went down on and has not been let go from (its id), `usize::MAX` for none. A mouse-up anywhere else on the page
/// reaches every slider as a mouse-up-out; only the one that was pressed has a gesture to end.
static SLIDER_HELD: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);

/// What a key does to a slider that has the focus: the new value, or `None` for a key the slider does not take. Arrows move by 1,
/// Shift or Page Up / Down by 10, Home and End jump to the ends.
#[cfg(test)]
fn slider_key(value: u8, key: &str, shift: bool) -> Option<u8> {
    slider_key_in(value, key, shift, 100, 10)
}

/// [`slider_key`] for a slider over the positions 0..=`max` whose big step (Shift, Page Up / Down) is `big`.
fn slider_key_in(value: u8, key: &str, shift: bool, max: u8, big: u8) -> Option<u8> {
    let step = if shift { big } else { 1 };
    let v = value.min(max);
    Some(match key {
        "left" | "down" => v.saturating_sub(step),
        "right" | "up" => v.saturating_add(step).min(max),
        "pagedown" => v.saturating_sub(big),
        "pageup" => v.saturating_add(big).min(max),
        "home" => 0,
        "end" => max,
        _ => return None,
    })
}

/// What a slider drags: which of the five.
#[derive(Clone)]
struct SliderDrag(usize);

struct SliderGhost;
impl Render for SliderGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// A slider for one HyperGlass value: a thin track filled up to a round thumb. A click puts the thumb there, a drag moves it, the arrow
/// keys move it while it has the focus. Every step is applied and drawn at once and written to the file once the steps settle.
fn slider(which: Hg, p: &Palette, value: u8, focus: FocusHandle, dragging: bool) -> AnyElement {
    let spec = SliderSpec {
        id: which as usize,
        max: 100,
        big: 10,
        get: std::rc::Rc::new(move |cx| which.get(cx.global::<Settings>())),
        apply: std::rc::Rc::new(move |v, cx| {
            if which.get(cx.global::<Settings>()) != v {
                settings::update_live(cx, |s| which.set(s, v));
            }
        }),
        release: None,
    };
    slider_for(spec, p, value, focus, dragging)
}

/// What a slider is bound to: the positions 0..=`max` it offers, how to read the current one and what to do for each step. The
/// HyperGlass sliders are positions 0..=100; the Dock page's size slider (`dock::size_slider`) is positions 0..=20.
#[derive(Clone)]
pub(crate) struct SliderSpec {
    /// Tells the sliders apart (focus, drag, the lens): the HyperGlass ones are 0..=4.
    pub id: usize,
    pub max: u8,
    /// The step of Shift and of Page Up / Down.
    pub big: u8,
    /// The position the setting has now (read at a key press).
    pub get: std::rc::Rc<dyn Fn(&App) -> u8>,
    /// A step of a click, a drag or a key: the new position.
    pub apply: SliderStep,
    /// The pointer was let go: nothing more is coming for now. (Not called for keys: see the key handler.)
    pub release: Option<SliderEnd>,
}

/// What a slider does for a step (the new position) and at the end of a gesture.
pub(crate) type SliderStep = std::rc::Rc<dyn Fn(u8, &mut App)>;
pub(crate) type SliderEnd = std::rc::Rc<dyn Fn(&mut App)>;

/// The slider of a [`SliderSpec`], with its box and thumb as the HyperGlass sliders have them.
pub(crate) fn slider_for(spec: SliderSpec, p: &Palette, value: u8, focus: FocusHandle, dragging: bool) -> AnyElement {
    let id = spec.id;
    let max = spec.max.max(1);
    let value = value.min(max);
    let frac = f32::from(value) / f32::from(max);
    let liquid = p.liquid;
    // the width the pointer mapping leaves the thumb at rest (a thumb that grows while held keeps its centre)
    let thumb_w = if liquid { crate::liquid::SL_REST_W } else { THUMB };
    // (only the liquid thumb needs to know that the pointer is down on the slider; the classic slider stays as it was)
    let group: Option<SharedString> = liquid.then(|| format!("hg-slider-{id}").into());
    let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
    let (apply_down, apply_drag, apply_key) = (spec.apply.clone(), spec.apply.clone(), spec.apply.clone());
    let (b_down, f_down) = (bounds.clone(), focus.clone());
    let (b_drag, b_probe) = (bounds.clone(), bounds.clone());
    let root = div()
        .id(("hg-slider", id))
        .when_some(group.clone(), |d, g| d.group(g))
        .relative()
        .w(px(SLIDER_W))
        .h(px(24.))
        .flex_shrink_0()
        .cursor_pointer()
        .rounded(px(12.))
        .border_1()
        .border_color(transparent_black())
        .track_focus(&focus)
        .focus(|s| s.border_color(p.accent))
        // (the probe records where the slider is; the mouse events do not carry the element's box)
        .child(canvas(move |b, _, _| b_probe.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full());
    let root = if let Some(group) = group {
        // a 4 px track and a capsule thumb that turns into a glass lens while it is held (no clip anywhere: it overhangs the box)
        let (track, lane) = crate::liquid::slider_parts(id, group, p, SLIDER_W - 2.0 * crate::liquid::SL_BORDER, frac, dragging);
        root.child(track).child(lane)
    } else {
        root.child(
            // the track, filled up to the thumb
            div()
                .absolute()
                .left(px(THUMB / 2.0))
                .right(px(THUMB / 2.0))
                .top(px(10.))
                .h(px(4.))
                .rounded_full()
                .bg(p.pressed)
                .child(div().h_full().rounded_full().bg(p.accent).w(relative(frac))),
        )
        .child(
            // The thumb's lane is the slider's inner width less one thumb, and the thumb sits at a share of it. Measured from the
            // box the children are placed in (not from SLIDER_W), so it agrees with the track and with the pointer mapping whatever
            // the border takes: the root's 1 px focus border made a thumb placed by SLIDER_W stick out by 2 px at the far right.
            div().absolute().top(px(3.)).left_0().right(px(THUMB)).h(px(THUMB)).child(
                div()
                    .absolute()
                    .top_0()
                    .left(relative(frac))
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(p.card_bg)
                    .border_1()
                    .border_color(p.border)
                    .child(div().m(px(4.)).size(px(8.)).rounded_full().bg(p.accent)),
            ),
        )
    };
    let root = root
        .on_mouse_down(MouseButton::Left, move |e, window, cx| {
            window.focus(&f_down, cx);
            SLIDER_HELD.store(id, std::sync::atomic::Ordering::Relaxed);
            let b = b_down.get();
            apply_down(slider_position_at(crate::rtl::along(f32::from(e.position.x), f32::from(b.left()), f32::from(b.size.width)), f32::from(b.left()), f32::from(b.size.width), thumb_w, max), cx);
            cx.stop_propagation();
        })
        .on_drag(SliderDrag(id), |_, _, _, cx| cx.new(|_| SliderGhost))
        .on_drag_move(move |e: &DragMoveEvent<SliderDrag>, window, cx| {
            if e.drag(cx).0 == id {
                if liquid && HG_DRAG.swap(id, std::sync::atomic::Ordering::Relaxed) != id {
                    // the thumb turns into the held lens at the first step of the drag, even when the value did not change
                    window.refresh();
                }
                // the same box as a click uses (the probe's), so a click and a drag agree on the value under the pointer
                let b = b_drag.get();
                apply_drag(slider_position_at(crate::rtl::along(f32::from(e.event.position.x), f32::from(b.left()), f32::from(b.size.width)), f32::from(b.left()), f32::from(b.size.width), thumb_w, max), cx);
            }
        })
        // (captured, so the arrows reach the slider before the file list's own shortcuts do)
        .capture_key_down({
            let get = spec.get.clone();
            let big = spec.big;
            move |ev: &KeyDownEvent, _, cx| {
                let now = get(cx);
                if let Some(v) = slider_key_in(now, crate::rtl::key(ev.keystroke.key.as_str()), ev.keystroke.modifiers.shift, max, big) {
                    apply_key(v, cx);
                    // (no release here: a held key is a run of key presses, and a slider whose end does costly work (the dock's band
                    // and icons) would do it for each one. Whoever listens settles by itself once the steps stop.)
                    cx.stop_propagation();
                }
            }
        });
    let release = spec.release.clone();
    if !liquid && release.is_none() {
        return root.into_any_element();
    }
    // the thumb goes back to rest when the pointer is let go, on the slider or off it; a slider with something to do at the end of a drag
    // does it then
    let (release_in, release_out) = (release.clone(), release);
    root.on_mouse_up(MouseButton::Left, move |_, window, cx| {
        HG_DRAG.store(usize::MAX, std::sync::atomic::Ordering::Relaxed);
        window.refresh();
        if let Some(r) = &release_in
            && SLIDER_HELD.swap(usize::MAX, std::sync::atomic::Ordering::Relaxed) == id
        {
            r(cx);
        }
    })
    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
        HG_DRAG.store(usize::MAX, std::sync::atomic::Ordering::Relaxed);
        window.refresh();
        if let Some(r) = &release_out
            && SLIDER_HELD.swap(usize::MAX, std::sync::atomic::Ordering::Relaxed) == id
        {
            r(cx);
        }
    })
    .into_any_element()
}

/// A non-interactive visual-only slider (same track & thumb as [`slider_for`], dimmed and frozen so it cannot be dragged or focused).
pub(crate) fn slider_frozen(p: &Palette, value: u8, max: u8) -> AnyElement {
    let frac = if max == 0 { 0.0 } else { (value.min(max) as f32) / (max as f32) };
    div()
        .relative()
        .w(px(SLIDER_W))
        .h(px(24.))
        .flex_shrink_0()
        .opacity(0.42)
        .child(
            div()
                .absolute()
                .left(px(THUMB / 2.0))
                .right(px(THUMB / 2.0))
                .top(px(10.))
                .h(px(4.))
                .rounded_full()
                .bg(p.pressed)
                .child(div().h_full().rounded_full().bg(p.text_secondary).w(relative(frac))),
        )
        .child(
            div().absolute().top(px(3.)).left_0().right(px(THUMB)).h(px(THUMB)).child(
                div()
                    .absolute()
                    .top_0()
                    .left(relative(frac))
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(p.card_bg)
                    .border_1()
                    .border_color(p.border)
                    .child(div().m(px(4.)).size(px(8.)).rounded_full().bg(p.text_secondary)),
            ),
        )
        .into_any_element()
}

/// Whether the slider `id` is the one being dragged right now (for the lens thumb). A flag left by a drag that ended without its mouse-up
/// is cleared here.
pub(crate) fn slider_dragged(cx: &App, id: usize) -> bool {
    if !cx.has_active_drag() {
        HG_DRAG.store(usize::MAX, std::sync::atomic::Ordering::Relaxed);
        return false;
    }
    HG_DRAG.load(std::sync::atomic::Ordering::Relaxed) == id
}

/// The focus handle of slider `i`, made at the first call.
pub(crate) fn hg_focus(cx: &mut App, i: usize) -> FocusHandle {
    while ui(cx).hg_focus.len() <= i {
        let h = cx.focus_handle();
        ui(cx).hg_focus.push(h);
    }
    ui(cx).hg_focus[i].clone()
}

/// The HyperGlass card: five sliders for the look of the glass, each with its value, and a button back to the shipped look. Shown
/// under the backdrop card while the backdrop is Glass.
fn hyperglass_card(p: &Palette, s: &Settings, cx: &mut App) -> AnyElement {
    let reset = button("hg-reset", p, t!("Reset to defaults"), |_, cx| settings::update(cx, |s| s.reset_hyperglass()));
    let mut rows: Vec<AnyElement> = Vec::new();
    if !cx.has_active_drag() {
        // No drag is on: whatever slider the flag still names lost its mouse-up (the page went away with the button down), and must not
        // show as held when some other drag starts.
        HG_DRAG.store(usize::MAX, std::sync::atomic::Ordering::Relaxed);
    }
    for which in Hg::ALL {
        let value = which.get(s);
        // dragged right now: the drag is on and it is this slider's (a flag left over from a drag that ended does not count)
        let dragging = cx.has_active_drag() && HG_DRAG.load(std::sync::atomic::Ordering::Relaxed) == which as usize;
        let control = h_flex()
            .gap_3()
            .items_center()
            .child(slider(which, p, value, hg_focus(cx, which as usize), dragging))
            .child(div().w(px(32.)).flex_shrink_0().text_right().text_sm().text_color(p.text_secondary).child(value.to_string()))
            .into_any_element();
        rows.push(sub(p, which.title(), Some(which.desc()), control));
    }
    // not a look but a cost: the glass of a window that is not in front stops following the screen (off by default)
    rows.push(sub(
        p,
        t!("Freeze the glass while not in front"),
        Some(t!("While the window is not in front and the pointer is not over it, the glass keeps its last picture: nothing is captured or drawn, whatever changes behind it. It flows again when the window comes to the front.")),
        sw("hg-freeze", p, s.hg_freeze_behind, |s, v| s.hg_freeze_behind = v),
    ));
    shell(p)
        .child(card_body(p, L::Sparkles, t!("HyperGlass settings").into(), Some(t!("Adjust how the glass looks. Changes show at once in every open window.").into()), Some(reset)))
        .child(div().h(px(1.)).bg(p.divider))
        .child(v_flex().py_1().children(rows))
        .into_any_element()
}

fn appearance(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    let mut v: Vec<(AppearanceGroup, AnyElement)> = vec![
        (ag(AppearanceGroup::Theme), card(
            p,
            L::SunMoon,
            t!("Theme"),
            None,
            dropdown(
                "theme",
                p,
                s.theme,
                vec![(ThemePref::System, t!("Use system setting").into()), (ThemePref::Light, crate::i18n::tx("Açık", "Light").into()), (ThemePref::Dark, t!("Dark").into()), (ThemePref::Black, t!("Black (OLED)").into())],
                |s, v| s.theme = v,
            ),
        )),
        (ag(AppearanceGroup::Theme), card(
            p,
            L::Image,
            t!("Icon theme").into(),
            Some(t!("File and folder icons. Uses system icons; pick a Freedesktop pack from the list or open the pack folder. Variants appear below when the pack has them.").into()),
            v_flex()
                .gap_2()
                .items_start()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(icon_pack_dropdown(p))
                        .child(icon_button("icon-theme-folder", p, L::FolderOpen, t!("Browse"), open_icon_themes_folder)),
                )
                .children(icon_variant_dropdown(p))
                .into_any_element(),
        )),
        (ag(AppearanceGroup::Theme), backdrop_card(p, s)),
        (ag(AppearanceGroup::Theme), card(
            p,
            L::Layers,
            t!("Popup menu material"),
            Some(t!("Sets the background of context menus and dropdown lists. Colors follow the selected theme.")),
            dropdown(
                "menu-material",
                p,
                s.menu_material,
                vec![
                    (settings::MenuMaterial::Automatic, t!("Automatic").into()),
                    (settings::MenuMaterial::Mica, "Mica".into()),
                    (settings::MenuMaterial::MicaAlt, "Mica Alt".into()),
                    (settings::MenuMaterial::Acrylic, t!("Acrylic").into()),
                    (settings::MenuMaterial::Solid, t!("Solid").into()),
                    (settings::MenuMaterial::Glass, "HyperGlass".into()),
                ],
                |s, v| s.menu_material = v,
            ),
        )),
        (ag(AppearanceGroup::Theme), accent_card(p, s)),
        (ag(AppearanceGroup::Tabs), card(
            p,
            L::AppWindow,
            t!("Tabs as wide as their names"),
            Some(t!("When off, all tabs are equally wide. When on, each tab fits its name, from 72 to 220 pixels.")),
            sw("tabs-fit", p, s.tabs_fit_names, |s, v| s.tabs_fit_names = v),
        )),
        (ag(AppearanceGroup::Tabs), card(
            p,
            L::FolderOpen,
            t!("The folder's path on tabs"),
            Some(t!("Tabs show the folder's whole path in smaller text instead of its name; what doesn't fit is cut at the end.")),
            sw("tab-path", p, s.tab_shows_path, |s, v| s.tab_shows_path = v),
        )),
        (ag(AppearanceGroup::Toolbar), card(
            p,
            L::Bookmark,
            t!("Bookmarks bar"),
            Some(t!("Under the address bar, as in browsers; imports and exports browsers' bookmark files (HTML)")),
            sw("bookmarks-bar", p, s.bookmarks_bar, |s, v| s.bookmarks_bar = v),
        )),
        (ag(AppearanceGroup::Toolbar), card(
            p,
            L::Bookmark,
            t!("Bookmarks make room for a dragged one"),
            Some(t!("A dragged bookmark takes its new place as it moves, the others sliding aside (as browser tabs do)")),
            sw("bookmarks-live", p, s.bookmarks_live_drag, |s, v| s.bookmarks_live_drag = v),
        )),
        (ag(AppearanceGroup::Tabs), card(
            p,
            L::SquareTerminal,
            t!("Terminal button on tabs"),
            Some(t!("A button on each folder's tab that opens a terminal in that folder.")),
            sw("tab-terminal", p, s.tab_terminal_button, |s, v| s.tab_terminal_button = v),
        )),
        (ag(AppearanceGroup::Window), card(
            p,
            L::Activity,
            t!("Animations"),
            Some(t!("Short transitions when tabs open and close. Never delays anything.")),
            dropdown(
                "animations",
                p,
                s.animations,
                vec![
                    (AnimPref::System, if cfg!(windows) { t!("Follow Windows") } else { t!("Follow the desktop") }.into()),
                    (AnimPref::On, t!("On").into()),
                    (AnimPref::Off, t!("Off").into()),
                ],
                |s, v| s.animations = v,
            ),
        )),
        (ag(AppearanceGroup::Window), card(
            p,
            L::Folder,
            t!("Windows File Explorer look"),
            None,
            sw("windows-file-explorer-theme", p, s.windows_file_explorer_theme, |s, v| s.windows_file_explorer_theme = v),
        )),
        (ag(AppearanceGroup::Window), card(
            p,
            L::Ruler,
            t!("File Explorer's measures"),
            Some(t!("With the Windows File Explorer look, its measures: 12 px Segoe UI in the list and the sidebar (black in the light theme), Details rows 28 px apart, the sidebar's 32")),
            sw("explorer-metrics", p, s.explorer_metrics, |s, v| s.explorer_metrics = v),
        )),
        (ag(AppearanceGroup::Window), card(
            p,
            L::Menu,
            t!("Compact menus"),
            Some(t!("With the Windows File Explorer look, menus at the size of Windows' own: closer rows and 12 px text")),
            sw("compact-menus", p, s.compact_menus, |s, v| s.compact_menus = v),
        )),
        (ag(AppearanceGroup::Toolbar), card(
            p,
            L::PanelTop,
            t!("The command bar over the list only"),
            Some(t!("With the Windows File Explorer look, the command bar doesn't run over the sidebar: it stands over the list only, as without that look")),
            sw("commandbar-over-list", p, s.commandbar_over_list, |s, v| s.commandbar_over_list = v),
        )),
        (ag(AppearanceGroup::Toolbar), card(
            p,
            L::House,
            t!("Keep the command bar on Home"),
            Some(t!("The command bar stays while Home is open, its buttons greyed out: in dual pane the lists no longer move when you switch panes")),
            // (the Windows look has its own value, on by default: see `commandbar_on_home_explorer_look`, issue 1734)
            if s.windows_file_explorer_theme {
                sw("commandbar-on-home", p, s.commandbar_on_home_explorer_look, |s, v| s.commandbar_on_home_explorer_look = v)
            } else {
                sw("commandbar-on-home", p, s.commandbar_on_home, |s, v| s.commandbar_on_home = v)
            },
        )),
        (ag(AppearanceGroup::Toolbar), card(
            p,
            L::PanelTop,
            t!("Command bar height"),
            None,
            dropdown(
                "command-bar-height",
                p,
                s.command_bar_height,
                vec![
                    (0u8, t!("The look's own").to_string()),
                    (48, "48 px".to_string()),
                    (44, "44 px".to_string()),
                    (36, "36 px".to_string()),
                ],
                |s, v| s.command_bar_height = v,
            ),
        )),
        (ag(AppearanceGroup::Window), card(
            p,
            L::Minimize2,
            t!("Compact window"),
            Some(t!("The tabs, the address bar and the command bar are thinner, and the content reaches the window's right and bottom edges. Icons and text keep their size.")),
            sw("compact-window", p, s.compact_window, |s, v| s.compact_window = v),
        )),
        (ag(AppearanceGroup::Files), card(
            p,
            L::Rows3,
            t!("Compact items"),
            Some(t!("Like Explorer's compact view: rows in Details are thinner, and in the grid the items sit closer together and names closer to their pictures. Applies to every folder.")),
            sw("compact-items", p, s.compact_items, |s, v| s.compact_items = v),
        )),
        (ag(AppearanceGroup::Sidebar), card(
            p,
            crate::rtl::facing(L::PanelLeft),
            t!("Sidebar text size"),
            Some(t!("The size of the sidebar's text only; the rest of the window stays as it is")),
            dropdown(
                "sidebar-text-size",
                p,
                u32::from(s.sidebar_text_percent),
                vec![
                    (0, t!("Same as the window").into()),
                    (87, t!("Extra small").into()),
                    (93, t!("Small").into()),
                    (100, t!("Normal").into()),
                    (112, t!("Large").into()),
                    (125, t!("Extra large").into()),
                ],
                |s, v| s.sidebar_text_percent = v as u16,
            ),
        )),
        (ag(AppearanceGroup::Sidebar), card(
            p,
            L::Rows3,
            t!("Sidebar rows"),
            Some(t!("The thinner the rows, the more places show without scrolling")),
            // Keep the density flags mutually exclusive when choosing a row size.
            dropdown(
                "sidebar-compact",
                p,
                if s.sidebar_extra_compact { 3u8 } else if s.sidebar_compact { 2 } else if s.sidebar_medium { 1 } else { 0 },
                vec![(0u8, t!("Normal").to_string()), (1, t!("Medium #2").to_string()), (2, t!("Compact").to_string()), (3, t!("Extra compact").to_string())],
                |s, v| {
                    s.sidebar_extra_compact = v == 3;
                    s.sidebar_compact = v == 2;
                    s.sidebar_medium = v == 1;
                },
            ),
        )),
        (ag(AppearanceGroup::Sidebar), card(
            p,
            crate::rtl::facing(L::PanelLeft),
            t!("Sidebar icon rail"),
            Some(t!("When on, collapses the sidebar into a narrow icon rail that slides out on hover. You can also drag its edge to switch.")),
            sw("sidebar-rail", p, s.sidebar_rail, |s, v| s.sidebar_rail = v),
        )),
        (ag(AppearanceGroup::Files), card(
            p,
            L::Rows2,
            t!("Alternating row colors"),
            Some(t!("In Details, List and Columns, every other row is lightly shaded, so that rows next to each other are easier to tell apart.")),
            sw("alternating-rows", p, s.alternating_rows, |s, v| s.alternating_rows = v),
        )),
        (ag(AppearanceGroup::Files), card(
            p,
            L::LayoutGrid,
            t!("Name lines in the grid"),
            Some(t!("Long names take up to this many lines under the icon")),
            dropdown("tile-name-lines", p, s.tile_name_lines.clamp(2, 4), vec![(2u8, "2".to_string()), (3, "3".to_string()), (4, "4".to_string())], |s, v| s.tile_name_lines = v),
        )),
        (ag(AppearanceGroup::Files), card(
            p,
            L::HardDrive,
            t!("Size under the name in the grid"),
            Some(t!("Each item's size under it; a folder's when its size is known")),
            sw("tile-size-line", p, s.tile_size_line, |s, v| s.tile_size_line = v),
        )),
        (ag(AppearanceGroup::Files), card(
            p,
            L::Play,
            t!("Play mark on videos"),
            Some(t!("On a video's thumbnail in the grid, to tell it from a picture")),
            // (two switches as one choice: none, in the middle, small in a corner; discussion 928)
            dropdown(
                "video-badge",
                p,
                if !s.video_badge { 0u8 } else if s.video_badge_corner { 2 } else { 1 },
                vec![(1u8, t!("In the middle").to_string()), (2, t!("Small, in a corner").to_string()), (0, t!("None").to_string())],
                |s, v| {
                    s.video_badge = v != 0;
                    s.video_badge_corner = v == 2;
                },
            ),
        )),
        (ag(AppearanceGroup::Files), card(
            p,
            L::AppWindow,
            t!("The app's icon on thumbnails"),
            Some(t!("In the grid, the small icon of the app that opens the file, in the corner of its thumbnail")),
            sw("thumb-app-badge", p, s.thumb_app_badge, |s, v| s.thumb_app_badge = v),
        )),
    ];
    #[cfg(windows)]
    v.push(
        (ag(AppearanceGroup::Window), card(
            p,
            L::Image,
            t!("App icon"),
            Some(t!("The icon of rustyfiles' shortcuts in the Start menu, on the desktop and pinned to the taskbar. It stays after updates.")),
            h_flex()
                .gap_2()
                .child(button("app-icon-pick", p, t!("Choose…"), |window, cx| crate::app_icon::pick(window, cx)))
                .when(s.app_icon.is_some(), |d| d.child(button("app-icon-default", p, t!("Default"), |_, cx| crate::app_icon::set(None, cx))))
                .into_any_element(),
        )),
    );
    v.extend([
        (ag(AppearanceGroup::Window), card(
            p,
            L::PanelRight,
            t!("Show scrollbar"),
            Some(t!("On the right of the Details and Grid lists. Drag it, or click a spot to jump there.")),
            sw("scrollbar", p, s.show_scrollbar, |s, v| s.show_scrollbar = v),
        )),
    ]);
    if s.show_scrollbar {
        // (right under the scrollbar's own card)
        v.push((ag(AppearanceGroup::Window), card(
            p,
            L::PanelRight,
            t!("Always show the scrollbar"),
            Some(if cfg!(windows) { t!("When off, it shows only while scrolling (or always, when Windows is set to always show scrollbars).") } else { t!("When off, it shows only while scrolling (or always, when the desktop is set to always show scrollbars).") }),
            sw("scrollbar-always", p, s.scrollbar_always, |s, v| s.scrollbar_always = v),
        )));
    }
    // HyperGlass look, right under the backdrop card (index 3) while Glass is the material
    if s.backdrop_in_use() == BackdropPref::Glass || crate::glass::forced() {
        v.insert(3, (ag(AppearanceGroup::Theme), hyperglass_card(p, s, cx)));
    }
    // tint swatches
    let tint = s.tint;
    let pp = *p;
    let swatch_now: AnyElement = match tint {
        Some(c) => div().size(px(20.)).rounded(px(4.)).bg(rgb(c)).border_1().border_color(p.border).into_any_element(),
        None => div().text_sm().text_color(p.text_secondary).child(t!("Default")).into_any_element(),
    };
    v.push((ag(AppearanceGroup::Theme), expander(
        "tint",
        p,
        L::Paintbrush,
        t!("Background color"),
        None,
        Some(swatch_now),
        move || {
            let tile = |id: usize, label: String, color: Option<u32>, selected: bool| {
                v_flex()
                    .id(("tint", id))
                    .w(px(96.))
                    .gap_1()
                    .items_center()
                    .p_1()
                    .rounded(theme::RADIUS_SM)
                    .border_1()
                    .border_color(if selected { pp.accent } else { transparent_black() })
                    .hover(|s| s.bg(pp.pressed))
                    .child(
                        div()
                            .w_full()
                            .h(px(44.))
                            .rounded(theme::RADIUS_SM)
                            .border_1()
                            .border_color(pp.border)
                            .when_some(color, |d, c| d.bg(hsla_alpha(c, 0.55)))
                            .when(color.is_none(), |d| d.bg(pp.content_bg)),
                    )
                    .child(div().text_xs().text_color(pp.text_secondary).child(label))
                    .on_click(move |_, _, cx| settings::update(cx, |s| s.tint = color))
            };
            let mut grid = div().px_4().py_3().flex().flex_wrap().gap_2();
            grid = grid.child(tile(0, t!("Default").to_string(), None, tint.is_none()));
            for (i, (name, c)) in TINTS.iter().enumerate() {
                grid = grid.child(tile(i + 1, crate::i18n::t(name).to_string(), Some(*c), tint == Some(*c)));
            }
            vec![grid.into_any_element()]
        },
        cx,
    )));
    // background image
    let img = s.background_image.clone();
    let opacity = s.background_opacity;
    let pp = *p;
    let img_desc = img.as_ref().map(|i| i.display().to_string());
    v.push((ag(AppearanceGroup::Theme), expander(
        "bgimg",
        p,
        L::Image,
        t!("Background image"),
        Some(img_desc.as_deref().unwrap_or(t!("None"))),
        Some(button("bg-browse", p, t!("Browse"), |window, cx| pick_into(window, cx, t!("Background image"), PickTarget::BackgroundImage))),
        move || {
            vec![
                sub(
                    &pp,
                    t!("Visibility"),
                    None,
                    dropdown(
                        "bg-opacity",
                        &pp,
                        (opacity * 100.).round() as u32,
                        vec![(10, "%10".into()), (20, "%20".into()), (35, "%35".into()), (50, "%50".into())],
                        |s, v| s.background_opacity = v as f32 / 100.,
                    ),
                ),
                sub(&pp, t!("Remove image"), None, button("bg-clear", &pp, t!("Remove"), |_, cx| settings::update(cx, |s| s.background_image = None))),
            ]
        },
        cx,
    )));
    // the theme folder: colours and icons of the user's own (issues 93 and 94)
    let themes = crate::themes::list();
    let cur_theme = s.theme_folder.clone();
    let none = t!("None").to_string();
    let shown_theme = if cur_theme.is_empty() { none.clone() } else { cur_theme.clone() };
    v.push((ag(AppearanceGroup::Theme), card(
        p,
        L::Palette,
        t!("Theme folder"),
        Some(t!("A folder in themes, in the settings folder: its theme.toml changes the colours, its icons folder the icons. The format is in docs/themes.md on GitHub.")),
        select_box("theme-folder", p, shown_theme, move |_| {
            std::iter::once(String::new())
                .chain(themes.iter().cloned())
                .map(|name| {
                    let label = if name.is_empty() { none.clone() } else { name.clone() };
                    Choice::new(label, name == cur_theme, move |_, cx| {
                        let n = name.clone();
                        settings::update(cx, |s| s.theme_folder = n)
                    })
                })
                .collect()
        }),
    )));
    v.push((ag(AppearanceGroup::Theme), link_row(p, "open-themes", L::FolderOpen, t!("Open the themes folder"), None, |_, _| {
        if let Some(d) = crate::themes::dir() {
            let _ = std::fs::create_dir_all(&d);
            std::thread::spawn(move || {
                let _ = rf_win::shell::open(&d);
            });
        }
    })));
    // font (issue 45: any font installed on this PC, like macOS SettingsAppearance)
    let current_font = s.font.clone().unwrap_or_default();
    let font_label = if current_font.is_empty() { t!("Default").to_string() } else { current_font.clone() };
    v.push((ag(AppearanceGroup::Text), card(
        p,
        L::Type,
        t!("Font"),
        None,
        select_box("font", p, font_label, move |cx| {
            std::iter::once(String::new())
                .chain(font_choices(cx))
                .map(|f| {
                    let label = if f.is_empty() { t!("Default").to_string() } else { f.clone() };
                    let sel = f == current_font;
                    Choice::new(label, sel, move |_, cx| {
                        let name = if f.is_empty() { None } else { Some(f.clone()) };
                        settings::update(cx, |s| s.font = name)
                    })
                })
                .collect()
        }),
    )));
    // the text size (issue 89): smaller for a low-resolution screen, larger to read more easily
    v.push((ag(AppearanceGroup::Text), card(
        p,
        L::CaseSensitive,
        t!("Text size"),
        Some(t!("The size of the text in the file manager's windows")),
        dropdown(
            "text-size",
            p,
            u32::from(s.text_percent),
            // (four steps since issue 89: "a font size in between small and normal". What was Small is Extra small, at the same
            // size, so nobody's text changes; the new step is 13 px where Normal is 14.)
            // (a fifth since issue 1105: "an extra-large font size")
            vec![(87, t!("Extra small").into()), (93, t!("Small").into()), (100, t!("Normal").into()), (112, t!("Large").into()), (125, t!("Extra large").into())],
            |s, v| s.text_percent = v as u16,
        ),
    )));
    v.push((ag(AppearanceGroup::Window), card(p, L::PanelBottom, t!("Show status bar"), None, sw("statusbar", p, s.show_statusbar, |s, v| s.show_statusbar = v))));
    v.push((ag(AppearanceGroup::Window), card(
        p,
        L::Clock,
        t!("Total media duration in the status bar"),
        Some(t!("Shows the combined duration in the status bar when video or audio files are selected")),
        sw("statusbar-media-duration", p, s.statusbar_media_duration, |s, v| s.statusbar_media_duration = v),
    )));
    v.push((ag(AppearanceGroup::Preview), card(p, crate::rtl::facing(L::PanelRight), t!("Preview pane"), Some("Alt+P"), sw("preview", p, s.preview_open, |s, v| s.preview_open = v))));
    v.push((ag(AppearanceGroup::Preview), card(
        p,
        L::PanelBottom,
        t!("Preview pane position"),
        Some(t!("Right: beside the file list. Bottom: under the list, across the whole width; drag its top edge to set the height")),
        dropdown(
            "preview-position",
            p,
            s.preview_position,
            vec![(rf_core::previewpane::PreviewPos::Right, if crate::rtl::mirrored() { t!("Left") } else { t!("Right") }.into()), (rf_core::previewpane::PreviewPos::Bottom, t!("Bottom").into())],
            |s, v| s.preview_position = v,
        ),
    )));
    v.push((ag(AppearanceGroup::Preview), card(
        p,
        L::Info,
        t!("File details in the preview"),
        Some(t!("Shows the type, size, dates and location under the preview")),
        sw("preview-details", p, s.preview_details, |s, v| s.preview_details = v),
    )));
    #[cfg(windows)]
    v.push((ag(AppearanceGroup::Preview), card(
        p,
        L::File,
        t!("Windows' previewer for PDFs"),
        Some(t!("Shows PDFs with the previewer of the PDF program installed in Windows (Adobe, Nitro, Edge) instead of our own pages")),
        sw("preview-pdf-handler", p, s.preview_pdf_handler, |s, v| s.preview_pdf_handler = v),
    )));
    v.push((ag(AppearanceGroup::Preview), card(
        p,
        L::FolderSearch,
        t!("Folder size only on request"),
        Some(t!("The preview does not measure a selected folder by itself; it does when its Calculate size button is pressed")),
        sw("preview-folder-size", p, s.preview_folder_size_on_request, |s, v| s.preview_folder_size_on_request = v),
    )));
    // the sidebar's rows with Windows' own pictures, as the Explorer look has them (issue 1211); that look has them anyway
    #[cfg(windows)]
    if !s.windows_file_explorer_theme {
        v.push((ag(AppearanceGroup::Sidebar), card(
            p,
            L::Image,
            t!("Windows icons in the sidebar"),
            Some(t!("Windows File Explorer's icons on the sidebar's rows")),
            sw("sidebar-win-icons", p, s.sidebar_windows_icons, |s, v| s.sidebar_windows_icons = v),
        )));
    }
    let hidden = s.sidebar_hidden.clone();
    let libs = s.show_libraries;
    let user_folders = s.sidebar_user_folders;
    let space = s.sidebar_drive_space;
    let bars = s.sidebar_drive_bars;
    let free = s.sidebar_drive_free;
    let net_apart = s.sidebar_network_drives_apart;
    let bin_in_list = s.sidebar_bin_in_list;
    let (tree_on, tree_follow) = (s.sidebar_tree, s.sidebar_tree_follow);
    let pp = *p;
    v.push((ag(AppearanceGroup::Sidebar), expander(
        "sidebar",
        p,
        crate::rtl::facing(L::PanelLeft),
        t!("Sidebar sections"),
        None,
        None,
        move || {
            let shown = |k: &str| !hidden.iter().any(|h| h == k);
            vec![
                sub(&pp, t!("User folders"), Some(t!("Desktop, Downloads, Documents, Pictures, Music and Videos in a section of their own, apart from the pinned folders")), switch("sb-user-folders", &pp, user_folders, move |_, cx| {
                    settings::update(cx, |s| s.sidebar_user_folders = !user_folders)
                })),
                sub(&pp, t!("Drives"), None, switch("sb-drives", &pp, shown("drives"), {
                    let on = shown("drives");
                    move |_, cx| settings::update(cx, |s| show_section(s, "drives", !on))
                })),
                sub(&pp, t!("Drives' capacity bars"), Some(t!("The thin bar under each drive's name that shows how full it is")), switch("sb-drive-bars", &pp, bars, move |_, cx| {
                    settings::update(cx, |s| s.sidebar_drive_bars = !bars)
                })),
                sub(&pp, t!("Show drive space in numbers"), Some(t!("Used and total space under each drive's bar")), switch("sb-drive-space", &pp, space, move |_, cx| {
                    settings::update(cx, |s| s.sidebar_drive_space = !space)
                })),
                sub(&pp, t!("Show the free space"), Some(t!("The numbers give the free space and the total instead of the used space")), switch("sb-drive-free", &pp, free, move |_, cx| {
                    settings::update(cx, |s| s.sidebar_drive_free = !free)
                })),
                sub(&pp, t!("Cloud and Linux"), None, switch("sb-cloud", &pp, shown("cloud"), {
                    let on = shown("cloud");
                    move |_, cx| settings::update(cx, |s| show_section(s, "cloud", !on))
                })),
                sub(&pp, t!("Libraries"), Some(t!("Shows the same folders as pinned items")), switch("sb-libs", &pp, libs, move |_, cx| {
                    settings::update(cx, |s| s.show_libraries = !libs)
                })),
                sub(&pp, t!("Network drives under Network"), Some(t!("Mapped network drives are listed in the Network section instead of under Drives")), switch("sb-net-drives", &pp, net_apart, move |_, cx| {
                    settings::update(cx, |s| s.sidebar_network_drives_apart = !net_apart)
                })),
                sub(&pp, t!("Network"), None, switch("sb-net", &pp, shown("network"), {
                    let on = shown("network");
                    move |_, cx| settings::update(cx, |s| show_section(s, "network", !on))
                })),
                sub(&pp, t!("Tags"), None, switch("sb-tags", &pp, shown("tags"), {
                    let on = shown("tags");
                    move |_, cx| settings::update(cx, |s| show_section(s, "tags", !on))
                })),
                // (discussion 720)
                sub(&pp, t!("Recycle Bin"), None, switch("sb-recycle-shown", &pp, shown("recycle"), {
                    let on = shown("recycle");
                    move |_, cx| settings::update(cx, |s| show_section(s, "recycle", !on))
                })),
                sub(&pp, t!("Recycle Bin and HyperDownload in the list"), Some(t!("Under the tags, scrolling with the list, instead of at the bottom above Settings")), switch("sb-bin-in-list", &pp, bin_in_list, move |_, cx| {
                    settings::update(cx, |s| s.sidebar_bin_in_list = !bin_in_list)
                })),
                // the folder tree (crate::sidebar_tree)
                sub(&pp, t!("Folder tree"), Some(t!("Adds a Folders section under the sidebar that shows the drives and the user's folder as a tree that opens and closes")), switch("sb-tree", &pp, tree_on, move |_, cx| {
                    settings::update(cx, |s| s.sidebar_tree = !tree_on)
                })),
                sub(&pp, t!("Follow the open folder"), Some(t!("As you browse, the tree opens the branch to the open folder, marks it selected and scrolls it into view")), switch("sb-tree-follow", &pp, tree_follow, move |_, cx| {
                    settings::update(cx, |s| s.sidebar_tree_follow = !tree_follow)
                })),
            ]
        },
        cx,
    )));
    let (bar_hidden, bar_extra) = (s.toolbar_hidden.clone(), s.toolbar_extra.clone());
    let commands = s.toolbar_commands.clone();
    let explorer = s.windows_file_explorer_theme;
    let bar_order = crate::toolbar_layout::order(&s.toolbar_order, explorer);
    let bar_looks = s.toolbar_look.clone();
    let icon_size = s.toolbar_icon_size;
    #[cfg(windows)]
    let windows_icons = s.toolbar_windows_icons;
    // the switch and the buttons it shows stand together (issue 111)
    v.push((ag(AppearanceGroup::Toolbar), card(p, L::PanelTop, t!("Show toolbar"), Some("Ctrl+Shift+B"), sw("toolbar", p, s.show_toolbar, |s, v| s.show_toolbar = v))));
    v.push((ag(AppearanceGroup::Toolbar), expander(
        "toolbar-buttons",
        p,
        L::PanelTop,
        t!("Toolbar buttons"),
        None,
        None,
        move || {
            use crate::toolbar_layout::{Look, SEP};
            // (key, id, label, off unless asked for)
            const BUTTONS: [(&str, &str, &str, bool); 31] = [
                ("new", "tb-new", "New", false),
                ("newfolder", "tb-newfolder", "New folder", true),
                ("cut", "tb-cut", "Cut", false),
                ("copy", "tb-copy", "Copy", false),
                ("paste", "tb-paste", "Paste", false),
                ("rename", "tb-rename", "Rename", false),
                ("share", "tb-share", "Share", false),
                ("delete", "tb-delete", "Delete", false),
                ("props", "tb-props", "Properties", false),
                ("edit", "tb-edit", "Edit in text editor", true),
                ("terminal", "tb-terminal", "Open in terminal", true),
                ("terminaladmin", "tb-terminaladmin", "Open in Terminal as administrator", true),
                ("hidden", "tb-hidden", "Show/hide hidden items", true),
                ("extensions", "tb-extensions", "File extensions", true),
                ("dual", "tb-dual", "Dual pane", true),
                ("shelf", "tb-shelf", "Shelf", true),
                ("refresh", "tb-refresh", "Refresh", true),
                ("undo", "tb-undo", "Undo", true),
                ("redo", "tb-redo", "Redo", true),
                ("selectall", "tb-selectall", "Select all", true),
                ("selectnone", "tb-selectnone", "Select none", true),
                ("invertsel", "tb-invertsel", "Invert selection", true),
                ("selectsame", "tb-selectsame", "Select the same type", true),
                ("compress", "tb-compress", "Compress", true),
                ("extract", "tb-extract", "Extract", true),
                ("more", "tb-more", "More", false),
                ("filter", "tb-filter", "Filter", false),
                ("sort", "tb-sort", "Sort and group #2", false),
                ("view", "tb-view", "Appearance", false),
                ("preview", "tb-preview", "Preview pane", false),
                ("settings", "tb-settings", "Settings", true),
            ];
            let button_of = |key: &str| BUTTONS.iter().find(|b| b.0 == key).copied();
            let shown_switch = |key: &'static str, id: &'static str, optional: bool| {
                let shown = if optional { bar_extra.iter().any(|k| k == key) } else { !bar_hidden.iter().any(|k| k == key) };
                switch(id, &pp, shown, move |_, cx| {
                    settings::update(cx, |s| {
                        let list = if optional { &mut s.toolbar_extra } else { &mut s.toolbar_hidden };
                        list.retain(|k| k != key);
                        // (the optional ones are listed when on, the others when off)
                        if shown != optional {
                            list.push(key.to_string());
                        }
                    })
                })
            };
            // a button's look: as it was, its picture, its word, or both (issue 374)
            let look_box = |key: &'static str| {
                let now = crate::toolbar_layout::look_of(&bar_looks, key);
                let name = |l: Look| -> &'static str {
                    match l {
                        Look::Auto => t!("Automatic"),
                        Look::Icon => t!("Icon"),
                        Look::Text => t!("Text"),
                        Look::Both => t!("Icon and text"),
                    }
                };
                crate::select_box::select_box_h(format!("tb-look-{key}"), &pp, name(now), 32., move |_| {
                    [Look::Auto, Look::Icon, Look::Text, Look::Both]
                        .into_iter()
                        .map(|l| {
                            Choice::new(name(l), l == now, move |_, cx| {
                                settings::update(cx, |s| s.toolbar_look = crate::toolbar_layout::with_look(&s.toolbar_look, key, l))
                            })
                        })
                        .collect()
                })
            };
            let set_order = move |o: Vec<String>, cx: &mut App| settings::update(cx, move |s| s.toolbar_order = o);
            // up and down for the entry at `i` of the left group (issue 373: "move it to another position")
            let arrows = |i: usize| {
                let (up, down) = (bar_order.clone(), bar_order.clone());
                h_flex()
                    .gap_1()
                    .child(icon_button(("tb-up", i), &pp, L::ChevronUp, t!("Move up"), move |_, cx| set_order(crate::toolbar_layout::moved(&up, i, true), cx)))
                    .child(icon_button(("tb-down", i), &pp, L::ChevronDown, t!("Move down"), move |_, cx| set_order(crate::toolbar_layout::moved(&down, i, false), cx)))
            };
            let mut rows: Vec<AnyElement> = Vec::new();
            // the pictures' size (issue 248)
            rows.push(sub(
                &pp,
                t!("Icon size"),
                None,
                crate::select_box::select_box_h(
                    "tb-icon-size",
                    &pp,
                    match icon_size {
                        settings::ToolbarIconSize::Small => t!("Small"),
                        settings::ToolbarIconSize::Medium => t!("Medium"),
                        settings::ToolbarIconSize::Large => t!("Large"),
                    },
                    32.,
                    move |_| {
                        [(settings::ToolbarIconSize::Small, t!("Small")), (settings::ToolbarIconSize::Medium, t!("Medium")), (settings::ToolbarIconSize::Large, t!("Large"))]
                            .into_iter()
                            .map(|(v, l)| Choice::new(l, v == icon_size, move |_, cx| settings::update(cx, |s| s.toolbar_icon_size = v)))
                            .collect()
                    },
                ),
            ));
            // Windows' own pictures, as in the Explorer look (issue 382)
            #[cfg(windows)]
            if !explorer {
                rows.push(sub(
                    &pp,
                    t!("Windows icons"),
                    Some(t!("Windows File Explorer's icons on the toolbar")),
                    switch("tb-win-icons", &pp, windows_icons, move |_, cx| settings::update(cx, |s| s.toolbar_windows_icons = !windows_icons)),
                ));
            }
            // the pictures in the accent colour (issue 413)
            let accent_icons = s.toolbar_accent_icons;
            rows.push(sub(
                &pp,
                t!("Icons in the accent colour"),
                Some(if cfg!(windows) { t!("The toolbar's icons in Windows' accent colour, as in Files") } else { t!("The toolbar's icons in the accent color") }),
                switch("tb-accent-icons", &pp, accent_icons, move |_, cx| settings::update(cx, |s| s.toolbar_accent_icons = !accent_icons)),
            ));
            // the left group in its order, lines included
            for (i, name) in bar_order.iter().enumerate() {
                // where the right side begins: what is under it stands at the right of the bar (issue 405)
                if name == crate::toolbar_layout::GAP {
                    rows.push(sub(&pp, t!("Right side"), Some(t!("The buttons below it stand at the right of the toolbar")), arrows(i).into_any_element()));
                    continue;
                }
                if name == SEP {
                    let o = bar_order.clone();
                    let remove = button(("tb-sep-x", i), &pp, t!("Remove"), move |_, cx| set_order(crate::toolbar_layout::without(&o, i), cx));
                    rows.push(sub(&pp, t!("Separator"), None, h_flex().gap_2().items_center().child(arrows(i)).child(remove).into_any_element()));
                    continue;
                }
                let Some((key, id, label, optional)) = button_of(name) else { continue };
                let controls = h_flex().gap_2().items_center().child(look_box(key)).child(arrows(i)).child(shown_switch(key, id, optional));
                rows.push(sub_icon(&pp, toolbar_icon_of(key), crate::i18n::t(label), None, controls.into_any_element()));
            }
            // the right group: shown or not, the look of Sort and View, and its order (issue 405)
            let right = crate::toolbar_layout::right_order(&s.toolbar_right_order, explorer);
            for (i, key) in right.iter().enumerate() {
                let Some((key, id, label, optional)) = button_of(key) else { continue };
                let (up, down) = (right.clone(), right.clone());
                let set_right = |o: Vec<String>, cx: &mut App| settings::update(cx, move |s| s.toolbar_right_order = o);
                let arrows = h_flex()
                    .gap_1()
                    .child(icon_button(("tb-r-up", i), &pp, L::ChevronUp, t!("Move up"), move |_, cx| set_right(crate::toolbar_layout::moved(&up, i, true), cx)))
                    .child(icon_button(("tb-r-down", i), &pp, L::ChevronDown, t!("Move down"), move |_, cx| set_right(crate::toolbar_layout::moved(&down, i, false), cx)));
                let controls = h_flex().gap_2().items_center().when(matches!(key, "sort" | "view"), |d| d.child(look_box(key))).child(arrows).child(shown_switch(key, id, optional));
                rows.push(sub_icon(&pp, toolbar_icon_of(key), crate::i18n::t(label), None, controls.into_any_element()));
            }
            // (Settings, when it is not in either group, stands in the address row: its switch is under "Address bar buttons")
            // the More menu's Exit (issue 443)
            let exit_shown = !bar_hidden.iter().any(|k| k == crate::ctx_menu::MORE_EXIT);
            rows.push(sub(
                &pp,
                t!("Exit in the More menu"),
                Some(t!("When nothing else is left in More, its button goes too")),
                switch("tb-more-exit", &pp, exit_shown, move |_, cx| {
                    settings::update(cx, |s| {
                        s.toolbar_hidden.retain(|k| k != crate::ctx_menu::MORE_EXIT);
                        if exit_shown {
                            s.toolbar_hidden.push(crate::ctx_menu::MORE_EXIT.to_string());
                        }
                    })
                }),
            ));
            rows.push(more_hidden_row(&pp, &bar_hidden));
            let with_line = bar_order.clone();
            rows.push(sub(
                &pp,
                t!("Separator"),
                None,
                h_flex()
                    .gap_2()
                    .child(button("tb-add-sep", &pp, t!("Add a separator"), move |_, cx| set_order(crate::toolbar_layout::with_line(&with_line), cx)))
                    .child(button("tb-reset-order", &pp, t!("Default order"), |_, cx| settings::update(cx, |s| {
                        s.toolbar_order.clear();
                        s.toolbar_right_order.clear();
                    })))
                    .into_any_element(),
            ));
            rows.extend(commands.into_iter().enumerate().map(|(i, command)| {
                sub(&pp, command.name(), Some(&command.program), crate::quick_commands::controls(i, command.clone(), &pp).into_any_element())
            }));
            let add = crate::i18n::tx("Komut ekle", "Add command");
            rows.push(sub(
                &pp,
                crate::i18n::tx("Özel komutlar", "Custom commands"),
                None,
                button("add-quick-command", &pp, add, |window, cx| crate::quick_commands::edit(None, window, cx)),
            ));
            rows
        },
        cx,
    )));
    // the buttons beside the address bar (issue 438: the Settings button's switch was among the toolbar's, but it stands there)
    let in_toolbar = |key: &str| {
        crate::toolbar_layout::order(&s.toolbar_order, explorer).iter().any(|o| o == key)
            || crate::toolbar_layout::right_order(&s.toolbar_right_order, explorer).iter().any(|r| r == key)
    };
    if !in_toolbar("settings") {
        let settings_shown = s.toolbar_extra.iter().any(|k| k == "settings");
        let pp = p.clone();
        v.push((ag(AppearanceGroup::Toolbar), expander(
            "address-buttons",
            p,
            L::TextCursorInput,
            t!("Address bar buttons"),
            None,
            None,
            move || {
                vec![sub(
                    &pp,
                    t!("Settings"),
                    Some(t!("The button right of the address bar that opens Settings")),
                    switch("tb-settings", &pp, settings_shown, move |_, cx| {
                        settings::update(cx, |s| {
                            s.toolbar_extra.retain(|k| k != "settings");
                            if !settings_shown {
                                s.toolbar_extra.push("settings".to_string());
                            }
                        })
                    }),
                )]
            },
            cx,
        )));
    }
    let home_hidden = s.home_hidden.clone();
    let recent_arrivals = s.recent_arrivals;
    let split_drives = s.home_split_drives;
    v.push((ag(AppearanceGroup::Home), expander(
        "home-sections",
        p,
        L::House,
        t!("Home page sections"),
        None,
        None,
        move || {
            const SECTIONS: [(&str, &str, &str); 6] = [
                ("quick", "hm-quick", "Quick access"),
                ("drives", "hm-drives", "Drives"),
                ("devices", "hm-devices", "Devices"),
                ("network", "hm-network", "Network locations"),
                ("tags", "hm-tags", "Tags"),
                ("recent", "hm-recent", "Recent"),
            ];
            let mut rows: Vec<AnyElement> = SECTIONS
                .iter()
                .map(|&(key, id, label)| {
                    let on = !home_hidden.iter().any(|h| h == key);
                    sub(&pp, crate::i18n::t(label), None, switch(id, &pp, on, move |_, cx| settings::update(cx, |s| show_home_section(s, key, !on))))
                })
                .collect();
            // (issue 563)
            rows.push(sub(
                &pp,
                t!("Downloaded and copied files in Recent"),
                Some(t!("Files new in Downloads and files copied onto this PC show in the list even if never opened. When off, only what you opened.")),
                switch("hm-recent-arrivals", &pp, recent_arrivals, move |_, cx| settings::update(cx, |s| s.recent_arrivals = !recent_arrivals)),
            ));
            // the drives in groups, as This PC has them, each group on its own switch
            rows.push(sub(&pp, crate::i18n::t("Split the drives into groups"), Some(crate::i18n::t("Local disks, removable drives (USB, discs) and network drives are shown under their own headings, as in This PC.")), switch("hm-split-drives", &pp, split_drives, move |_, cx| settings::update(cx, |s| s.home_split_drives = !split_drives))));
            if split_drives {
                for (key, id, label) in [("drives_local", "hm-drives-local", "Local disks"), ("drives_removable", "hm-drives-removable", "Removable drives"), ("drives_network", "hm-drives-network", "Network drives")] {
                    let on = !home_hidden.iter().any(|h| h == key);
                    rows.push(sub(&pp, crate::i18n::t(label), None, switch(id, &pp, on, move |_, cx| settings::update(cx, |s| show_home_section(s, key, !on)))));
                }
            }
            rows
        },
        cx,
    )));
    // under headings, each group's settings in the order they were added above
    let mut out = Vec::with_capacity(v.len() + AppearanceGroup::ALL.len());
    for group in AppearanceGroup::ALL {
        let (mine, rest): (Vec<_>, Vec<_>) = v.into_iter().partition(|(g, _)| *g == group);
        v = rest;
        if !mine.is_empty() {
            part_at(out.len(), group.sub());
            out.push(section(p, group.title()));
            out.extend(mine.into_iter().map(|(_, e)| e));
        }
    }
    out
}

/// The headings of the Appearance page, in the page's order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AppearanceGroup {
    Theme,
    Text,
    Window,
    Tabs,
    Toolbar,
    Sidebar,
    Files,
    Preview,
    Home,
}

/// A row of the Appearance page goes into `g`'s group: the search notes it on the group's sub-page from here on. (The group is
/// evaluated before the row's card in each `(group, card)` pair, so the card notes itself in the right place.)
fn ag(g: AppearanceGroup) -> AppearanceGroup {
    note_as(g.sub());
    g
}

impl AppearanceGroup {
    /// The sub-page a heading's settings are on now.
    fn sub(self) -> Sub {
        match self {
            Self::Theme | Self::Text => Sub::AppearanceTheme,
            Self::Window => Sub::AppearanceWindow,
            Self::Tabs => Sub::Tabs,
            Self::Toolbar => Sub::AppearanceBars,
            Self::Sidebar => Sub::AppearanceSidebar,
            Self::Files => Sub::FilesView,
            Self::Preview => Sub::FilesPreview,
            Self::Home => Sub::AppearanceHome,
        }
    }

    const ALL: [AppearanceGroup; 9] = [Self::Theme, Self::Text, Self::Window, Self::Tabs, Self::Toolbar, Self::Sidebar, Self::Files, Self::Preview, Self::Home];

    fn title(self) -> &'static str {
        match self {
            Self::Theme => t!("Theme"),
            Self::Text => t!("Text"),
            Self::Window => t!("Window"),
            Self::Tabs => t!("Tabs"),
            Self::Toolbar => t!("Toolbar"),
            Self::Sidebar => t!("Sidebar"),
            Self::Files => t!("File list"),
            Self::Preview => t!("Preview pane"),
            Self::Home => t!("Home"),
        }
    }
}

fn hsla_alpha(c: u32, a: f32) -> Hsla {
    let mut h: Hsla = rgb(c).into();
    h.a = a;
    h
}

/// Every font installed on the PC (alphabetical, without internal `.` or vertical `@` faces).
fn font_choices(cx: &App) -> Vec<String> {
    sort_font_names(cx.text_system().all_font_names())
}

/// Filters out blank, internal (`.…`), and vertical (`@…`) font faces, then sorts alphabetically without duplicates.
fn sort_font_names(names: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = names
        .into_iter()
        .filter(|f| {
            let trimmed = f.trim();
            !trimmed.is_empty() && !trimmed.starts_with('.') && !trimmed.starts_with('@')
        })
        .collect();
    out.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    out.dedup();
    out
}

fn layout(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    use rf_core::SortKey;
    let mut v = vec![
        card(
            p,
            L::FolderSync,
            t!("Use the same layout and sorting in all folders"),
            Some(t!("When off, each folder remembers its own view and sorting.")),
            sw("sync-layout", p, s.sync_layout, |s, v| s.sync_layout = v),
        ),
        card(
            p,
            L::MousePointer,
            t!("Ctrl+wheel changes the layout"),
            Some(t!("When on, Ctrl+wheel steps through the layouts (Details, List, Cards, Grid, Columns) and Ctrl+Shift+wheel through the sizes of the one shown. When off, it zooms as in Explorer.")),
            sw("ctrl-wheel-layouts", p, s.ctrl_wheel_layouts, |s, v| s.ctrl_wheel_layouts = v),
        ),
        card(
            p,
            L::LayoutGrid,
            t!("Default layout"),
            Some(t!("Adaptive: folders that mostly contain images or videos open in grid view.")),
            dropdown(
                "view",
                p,
                s.default_view,
                vec![
                    (DefaultView::Details, t!("Details").into()),
                    (DefaultView::Grid, t!("Grid").into()),
                    (DefaultView::Columns, t!("Columns").into()),
                    (DefaultView::List, t!("List").into()),
                    (DefaultView::Cards, t!("Cards").into()),
                    (DefaultView::Adaptive, t!("Adaptive").into()),
                ],
                |s, v| s.default_view = v,
            ),
        ),
        // (Discussion 730: Downloads small in one pane, a new archive opened big in the other)
        card(
            p,
            L::Rows3,
            t!("Default row size"),
            Some(t!("Folders without a layout of their own open at this size in Details and List")),
            dropdown("default-row-size", p, s.default_row_size, size_steps(crate::folder_view::ROW_SIZES, 1), |s, v| s.default_row_size = v),
        ),
        card(
            p,
            L::LayoutGrid,
            t!("Default icon size"),
            Some(t!("Folders without a layout of their own open at this size in the grid")),
            dropdown("default-grid-size", p, s.default_grid_size, size_steps(crate::folder_view::GRID_SIZES.map(|g| g.0), 2), |s, v| s.default_grid_size = v),
        ),
        section(p, t!("Sort and group")),
        card(
            p,
            L::ArrowUpDown,
            t!("Sort"),
            None,
            dropdown(
                "sort",
                p,
                s.default_sort,
                vec![
                    (SortKey::Name, t!("Name").into()),
                    (SortKey::Modified, t!("Date modified").into()),
                    (SortKey::Created, t!("Date created").into()),
                    (SortKey::Type, t!("Type").into()),
                    (SortKey::Size, t!("Size").into()),
                ],
                |s, v| s.default_sort = v,
            ),
        ),
        card(p, L::ArrowDownWideNarrow, t!("Descending order"), None, sw("sort-desc", p, s.default_sort_desc, |s, v| s.default_sort_desc = v)),
        card(p, L::FolderUp, t!("Folders first"), None, sw("dirs-first", p, s.folders_first, |s, v| s.folders_first = v)),
        card(
            p,
            L::ListTree,
            t!("Group by"),
            None,
            dropdown(
                "group",
                p,
                group_ix(&s.default_group),
                vec![
                    (0, t!("None").into()),
                    (1, t!("Name").into()),
                    (2, t!("Type").into()),
                    (3, t!("Date modified").into()),
                    (4, t!("Size").into()),
                    (5, t!("Date created").into()),
                    (6, t!("Year").into()),
                    (7, t!("Month").into()),
                    (8, t!("Day").into()),
                    (9, t!("Tag").into()),
                ],
                |s, v| s.default_group = crate::folder_view::GroupBy::ALL[v.min(9)].1.into(),
            ),
        ),
        section(p, t!("Details view")),
    ];
    let c = s.columns.clone();
    let pp = *p;
    v.push(expander(
        "columns",
        p,
        L::Columns3,
        t!("Columns"),
        Some(t!("Name column is always visible")),
        None,
        move || {
            type Set = fn(&mut Settings, bool);
            let rows: [(&str, bool, Set); 11] = [
                (t!("Date modified"), c.modified, |s, v| s.columns.modified = v),
                (t!("Date created"), c.created, |s, v| s.columns.created = v),
                (t!("Type"), c.kind, |s, v| s.columns.kind = v),
                (t!("Size"), c.size, |s, v| s.columns.size = v),
                (t!("File tag"), c.tags, |s, v| s.columns.tags = v),
                (t!("Git status"), c.git, |s, v| s.columns.git = v),
                (t!("Sync status"), c.sync, |s, v| s.columns.sync = v),
                (t!("Last commit message"), c.git_message, |s, v| s.columns.git_message = v),
                (t!("Commit author"), c.git_author, |s, v| s.columns.git_author = v),
                (t!("Commit date"), c.git_date, |s, v| s.columns.git_date = v),
                (t!("Commit hash"), c.git_hash, |s, v| s.columns.git_hash = v),
            ];
            rows.into_iter()
                .enumerate()
                .map(|(i, (label, on, set))| sub(&pp, label, None, switch(("col-sw", i), &pp, on, move |_, cx| settings::update(cx, |s| set(s, !on)))))
                .collect()
        },
        cx,
    ));
    v
}

pub fn group_ix(g: &str) -> usize {
    crate::folder_view::GroupBy::ALL.iter().position(|(_, name)| *name == g).unwrap_or(0)
}

fn files(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    let mut v = vec![section(p, t!("Appearance"))];
    let (h, sys, dot) = (s.show_hidden, s.show_system_files, s.show_dot_files);
    let pp = *p;
    v.push(expander(
        "hidden",
        p,
        L::EyeOff,
        t!("Hidden items"),
        None,
        None,
        move || {
            vec![
                sub(&pp, t!("Show hidden items"), Some("Ctrl+H"), switch("h1", &pp, h, move |_, cx| settings::update(cx, |s| s.show_hidden = !h))),
                sub(
                    &pp,
                    t!("Show protected operating system files"),
                    Some(t!("System files such as desktop.ini and thumbs.db")),
                    switch("h2", &pp, sys, move |_, cx| settings::update(cx, |s| s.show_system_files = !sys)),
                ),
                sub(
                    &pp,
                    t!("Show files that start with a dot"),
                    Some(t!("When off, items such as .git and .config are treated as hidden")),
                    switch("h3", &pp, dot, move |_, cx| settings::update(cx, |s| s.show_dot_files = !dot)),
                ),
            ]
        },
        cx,
    ));
    v.push(card(p, L::FileType, t!("Show file extensions"), None, sw("ext", p, s.show_extensions, |s, v| s.show_extensions = v)));
    if s.show_extensions {
        v.push(card(
            p,
            L::Link,
            t!("Hide shortcut extensions"),
            Some(t!("Hides .lnk, .url, .pif and .appref-ms extensions even when file extensions are shown")),
            sw("hide-shortcut-ext", p, s.hide_shortcut_extensions, |s, v| s.hide_shortcut_extensions = v),
        ));
    }
    v.push(card(p, L::Image, t!("Show thumbnails"), None, sw("thumbs", p, s.show_thumbnails, |s, v| s.show_thumbnails = v)));
    if s.show_thumbnails {
        v.push(card(p, L::List, t!("Show thumbnails in the List layout too"), None, sw("thumbs-list", p, s.list_thumbnails, |s, v| s.list_thumbnails = v)));
    }
    #[cfg(windows)]
    let placeholder_choices = || {
        vec![
            (PlaceholderIconsPref::Off, t!("Off").into()),
            (PlaceholderIconsPref::Folders, t!("Folders only").into()),
            (PlaceholderIconsPref::Files, t!("Files only").into()),
            (PlaceholderIconsPref::All, t!("Files and folders").into()),
        ]
    };
    #[cfg(windows)]
    let preview_placeholder = s.windows_preview_icons;
    #[cfg(windows)]
    v.push(expander(
        "win-icons",
        p,
        L::Image,
        t!("Windows' icons while pictures load"),
        Some(t!("Until an item's own picture comes, and in the preview pane, Windows' icon for its type (the folder's, the file type's, a custom one) instead of rustyfiles' own")),
        Some(dropdown("win-icons", p, s.windows_placeholder_icons, placeholder_choices(), |s, v| s.windows_placeholder_icons = v)),
        move || {
            vec![sub(
                &pp,
                t!("Preview pane"),
                Some(t!("Windows' icons in the preview pane for items without a thumbnail")),
                dropdown(
                    "win-preview-icons",
                    &pp,
                    preview_placeholder,
                    vec![
                        (None, t!("Same as above").into()),
                        (Some(PlaceholderIconsPref::Off), t!("Off").into()),
                        (Some(PlaceholderIconsPref::Folders), t!("Folders only").into()),
                        (Some(PlaceholderIconsPref::Files), t!("Files only").into()),
                        (Some(PlaceholderIconsPref::All), t!("Files and folders").into()),
                    ],
                    |s, v| s.windows_preview_icons = v,
                ),
            )]
        },
        cx,
    ));
    #[cfg(windows)]
    v.push(card(
        p,
        L::BadgeCheck,
        t!("Show other programs' icon overlays"),
        Some(t!("The status marks programs such as Google Drive, OneDrive and TortoiseGit put in the corner of icons in Explorer.")),
        sw("overlays", p, s.show_overlays, |s, v| s.show_overlays = v),
    ));
    v.push(card(p, L::SquareCheck, t!("Show checkboxes when selecting"), None, sw("checkboxes", p, s.show_checkboxes, |s, v| s.show_checkboxes = v)));

    part_at(v.len(), Sub::FilesBehaviour);
    v.push(section(p, t!("Behaviors")));
    v.push(card(
        p,
        L::MousePointerClick,
        t!("Open items with a single click"),
        None,
        dropdown(
            "single-click",
            p,
            s.single_click,
            vec![(ClickPref::Never, t!("Never").into()), (ClickPref::Folders, t!("Folders only").into()), (ClickPref::Always, t!("Always").into())],
            |s, v| s.single_click = v,
        ),
    ));
    v.push(card(p, L::SquarePlus, t!("Open folders in a new tab"), None, sw("dir-newtab", p, s.open_folders_in_new_tab, |s, v| s.open_folders_in_new_tab = v)));
    part_at(v.len(), Sub::FilesDelete);
    v.push(card(
        p,
        L::Trash,
        t!("Confirm before deleting"),
        None,
        dropdown(
            "confirm-del",
            p,
            s.confirm_delete,
            vec![
                (DeletePref::Always, t!("Always").into()),
                (DeletePref::PermanentOnly, t!("Only for permanent deletion").into()),
                (DeletePref::Never, t!("Never").into()),
            ],
            |s, v| s.confirm_delete = v,
        ),
    ));
    v.push(card(
        p,
        L::TrashOff,
        t!("Move deleted items to the Recycle Bin"),
        Some(t!("When off, Delete also deletes permanently, like Shift+Delete")),
        sw("delete-to-bin", p, s.delete_to_bin, |s, v| s.delete_to_bin = v),
    ));
    v.push(card(p, L::TriangleAlert, t!("Warn when the extension changes"), None, sw("ext-warn", p, s.warn_extension_change, |s, v| s.warn_extension_change = v)));
    v.push(card(
        p,
        L::Wand,
        t!("Correct characters names cannot have"),
        Some(t!("Characters Windows does not allow are corrected on Enter: a colon becomes \" - \"; / \\ | become a dash, \" a single quote; * ? < > are taken out.")),
        sw("fix-names", p, s.fix_name_characters, |s, v| s.fix_name_characters = v),
    ));
    v.push(card(
        p,
        L::TextCursorInput,
        t!("F2 renames several items in place"),
        Some(t!("The selected items' names are edited together: what you type or delete in the box happens in all of them, and a right click inserts a number or a date. Off, the bulk rename window opens.")),
        sw("multi-rename", p, s.rename_several_in_place, |s, v| s.rename_several_in_place = v),
    ));
    part_at(v.len(), Sub::FilesBehaviour);
    v.push(card(p, L::MousePointer, t!("Select on hover"), None, sw("hover-sel", p, s.select_on_hover, |s, v| s.select_on_hover = v)));
    v.push(card(
        p,
        L::Info,
        t!("Show details on hover"),
        Some(t!("The box with the size, the dates and a picture's dimensions when the pointer rests on an item")),
        sw("hover-details", p, s.item_hover_details, |s, v| s.item_hover_details = v),
    ));
    // what typing in a folder's list does: select (Explorer), filter (issue 106), or the search box (Discord, 2026-11-30)
    let typing = |s: &Settings| if s.type_to_search { 2 } else if s.type_to_filter && s.filter_arrow_navigation { 3 } else if s.type_to_filter { 1 } else { 0 };
    let typing_label = |n: u8| match n {
        1 => t!("Filters this folder"),
        2 => t!("Types into the search box"),
        3 => t!("Filters with direct navigation"),
        _ => t!("Selects the item whose name begins with it"),
    };
    let now = typing(s);
    v.push(card(
        p,
        L::ListFilter,
        t!("Typing in a folder"),
        Some(t!("In the search box the letters filter this folder, and Enter searches its subfolders too.")),
        crate::select_box::select_box("type-action", p, typing_label(now), move |cx| {
            let now = typing(cx.global::<Settings>());
            [0u8, 1, 3, 2]
                .into_iter()
                .map(|n| {
                    Choice::new(typing_label(n), n == now, move |_, cx| {
                        settings::update(cx, move |s| {
                            s.type_to_filter = n == 1 || n == 3;
                            s.type_to_search = n == 2;
                            s.filter_arrow_navigation = n == 3;
                        })
                    })
                })
                .collect()
        }),
    ));
    v.push(card(
        p,
        L::Keyboard,
        t!("Go to the parent folder with Backspace"),
        Some(t!("When off, Backspace in the file list goes back in history. When on, it goes to the parent folder if the filter is empty.")),
        sw("backspace-to-parent", p, s.backspace_to_parent, |s, v| s.backspace_to_parent = v),
    ));
    v.push(card(p, L::ArrowUp, t!("Double-click empty space to go up a folder"), None, sw("dbl-up", p, s.double_click_up, |s, v| s.double_click_up = v)));
    v.push(card(
        p,
        L::ListChecks,
        t!("Start a selection box from a row's empty space"),
        Some(t!("In the Details and Columns views. Off: an item is dragged from anywhere on its row.")),
        sw("row-box", p, s.row_selection_box, |s, v| s.row_selection_box = v),
    ));
    v.push(card(p, L::FolderUp, t!("Select the previous folder when going up"), None, sw("prev-sel", p, s.select_previous_on_up, |s, v| s.select_previous_on_up = v)));
    v.push(card(
        p,
        L::SquareTerminal,
        t!("Run commands from the address bar"),
        Some(t!("Text typed into the address bar that is not an existing place is looked up as a program (cmd, powershell, wt…) and started in the open folder; confirmed with Enter")),
        sw("addr-cmd", p, s.address_commands, |s, v| s.address_commands = v),
    ));
    #[cfg(windows)]
    v.push(card(
        p,
        L::FolderTree,
        t!("Real folder names in the address bar"),
        Some(t!("The path shows the folders' names on the disk (Users, Documents…) instead of the names Windows translates them to, as programs and commands use them")),
        sw("addr-real", p, s.address_real_names, |s, v| s.address_real_names = v),
    ));
    part_at(v.len(), Sub::FilesArchives);
    v.push(card(
        p,
        L::FileArchive,
        t!("Open archives like folders"),
        Some(t!("Double-click a ZIP, 7z or tar file to browse it; files you open inside are extracted to a temporary folder")),
        sw("browse-arc", p, s.browse_archives, |s, v| s.browse_archives = v),
    ));
    if s.browse_archives {
        use crate::settings::ArchiveOpen as A;
        v.push(card(
            p,
            L::AppWindow,
            t!("Where archives open"),
            None,
            dropdown("archives-open-in", p, s.archives_open_in, vec![(A::Here, t!("In the same tab").to_string()), (A::NewTab, t!("In a new tab").to_string()), (A::NewWindow, t!("In a new window").to_string())], |s, v| {
                s.archives_open_in = v
            }),
        ));
    }
    {
        use crate::settings::QuickCompress as Q;
        let mut options = vec![(Q::Menu, t!("Only open the menu").to_string()), (Q::Zip, "ZIP".into()), (Q::SevenZ, "7z".into()), (Q::TarZst, "tar.zst".into()), (Q::TarGz, "tar.gz".into()), (Q::Tar, "tar".into())];
        if crate::archive_view::winrar().is_some() || s.quick_compress == Q::Rar {
            options.push((Q::Rar, "RAR (WinRAR)".into()));
        }
        v.push(card(
            p,
            L::Archive,
            t!("Clicking Compress"),
            Some(t!("A click on Compress in the right-click menu compresses the selection in this format at once; the other ways open when you hover over it")),
            dropdown("quick-compress", p, s.quick_compress, options, |s, v| s.quick_compress = v),
        ));
    }
    {
        use crate::settings::PlainDrag as D;
        part_at(v.len(), Sub::FilesCopy);
        v.push(card(
            p,
            L::Move,
            t!("Dragging and dropping"),
            Some(t!("What a drag without Ctrl or Shift does. Ctrl always copies, Shift always moves.")),
            dropdown(
                "plain-drag",
                p,
                s.plain_drag,
                vec![
                    (D::Auto, if cfg!(windows) { t!("As Windows does: move on the same drive, copy to another") } else { t!("Move on the same drive, copy to another") }.to_string()),
                    (D::Move, t!("Always move").to_string()),
                    (D::Copy, t!("Always copy").to_string()),
                ],
                |s, v| s.plain_drag = v,
            ),
        ));
        v.push(card(
            p,
            L::Move,
            t!("Open a folder when a drag rests on it"),
            Some(t!("Holding files over a folder (in the list, the sidebar or the tree) for a moment opens it, so the drop can go deeper")),
            sw("spring-folders", p, s.spring_folders, |s, v| s.spring_folders = v),
        ));
        use crate::settings::QuickExtract as X;
        let options = vec![
            (X::Menu, t!("Only open the menu").to_string()),
            (X::Named, t!("Extract to a folder").to_string()),
            (X::Smart, t!("Extract smartly").to_string()),
            (X::Here, t!("Extract here").to_string()),
        ];
        part_at(v.len(), Sub::FilesArchives);
        v.push(card(
            p,
            L::FolderOutput,
            t!("Clicking Extract"),
            Some(t!("A click on Extract in the right-click menu extracts the archive this way at once; the other ways open when you hover over it")),
            dropdown("quick-extract", p, s.quick_extract, options, |s, v| s.quick_extract = v),
        ));
    }
    v.push(card(
        p,
        L::FolderOutput,
        t!("Open the folder after extracting"),
        Some(t!("When an archive is extracted into a new folder, that folder opens in a new tab")),
        sw("open-extracted", p, s.open_after_extract, |s, v| s.open_after_extract = v),
    ));
    part_at(v.len(), Sub::FileSearch);
    #[cfg(windows)]
    v.push(card(
        p,
        L::Search,
        t!("Use the Windows Search index"),
        Some(t!("In indexed folders, file contents are searched too and filters like kind:picture or size:>10MB work")),
        sw("search-index", p, s.search_index, |s, v| s.search_index = v),
    ));
    v.push(card(
        p,
        L::Zap,
        t!("Fast search index"),
        Some(&name_index_status()),
        sw("name-index", p, s.name_index, |s, v| s.name_index = v),
    ));
    if s.name_index {
        v.push(card(
            p,
            L::HardDrive,
            t!("Index hard drives too"),
            Some(t!("Spinning hard drives (HDD) are left out by default: reading one takes minutes and can be heard. When on, the drive is read while the PC is idle.")),
            sw("index-hard-drives", p, s.index_hard_drives, |s, v| s.index_hard_drives = v),
        ));
        // (this card and the two others of drives go by letter, which a drive of Linux has not)
        if cfg!(windows) {
            v.push(index_drives_card(p, s, cx));
        }
        v.push(index_exclusions(p, s));
    }
    part_at(v.len(), Sub::GeneralLanguage);
    v.push(card(
        p,
        L::HardDrive,
        t!("Size format"),
        None,
        dropdown(
            "size-fmt",
            p,
            (s.decimal_sizes, s.binary_prefixes && !s.decimal_sizes),
            vec![
                ((false, false), t!("Binary (1 KB = 1024 bytes)").into()),
                ((false, true), t!("Binary, IEC names (1 KiB = 1024 bytes)").into()),
                ((true, false), t!("Decimal (1 KB = 1000 bytes)").into()),
            ],
            |s, (decimal, iec)| {
                s.decimal_sizes = decimal;
                s.binary_prefixes = iec;
            },
        ),
    ));
    let pp = *p;
    part_at(v.len(), Sub::FilesSizes);
    v.push(expander(
        "folder-sizes",
        p,
        L::FolderSearch,
        t!("Calculate folder sizes"),
        Some(t!("The Size column shows the total size of folders")),
        Some(sw("calc-sizes", p, s.calculate_folder_sizes, |s, v| s.calculate_folder_sizes = v)),
        move || {
            vec![
                h_flex()
                    .mx_4()
                    .my_2()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .items_center()
                    .rounded(theme::RADIUS_SM)
                    .bg(hsla_alpha(0xFCE100, 0.12))
                    .child(Icon::new(L::CircleAlert).size(px(14.)).text_color(rgb(0xFCE100)))
                    // (wrapped: a longer language ran out of the box, issue 283)
                    .child(div().flex_1().min_w_0().whitespace_normal().text_xs().text_color(pp.text).child(t!("Large folders can increase disk and CPU usage; calculation runs in the background and the interface stays responsive.")))
                    .into_any_element(),
            ]
        },
        cx,
    ));

    v.push(card(
        p,
        L::Network,
        t!("On network drives too"),
        Some(t!("Off, folder sizes are calculated on this PC's drives only, and network shares are left alone")),
        sw("calc-sizes-net", p, s.folder_sizes_on_network, |s, v| s.folder_sizes_on_network = v),
    ));
    v.push(card(
        p,
        L::HardDrive,
        t!("Show size on disk for folders"),
        Some(t!("The Size column shows folders by the space they take on disk (rounded up to whole clusters) instead of the sum of their file sizes; sorting follows it")),
        sw("folder-on-disk", p, s.folder_size_on_disk, |s, v| s.folder_size_on_disk = v),
    ));
    v.push(card(
        p,
        L::Search,
        t!("Folder sizes from Everything"),
        Some(t!("When Everything is running and indexes folder sizes (Options › Indexes › Index folder size), folder sizes come from its index, without walking the disk. Folders it does not know are measured only with \"Calculate folder sizes\" on, or when asked for.")),
        sw("sizes-everything", p, s.folder_sizes_everything, |s, v| s.folder_sizes_everything = v),
    ));
    // issue 1378
    v.push(card(
        p,
        L::Copy,
        t!("Smallest duplicate file"),
        Some(t!("Disk usage's Duplicates tab does not compare files smaller than this")),
        dropdown(
            "dupes-min",
            p,
            s.duplicates_min_mb,
            std::iter::once((0, t!("Any size").to_string())).chain([1u32, 10, 100, 1024].into_iter().map(|m| (m, rf_core::format::size(m as u64 * 1024 * 1024)))).collect(),
            |s, v| s.duplicates_min_mb = v,
        ),
    ));

    // Files' folder aliases: "@name" in the address box
    part_at(v.len(), Sub::AppearanceSidebar);
    v.push(section(p, t!("Drives")));
    if cfg!(windows) {
        v.push(hidden_drives_card(p, s));
    }
    if !s.hidden_places.is_empty() {
        v.push(hidden_places_card(p, s));
    }
    part_at(v.len(), Sub::Aliases);
    v.push(section(p, t!("Folder aliases")));
    let aliases: Vec<(String, std::path::PathBuf)> = s.folder_aliases.iter().map(|(n, p)| (n.clone(), p.clone())).collect();
    let count = aliases.len();
    v.push(expander(
        "aliases",
        p,
        L::AtSign,
        t!("Aliases"),
        Some(t!("Type @name in the address bar to go to a folder. To add one, right-click a folder with Shift held and choose \"Add alias…\" (or turn on Settings › General › Always show every command in the right-click menu).")),
        Some(div().text_sm().text_color(p.text_secondary).child(count.to_string()).into_any_element()),
        move || {
            if aliases.is_empty() {
                return vec![sub(&pp, t!("No aliases yet"), None, div().into_any_element())];
            }
            aliases
                .into_iter()
                .enumerate()
                .map(|(i, (name, path))| {
                    let key = name.clone();
                    sub(
                        &pp,
                        &format!("@{name}"),
                        Some(&path.to_string_lossy()),
                        button(("alias-rm", i), &pp, t!("Remove"), move |_, cx| {
                            let key = key.clone();
                            settings::update(cx, move |s| {
                                s.folder_aliases.remove(&key);
                            });
                        }),
                    )
                })
                .collect()
        },
        cx,
    ));
    v
}

fn actions(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    let mut grid = div().px_4().py_3().flex().flex_wrap().gap_x_6().gap_y_0p5();
    let capturing = crate::keymap_editor::capturing(cx);
    let entries = crate::command_palette::shortcut_entries();
    let conflicts = crate::keymap_editor::conflicts(&entries, &|a| crate::keymap_editor::custom_keys(a, cx));
    for (i, (label, keys, action)) in entries.into_iter().enumerate() {
        let custom = crate::keymap_editor::custom_keys(&action, cx);
        // another command has the same keys: both are marked, hovering says which
        let clash = conflicts.get(&action).map(|other| format!("{} {}", t!("Same shortcut:"), crate::i18n::t(other)));
        let waiting = capturing.as_deref() == Some(action.as_str());
        let shown: SharedString = if waiting {
            t!("Press keys…").into()
        } else if let Some(k) = &custom {
            crate::keymap_editor::pretty(k).into()
        } else if keys.is_empty() {
            "—".into()
        } else {
            keys.into()
        };
        let act = action.clone();
        let reset_act = action.clone();
        grid = grid.child(
            h_flex()
                .id(("kb", i))
                .w(px(380.))
                .h(px(32.))
                .px_2()
                .rounded(theme::RADIUS_SM)
                .justify_between()
                .items_center()
                .text_sm()
                .cursor_pointer()
                .hover(|s| s.bg(p.pressed))
                .when(waiting, |d| d.bg(p.selection))
                .on_click(move |_, window, cx| {
                    crate::keymap_editor::start(act.clone(), cx);
                    window.refresh();
                })
                .child(crate::i18n::t(label))
                .child(
                    h_flex()
                        .id(("kb-keys", i))
                        .gap_1()
                        .items_center()
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(p.border)
                                .text_xs()
                                .text_color(if clash.is_some() && !waiting {
                                    p.danger
                                } else if waiting || custom.is_some() {
                                    p.accent
                                } else {
                                    p.text_secondary
                                })
                                .when(clash.is_some() && !waiting, |d| d.border_color(p.danger))
                                .child(shown),
                        )
                        .when_some(clash.filter(|_| !waiting), |d, tip| {
                            d.tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
                        })
                        .when(custom.is_some() && !waiting, |d| {
                            d.child(
                                div()
                                    .id(("kb-reset", i))
                                    .px_1()
                                    .rounded(theme::RADIUS_SM)
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .hover(|s| s.bg(p.pressed))
                                    .child("↺")
                                    .on_click(move |_, window, cx| {
                                        cx.stop_propagation();
                                        crate::keymap_editor::reset(&reset_act, cx);
                                        window.refresh();
                                    }),
                            )
                        }),
                ),
        );
    }
    vec![
        card(
            p,
            L::Clock,
            t!("Show past folders in the command palette"),
            Some(t!("As you type, folders you went to before are listed with the commands. Ctrl+P always searches past folders only.")),
            sw("palette-folders", p, s.palette_folder_history, |s, v| s.palette_folder_history = v),
        ),
        shell(p)
            .child(card_body(
                p,
                L::Keyboard,
                t!("Keyboard shortcuts").into(),
                Some(t!("To change a shortcut, click a command and press the new keys (Esc: cancel, Delete: no shortcut). ↺ restores the default.").into()),
                None,
            ))
            .child(div().h(px(1.)).bg(p.divider))
            .child(grid)
            .into_any_element(),
    ]
}

fn tags(p: &Palette, cx: &mut App) -> Vec<AnyElement> {
    let defs = cx.global::<crate::tags::Tags>().0.defs.clone();
    let mut list = v_flex().py_1();
    for d in defs {
        let (id, name, color) = (d.id, d.name.clone(), d.color);
        let rename_name = name.clone();
        list = list.child(
            h_flex()
                .min_h(px(48.))
                .pl(px(56.))
                .pr_4()
                .gap_3()
                .items_center()
                .child(
                    div()
                        .id(("tag-color", id as usize))
                        .size(px(18.))
                        .rounded_full()
                        .bg(rgb(color))
                        .cursor_pointer()
                        .on_click(move |ev: &ClickEvent, window, cx| {
                            let items = TAG_COLORS
                                .iter()
                                .map(|(n, c)| {
                                    let c = *c;
                                    Item::action(crate::i18n::t(n), MenuIcon::Dot(rgb(c).into()), move |_, cx| crate::tags::update(cx, |t| t.recolor(id, c)))
                                        .checked(c == color)
                                })
                                .collect();
                            fluent_menu::show(Menu { quick: Vec::new(), items }, ev.position(), window, cx);
                        }),
                )
                .child(div().flex_1().text_sm().child(crate::tags::name(&name)))
                .child(button(("tag-edit", id as usize), p, t!("Rename"), move |window, cx| {
                    // the box starts from the name the list shows: a tag the app came with is kept under its English key and shown
                    // in the interface's language, and the box began with the stored one (issue 320)
                    tag_name_dialog(Some((id, crate::tags::name(&rename_name))), window, cx)
                }))
                .child(button(("tag-del", id as usize), p, t!("Delete"), move |window, cx| {
                    crate::prompt::show(
                        t!("Delete tag?"),
                        Some(t!("The tag is removed from all items. Files are not deleted.").to_string()),
                        None,
                        vec![
                            crate::prompt::Button::new(t!("Delete"), crate::prompt::Kind::Danger, move |_, _, cx| {
                                crate::tags::update(cx, |t| t.remove(id));
                                Ok(())
                            }),
                            crate::prompt::Button::cancel(),
                        ],
                        window,
                        cx,
                    )
                })),
        );
    }
    vec![
        shell(p)
            .child(card_body(
                p,
                L::Tag,
                t!("Tags").into(),
                Some(t!("Group files independently of folders using colored tags. Click a color to change it.").into()),
                Some(button("tag-new", p, t!("New tag"), |window, cx| tag_name_dialog(None, window, cx))),
            ))
            .child(div().h(px(1.)).bg(p.divider))
            .child(list)
            .into_any_element(),
    ]
}

const TAG_COLORS: [(&str, u32); 8] = [
    ("Red", 0xFF453A),
    ("Orange", 0xFF9F0A),
    ("Yellow", 0xFFD60A),
    ("Green", 0x30D158),
    ("Turquoise", 0x40C8E0),
    ("Blue", 0x0A84FF),
    ("Purple", 0xBF5AF2),
    ("Gray", 0x8E8E93),
];

fn tag_name_dialog(existing: Option<(u32, String)>, window: &mut Window, cx: &mut App) {
    let title = if existing.is_some() { t!("Rename tag") } else { t!("New tag") };
    let initial = existing.as_ref().map(|e| e.1.clone()).unwrap_or_default();
    crate::prompt::show(
        title,
        None,
        Some((initial, t!("Tag name").to_string())),
        vec![
            crate::prompt::Button::new(t!("Save"), crate::prompt::Kind::Primary, move |value, _, cx| {
                let name = value.unwrap_or_default().trim().to_string();
                if name.is_empty() {
                    return Err(t!("Enter a name").to_string());
                }
                match &existing {
                    // (left as it was: the tag keeps the name it has, which every language shows in its own word)
                    Some((_, shown)) if *shown == name => {}
                    Some((id, _)) => crate::tags::update(cx, |t| t.rename(*id, &name)),
                    None => crate::tags::update(cx, |t| {
                        t.add(&name, TAG_COLORS[t.defs.len() % TAG_COLORS.len()].1);
                    }),
                }
                Ok(())
            }),
            crate::prompt::Button::cancel(),
        ],
        window,
        cx,
    );
}

fn dev(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    // The editors that are installed (`rf_win::editors`): each is a button that chooses it, and "automatic" is the first of them.
    // The look for them asks the disk and the registry, so it runs on another thread and the page is drawn again when the list
    // is another one; while the page is open it is repeated now and then (an editor installed meanwhile shows up).
    static LOOKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let (editors, fresh) = rf_win::editors::peek();
    if !fresh && !LOOKING.swap(true, std::sync::atomic::Ordering::Relaxed) {
        cx.spawn(async move |cx| {
            let changed = cx.background_executor().spawn(async { rf_win::editors::refresh() }).await;
            LOOKING.store(false, std::sync::atomic::Ordering::Relaxed);
            if changed {
                let _ = cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }
    let ide_label = if s.ide_path.is_empty() {
        match editors.first() {
            Some(editor) => format!("{}: {}", t!("Automatic"), editor.name),
            None => t!("VS Code (automatic)").to_string(),
        }
    } else {
        match rf_win::editors::name_of(&editors, std::path::Path::new(&s.ide_path)) {
            // (one of the installed editors: its name says it; its path beside it broke over three lines)
            Some(name) => name.to_string(),
            None => s.ide_path.clone(),
        }
    };
    let choices = editors.iter().enumerate().map(|(i, editor)| {
        let exe = editor.exe.display().to_string();
        button(("ide-editor", i), p, editor.name, move |_, cx| {
            let exe = exe.clone();
            settings::update(cx, move |s| s.ide_path = exe)
        })
    });
    vec![
        card(
            p,
            L::Code,
            t!("\"Open in editor\" button in the status bar"),
            None,
            dropdown(
                "ide-btn",
                p,
                s.ide_button,
                vec![
                    (IdePref::GitRepos, t!("Show in Git repositories").into()),
                    (IdePref::Always, t!("Always show").into()),
                    (IdePref::Never, t!("Don't show").into()),
                ],
                |s, v| s.ide_button = v,
            ),
        ),
        card(
            p,
            L::SquareTerminal,
            t!("Editor"),
            Some(&ide_label),
            h_flex()
                .gap_2()
                .flex_wrap()
                .justify_end()
                .children(choices)
                .child(button("ide-browse", p, t!("Browse"), |window, cx| pick_into(window, cx, t!("Choose editor"), PickTarget::Ide)))
                .child(button("ide-reset", p, t!("Automatic"), |_, cx| settings::update(cx, |s| s.ide_path.clear())))
                .into_any_element(),
        ),
        terminal_card(p, s, cx),
        text_editor_card(p, s, &editors),
        card(
            p,
            L::GitCompare,
            t!("Show Git status"),
            Some(t!("Files' Git status inside repositories, the mark after a name and the commit columns; when off, Git is never run for the list")),
            sw("git-integration", p, s.git_integration, |s, v| s.git_integration = v),
        ),
        git_card(p, s, cx),
    ]
}

/// The program every Git command runs: `git` from the PATH, or any one through "Browse" (another Git, `wslgit.exe`), with the version
/// it answers with. It is asked on another thread, and again now and then while the page is open, as the editors above are.
fn git_card(p: &Palette, s: &Settings, cx: &mut App) -> AnyElement {
    static LOOKING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    fn looking() -> std::sync::MutexGuard<'static, Vec<String>> {
        LOOKING.lock().unwrap_or_else(|e| e.into_inner())
    }
    let (version, fresh) = rf_win::git_program::peek(&s.git_path);
    if !fresh && !looking().contains(&s.git_path) {
        looking().push(s.git_path.clone());
        let program = s.git_path.clone();
        cx.spawn(async move |cx| {
            let asked = program.clone();
            let changed = cx.background_executor().spawn(async move { rf_win::git_program::refresh(&asked) }).await;
            looking().retain(|l| *l != program);
            if changed {
                let _ = cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }
    let found = match version {
        Some(Some(version)) => format!("Git {version}"),
        Some(None) => t!("Git not found").to_string(),
        None => t!("Checking…").to_string(),
    };
    let label = if s.git_path.is_empty() { format!("{}: {found}", t!("Automatic")) } else { format!("{found} · {}", s.git_path) };
    card(
        p,
        L::GitBranch,
        "Git",
        Some(&label),
        h_flex()
            .gap_2()
            .flex_wrap()
            .justify_end()
            .child(button("git-browse", p, t!("Browse"), |window, cx| pick_into(window, cx, t!("Choose Git program"), PickTarget::Git)))
            .child(button("git-reset", p, t!("Automatic"), |_, cx| settings::update(cx, |s| s.git_path.clear())))
            .into_any_element(),
    )
}

/// The text editors a file can be edited in with F4 (or the toolbar's "Edit"): Notepad, the usual ones that are installed, the code
/// editors found for "Open in editor", or any program through "Browse".
fn text_editor_card(p: &Palette, s: &Settings, code_editors: &[rf_win::editors::Editor]) -> AnyElement {
    // (looked for once: a few files in the programs folders)
    static FOUND: std::sync::OnceLock<Vec<(&'static str, String)>> = std::sync::OnceLock::new();
    let found = FOUND.get_or_init(|| {
        let roots: Vec<std::path::PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(std::path::PathBuf::from).collect();
        let mut out = Vec::new();
        for (name, rel) in [("Notepad++", r"Notepad++\notepad++.exe"), ("Sublime Text", r"Sublime Text\sublime_text.exe"), ("Sublime Text 3", r"Sublime Text 3\sublime_text.exe")] {
            if let Some(exe) = roots.iter().map(|r| r.join(rel)).find(|p| p.is_file()) {
                out.push((name, exe.display().to_string()));
            }
        }
        out
    });
    let mut choices: Vec<(String, String)> = vec![("Notepad".to_string(), "notepad.exe".to_string())];
    choices.extend(found.iter().map(|(n, e)| (n.to_string(), e.clone())));
    choices.extend(code_editors.iter().map(|e| (e.name.to_string(), e.exe.display().to_string())));
    let label = if s.text_editor_path.is_empty() {
        t!("Automatic: Notepad").to_string()
    } else {
        choices.iter().find(|(_, e)| e.eq_ignore_ascii_case(&s.text_editor_path)).map_or_else(|| s.text_editor_path.clone(), |(n, _)| n.clone())
    };
    let buttons = choices.into_iter().enumerate().map(|(i, (name, exe))| {
        button(("text-editor-pick", i), p, name, move |_, cx| {
            let exe = exe.clone();
            settings::update(cx, move |s| s.text_editor_path = exe)
        })
    });
    card(
        p,
        L::FilePen,
        t!("Text editor (F4)"),
        Some(&label),
        h_flex()
            .gap_2()
            .flex_wrap()
            .justify_end()
            .children(buttons)
            .child(button("text-editor-browse", p, t!("Browse"), |window, cx| pick_into(window, cx, t!("Choose text editor"), PickTarget::TextEditor)))
            .child(button("text-editor-reset", p, t!("Automatic"), |_, cx| settings::update(cx, |s| s.text_editor_path.clear())))
            .into_any_element(),
    )
}

/// "Open in Terminal" starts this program: the terminals installed here as buttons, any other one through "Browse".
#[cfg(target_os = "linux")]
fn terminal_card(p: &Palette, s: &Settings, _cx: &mut App) -> AnyElement {
    static INSTALLED: std::sync::LazyLock<Vec<&str>> = std::sync::LazyLock::new(rf_win::shell::terminals);
    let label = if s.terminal_path.is_empty() { t!("Automatic").to_string() } else { s.terminal_path.clone() };
    let choices = INSTALLED.iter().enumerate().map(|(i, name)| {
        button(("terminal-pick", i), p, *name, move |_, cx| settings::update(cx, move |s| s.terminal_path = name.to_string()))
    });
    card(
        p,
        L::SquareTerminal,
        t!("Terminal"),
        Some(&label),
        h_flex()
            .gap_2()
            .flex_wrap()
            .justify_end()
            .children(choices)
            .child(button("terminal-browse", p, t!("Browse"), |window, cx| pick_into(window, cx, t!("Choose terminal"), PickTarget::Terminal)))
            .child(button("terminal-reset", p, t!("Automatic"), |_, cx| settings::update(cx, |s| s.terminal_path.clear())))
            .into_any_element(),
    )
}

/// "Open in Terminal" starts this program (issue 224): the usual ones as buttons, any other one through "Browse". Windows Terminal's
/// button opens a menu of its profiles, each with its own picture as Windows Terminal's new-tab menu shows it, and "Default profile".
#[cfg(windows)]
fn terminal_card(p: &Palette, s: &Settings, cx: &mut App) -> AnyElement {
    const KNOWN: &[(&str, &str)] = &[("pwsh.exe", "PowerShell 7"), ("powershell.exe", "Windows PowerShell"), ("cmd.exe", "cmd")];
    let wt = rf_win::shell::is_windows_terminal(&s.terminal_path);
    let profiles = wt_profiles(cx);
    let label = if s.terminal_path.is_empty() {
        t!("Automatic: Windows Terminal, else PowerShell").to_string()
    } else if wt {
        let profile = &s.terminal_profile;
        let name = profiles.iter().find(|p| p.id.eq_ignore_ascii_case(profile)).map(|p| p.name.clone());
        // (a GUID is no name to show: while the list is read, or for a profile that has gone, the terminal alone)
        match name.or_else(|| (!profile.is_empty() && !profile.starts_with('{')).then(|| profile.clone())) {
            Some(name) => format!("Windows Terminal · {name}"),
            None => "Windows Terminal".to_string(),
        }
    } else {
        KNOWN.iter().find(|(exe, _)| exe.eq_ignore_ascii_case(&s.terminal_path)).map_or_else(|| s.terminal_path.clone(), |(_, name)| name.to_string())
    };
    let choices = KNOWN.iter().enumerate().map(|(i, (exe, name))| {
        let exe = exe.to_string();
        button(("terminal-pick", i), p, *name, move |_, cx| {
            let exe = exe.clone();
            settings::update(cx, move |s| {
                s.terminal_path = exe;
                s.terminal_profile.clear();
            })
        })
    });
    let chosen = wt.then(|| s.terminal_profile.clone());
    card(
        p,
        L::SquareTerminal,
        t!("Terminal"),
        Some(&label),
        h_flex()
            .gap_2()
            .flex_wrap()
            .justify_end()
            .child(menu_button("terminal-wt", p, "Windows Terminal", move |cx| wt_profile_menu(chosen.as_deref(), cx)))
            .children(choices)
            .child(button("terminal-browse", p, t!("Browse"), |window, cx| pick_into(window, cx, t!("Choose terminal"), PickTarget::Terminal)))
            .child(button("terminal-reset", p, t!("Automatic"), |_, cx| {
                settings::update(cx, |s| {
                    s.terminal_path.clear();
                    s.terminal_profile.clear();
                })
            }))
            .into_any_element(),
    )
}

/// Windows Terminal's profiles as last read ([`rf_win::wt_profiles`]), and when. They are read on another thread when the page is
/// drawn, and again when it is drawn a minute later (a profile added in Windows Terminal meanwhile).
#[cfg(windows)]
#[derive(Default)]
struct WtProfiles {
    list: std::rc::Rc<Vec<rf_win::wt_profiles::Profile>>,
    read: Option<std::time::Instant>,
    reading: bool,
}
#[cfg(windows)]
impl Global for WtProfiles {}

/// The side of a profile's picture: the menu draws it at 16 px, so 32 is sharp up to 200 % scaling.
#[cfg(windows)]
const WT_ICON_PX: u32 = 32;

#[cfg(windows)]
fn wt_profiles(cx: &mut App) -> std::rc::Rc<Vec<rf_win::wt_profiles::Profile>> {
    let state = cx.default_global::<WtProfiles>();
    let stale = state.read.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(60));
    if stale && !state.reading {
        state.reading = true;
        cx.spawn(async move |cx| {
            let list = cx.background_executor().spawn(async move { rf_win::wt_profiles::profiles(WT_ICON_PX) }).await;
            let _ = cx.update(|cx| {
                let state = cx.default_global::<WtProfiles>();
                let changed = state.read.is_none() || state.list.iter().map(|p| (&p.id, &p.name)).ne(list.iter().map(|p| (&p.id, &p.name)));
                *state = WtProfiles { list: std::rc::Rc::new(list), read: Some(std::time::Instant::now()), reading: false };
                if changed {
                    cx.refresh_windows();
                }
            });
        })
        .detach();
    }
    cx.default_global::<WtProfiles>().list.clone()
}

/// The menu of Windows Terminal's button: its default profile, then every profile with its picture. `chosen`: the profile chosen
/// now (`Some("")` for the default one), when Windows Terminal is the terminal; it is checked as menus check their chosen row (the
/// tick in the picture's place, or before it in the liquid look).
#[cfg(windows)]
fn wt_profile_menu(chosen: Option<&str>, cx: &mut App) -> Vec<Item> {
    let pick = |id: String| {
        move |_: &mut Window, cx: &mut App| {
            let id = id.clone();
            settings::update(cx, move |s| {
                s.terminal_path = "wt.exe".to_string();
                s.terminal_profile = id;
            })
        }
    };
    let mut items = vec![Item::action(t!("Default profile"), MenuIcon::Lucide(L::SquareTerminal), pick(String::new())).checked(chosen == Some(""))];
    let profiles = wt_profiles(cx);
    if !profiles.is_empty() {
        items.push(Item::Separator);
    }
    for profile in profiles.iter() {
        let icon = match &profile.icon {
            Some(b) => {
                let icon = rf_win::ctxmenu::ShellIcon { width: b.width, height: b.height, bgra: b.data.clone(), monochrome: false };
                fluent_menu::shell_icon(&icon, cx).map(MenuIcon::Image).unwrap_or(MenuIcon::Lucide(L::SquareTerminal))
            }
            None => MenuIcon::Lucide(L::SquareTerminal),
        };
        let on = chosen.is_some_and(|c| c.eq_ignore_ascii_case(&profile.id));
        items.push(Item::action(profile.name.clone(), icon, pick(profile.id.clone())).checked(on));
    }
    items
}

/// A button with a chevron that opens a menu right under it (the menu's items are made when it is clicked).
fn menu_button(id: &'static str, p: &Palette, label: impl Into<SharedString>, items: impl Fn(&mut App) -> Vec<Item> + 'static) -> AnyElement {
    let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
    let seen = bounds.clone();
    div()
        .id(id)
        .relative()
        .h(px(32.))
        .pl_4()
        .pr_3()
        .flex()
        .items_center()
        .gap_2()
        .rounded(theme::RADIUS_SM)
        .bg(p.hover)
        .border_1()
        .border_color(p.border)
        .text_sm()
        .cursor_pointer()
        // Tab reaches the button, Enter / Space opens the menu
        .tab_index(0)
        .hover(|s| s.bg(p.pressed))
        .active(|s| s.opacity(0.8))
        .child(label.into())
        .child(Icon::new(L::ChevronDown).size(px(14.)).text_color(p.text_secondary))
        .child(canvas(move |b, _, _| seen.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
        .on_click(move |_, window, cx| {
            let b = bounds.get();
            let items = items(cx);
            // wide enough for the longest name (estimated, as the select box does: the menu is placed before it is drawn), with the
            // picture (or tick) before it and, in the liquid look, the tick column
            let longest = items.iter().map(|i| if let Item::Action { label, .. } = i { label.chars().count() } else { 0 }).max().unwrap_or(0) as f32;
            let width = (longest * 7.6 + 110.).min(560.);
            fluent_menu::show_wide(Menu { quick: Vec::new(), items }, point(if crate::rtl::mirrored() { b.right() } else { b.left() }, b.bottom() + px(4.)), width, window, cx);
        })
        .into_any_element()
}

/// A switch of a DirectLook setting (its own file, `directlook.toml`; DirectLook is told when it changes).
fn lsw(id: &'static str, p: &Palette, on: bool, set: fn(&mut LookSettings, bool)) -> AnyElement {
    switch(id, p, on, move |_, cx| look_update(cx, |s| set(s, !on)))
}

fn look_update(cx: &mut App, f: impl FnOnce(&mut LookSettings)) {
    crate::look::config::update(cx, f);
    crate::look::ipc::send(crate::look::ipc::Msg::Reload, false);
}

fn ldropdown<T: Copy + PartialEq + 'static>(id: &'static str, p: &Palette, current: T, options: Vec<(T, String)>, set: fn(&mut LookSettings, T)) -> AnyElement {
    let label = options.iter().find(|(v, _)| *v == current).map(|(_, l)| l.clone()).unwrap_or_default();
    select_box(id, p, label, move |_| {
        options.iter().map(|(v, l)| {
            let v = *v;
            Choice::new(l.clone(), v == current, move |_, cx| look_update(cx, |s| set(s, v)))
        }).collect()
    })
}

/// The settings of DirectLook (Quick Look, a separate program).
fn look(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    #[cfg(windows)]
    use crate::settings::LookBackdrop;
    use crate::settings::LookImageTheme;
    // DirectLook may write it too: the page reads the file each time it opens
    let l = LookSettings::load();
    let enabled = s.directlook_enabled;
    let mut v = vec![card(
        p,
        L::Eye,
        t!("Use DirectLook"),
        Some(t!("Preview with Space. Runs as a separate program: it doesn't slow rustyfiles down, and if one closes the other is unaffected.")),
        switch("dl-enabled", p, enabled, move |_, cx| {
            settings::update(cx, |s| s.directlook_enabled = !enabled);
            if enabled {
                crate::look::ipc::send(crate::look::ipc::Msg::Quit, false);
            } else {
                crate::look::ipc::send(crate::look::ipc::Msg::Wake, true);
            }
        }),
    )];
    // QuickLook instead (asked on Discord): shown with DirectLook off too, as that is how it is meant to be used
    // (a Windows program, and the other rows with `cfg(windows)` below do nothing on Linux: they are left out there)
    #[cfg(windows)]
    let ql = s.space_quicklook;
    #[cfg(windows)]
    v.push(card(
        p,
        L::ScanEye,
        t!("Space opens QuickLook"),
        Some(if crate::quicklook::installed() {
            t!("Files go to QuickLook, and an open preview follows the selection. You can turn DirectLook off above.")
        } else {
            t!("QuickLook is not installed: get it from the Microsoft Store or GitHub (QL-Win/QuickLook).")
        }),
        switch("space-ql", p, ql, move |_, cx| settings::update(cx, |s| s.space_quicklook = !ql)),
    ));
    if !enabled {
        return v;
    }
    // Opening a picture with a double click: the system's photo viewer was opening instead, and the arrows of the preview window
    // are how a folder of pictures gets flipped through (asked for)
    let po = s.look_pictures_open;
    v.push(card(
        p,
        L::Image,
        t!("Open pictures in DirectLook"),
        Some(t!(
            "A double click or Enter on a picture shows it in the preview window instead of the system's photo viewer; its arrows then step through the folder."
        )),
        switch("dl-pictures-open", p, po, move |_, cx| settings::update(cx, |s| s.look_pictures_open = !po)),
    ));
    #[cfg(windows)]
    v.push(card(
        p,
        L::Monitor,
        t!("Preview with Space in Explorer and on the desktop too"),
        Some(t!("DirectLook keeps running in the background and opens when Windows starts (icon in the notification area), even while rustyfiles is closed")),
        switch("look-wide", p, l.look_system_wide, {
            let on = l.look_system_wide;
            move |_, cx| {
                look_update(cx, |s| s.look_system_wide = !on);
                if let Some(exe) = crate::look::ipc::exe() {
                    if let Err(e) = rf_win::dialogs::set_start_with_windows_as("DirectLook", &exe, &["--background"], !on) {
                        log::warn!("DirectLook start with Windows: {e}");
                    }
                }
                crate::look::ipc::send(crate::look::ipc::Msg::Wake, true);
            }
        }),
    ));
    #[cfg(windows)]
    if l.look_system_wide && !l.look_ignore_quicklook && crate::look::system::quicklook_running() {
        v.push(card(
            p,
            L::TriangleAlert,
            t!("QuickLook is running"),
            Some(t!("The system-wide shortcut was not started so that two apps don't listen for the same key")),
            button("look-force", p, t!("Turn on anyway"), |window, cx| {
                look_update(cx, |s| s.look_ignore_quicklook = true);
                window.refresh();
            }),
        ));
    }
    let _ = cx;
    v.extend([
        section(p, t!("Window")),
        #[cfg(windows)]
        card(
            p,
            L::Layers,
            t!("Background"),
            None,
            ldropdown(
                "look-backdrop",
                p,
                l.look_backdrop,
                vec![
                    (LookBackdrop::Mica, "Mica".into()),
                    (LookBackdrop::Acrylic, "Acrylic".into()),
                    (LookBackdrop::Tabbed, t!("Mica (tabbed)").into()),
                    (LookBackdrop::None, t!("Solid color").into()),
                ],
                |s, v| s.look_backdrop = v,
            ),
        ),
        #[cfg(windows)]
        card(p, L::PictureInPicture, t!("Always on top"), None, lsw("look-top", p, l.look_topmost, |s, v| s.look_topmost = v)),
        #[cfg(windows)]
        card(p, L::PanelBottom, t!("Show in the taskbar"), None, lsw("look-taskbar", p, l.look_show_in_taskbar, |s, v| s.look_show_in_taskbar = v)),
        #[cfg(windows)]
        card(
            p,
            L::AppWindow,
            t!("DirectLook icon in the notification area"),
            Some(t!("Not shown while rustyfiles runs in the background: then rustyfiles' icon is the only one")),
            lsw("look-tray", p, l.look_tray_icon, |s, v| s.look_tray_icon = v),
        ),
        card(p, L::MousePointerClick, t!("Focus the window when it opens"), Some(t!("When off, the keyboard stays in Explorer: arrow keys move between files")), lsw("look-focus", p, l.look_focus_on_open, |s, v| s.look_focus_on_open = v)),
        card(p, L::CircleX, t!("Close when another window is activated"), Some(t!("Pinned windows stay open")), lsw("look-lostfocus", p, l.look_close_on_lost_focus, |s, v| s.look_close_on_lost_focus = v)),
        card(p, L::Zap, t!("Transition animation"), None, lsw("look-transition", p, l.look_transition, |s, v| s.look_transition = v)),
        card(p, L::RefreshCw, t!("Reload button"), None, lsw("look-reload", p, l.look_show_reload, |s, v| s.look_show_reload = v)),
        card(p, L::FolderSync, t!("Reload when the file changes"), None, lsw("look-autoreload", p, l.look_auto_reload, |s, v| s.look_auto_reload = v)),
    ]);
    part_at(v.len(), Sub::LookContent);
    v.extend([
        section(p, t!("Contains")),
        card(
            p,
            L::Image,
            t!("Image background"),
            None,
            ldropdown(
                "look-imgtheme",
                p,
                l.look_image_theme,
                vec![(LookImageTheme::Dark, t!("Dark").into()), (LookImageTheme::Light, t!("On").into())],
                |s, v| s.look_image_theme = v,
            ),
        ),
        card(p, L::RotateCw, t!("Loop videos"), None, lsw("look-loop", p, l.look_loop, |s, v| s.look_loop = v)),
        card(p, L::List, t!("Line numbers in text"), Some(t!("Alt+L in the preview")), lsw("look-lines", p, l.look_text_line_numbers, |s, v| s.look_text_line_numbers = v)),
        card(p, L::TextAlignJustify, t!("Word wrap in text"), Some(t!("Alt+Z in the preview")), lsw("look-wrap", p, l.look_text_wrap, |s, v| s.look_text_wrap = v)),
    ]);
    // text font and size
    let font_label = if l.look_text_font.is_empty() { t!("Default").to_string() } else { l.look_text_font.clone() };
    let cur_font = l.look_text_font.clone();
    v.push(card(
        p,
        L::Type,
        t!("Text font"),
        None,
        select_box("look-font", p, font_label, move |cx| {
            std::iter::once(String::new())
                .chain(font_choices(cx))
                .map(|f| {
                    let label = if f.is_empty() { t!("Default").to_string() } else { f.clone() };
                    let sel = f == cur_font;
                    Choice::new(label, sel, move |_, cx| {
                        let f = f.clone();
                        look_update(cx, |s| s.look_text_font = f)
                    })
                })
                .collect()
        }),
    ));
    let cur_size = l.look_text_font_size.round() as u32;
    v.push(card(
        p,
        L::ALargeSmall,
        t!("Text size #2"),
        None,
        select_box("look-font-size", p, format!("{cur_size} px"), move |_| {
            [11u32, 12, 13, 14, 15, 16, 18, 20, 24]
                .into_iter()
                .map(|n| Choice::new(format!("{n} px"), n == cur_size, move |_, cx| look_update(cx, |s| s.look_text_font_size = n as f32)))
                .collect()
        }),
    ));
    // which file types DirectLook previews
    part_at(v.len(), Sub::LookTypes);
    v.push(card(
        p,
        L::ListFilter,
        t!("Files to preview"),
        None,
        ldropdown(
            "look-ext-mode",
            p,
            l.look_ext_allow_mode,
            vec![(false, t!("All except those listed").to_string()), (true, t!("Only those listed").to_string())],
            |s, v| s.look_ext_allow_mode = v,
        ),
    ));
    let allow = l.look_ext_allow_mode;
    let list = if allow { l.look_ext_allowlist.clone() } else { l.look_ext_blocklist.clone() };
    let shown = if list.trim().is_empty() { "—".to_string() } else { list.clone() };
    v.push(card(
        p,
        L::CircleSlash,
        if allow { t!("Extensions to preview") } else { t!("Extensions not to preview") },
        Some(&shown),
        button("look-ext-edit", p, t!("Edit…"), move |window, cx| {
            let ok = crate::prompt::Button::new(t!("Save"), crate::prompt::Kind::Primary, move |text, _, cx| {
                let text = normalize_exts(&text.unwrap_or_default());
                look_update(cx, |s| if allow { s.look_ext_allowlist = text } else { s.look_ext_blocklist = text });
                Ok(())
            });
            crate::prompt::show(
                if allow { t!("Extensions to preview") } else { t!("Extensions not to preview") },
                Some(t!("Separate with semicolons, for example: .iso; .insv; .psd").to_string()),
                Some((list.clone(), ".iso; .insv".to_string())),
                vec![ok, crate::prompt::Button::cancel()],
                window,
                cx,
            );
        }),
    ));
    v
}

/// "iso, .PSD ;; insv" → ".iso;.psd;.insv": dots added, lowercase, no duplicates.
fn normalize_exts(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for part in text.split([';', ',', ' ']) {
        let p = part.trim().trim_start_matches('*').to_lowercase();
        if p.is_empty() || p == "." {
            continue;
        }
        let e = if p.starts_with('.') { p } else { format!(".{p}") };
        if !out.contains(&e) {
            out.push(e);
        }
    }
    out.join(";")
}

#[cfg(test)]
mod ext_tests {
    /// A description is shown as written: a path's backslashes, a list-like start and an asterisk are not read as Markdown.
    #[test]
    fn a_description_stays_as_written() {
        assert_eq!(super::md_literal(r"C:\Users\x"), r"C:\\Users\\x");
        assert_eq!(super::md_literal("1. a *b*"), r"1\. a \*b\*");
        assert_eq!(super::md_literal("one\ntwo"), "one\\\ntwo");
    }

    /// The Dock's "Dock settings" opened DirectLook's page while rustyfiles ran: the page's name has to reach the running copy.
    #[test]
    fn a_settings_page_is_known_by_its_argument() {
        assert_eq!(super::page_from_arg("dock"), super::Page::Dock);
        assert_eq!(super::page_from_arg("addons"), super::Page::Addons);
        assert_eq!(super::page_from_arg(""), super::Page::Look);
    }

    #[test]
    fn extension_lists_are_normalized() {
        assert_eq!(super::normalize_exts("iso, .PSD ;; insv *.Mkv .iso"), ".iso;.psd;.insv;.mkv");
        assert_eq!(super::normalize_exts("  "), "");
    }
}

fn advanced(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    let start_on = rf_win::dialogs::starts_with_windows();
    #[cfg(windows)]
    let load = hybrid::load_snapshot();
    #[cfg(windows)]
    let pct = |v: Option<f32>| v.map(crate::i18n::pct).unwrap_or_else(|| "—".into());
    #[cfg(windows)]
    let live = format!(
        "{} {} · {} {} · {} {} · {} {:.1} ms · {} {}",
        t!("Now:"),
        hybrid::current_backend_label(),
        t!("GPU load"),
        pct(load.gpu_percent),
        t!("CPU load"),
        pct(load.cpu_percent),
        t!("last frame"),
        load.last_frame_ms,
        hybrid::switch_count(),
        t!("switches")
    );
    // (what these say is registered with Windows: their rows are left out on Linux)
    #[cfg(windows)]
    let dfm_on = crate::DEFAULT_FM.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(windows)]
    let dialogs_on = crate::FILE_DIALOGS.load(std::sync::atomic::Ordering::Relaxed);
    // (only looks: the copy is made when the switch is turned on)
    #[cfg(windows)]
    let has_dll = std::env::current_exe().is_ok_and(|e| e.with_file_name(rf_win::dialog_reg::DLL_NAME).exists());
    // while rustyfiles is the default file manager: archives can be given to it too (only the
    // user can pick the default app, in Windows' own page)
    note_as(Sub::FilesArchives);
    #[cfg(windows)]
    let archives = dfm_on.then(|| {
        card(
            p,
            L::FileArchive,
            t!("Open archives with rustyfiles"),
            Some(t!("The default app for zip, 7z, rar and tar is chosen in Windows. Make rustyfiles the default on the page that opens.")),
            button("dfm-arch", p, t!("Default apps"), |_, _| {
                let page = format!("ms-settings:defaultapps?registeredAppUser={}", rf_win::default_fm::APP_NAME);
                if let Err(e) = rf_win::shell::open(std::path::Path::new(&page)) {
                    log::warn!("default apps page: {e:#}");
                }
            }),
        )
    });
    let mut out: Vec<AnyElement> = Vec::new();
    part_at(out.len(), Sub::GeneralBackup);
    out.extend(vec![
        link_row(p, "export", L::Upload, t!("Export settings"), None, |window, cx| pick_into(window, cx, t!("Export settings"), PickTarget::Export)),
        link_row(p, "import", L::Download, t!("Import settings"), None, |window, cx| pick_into(window, cx, t!("Import settings"), PickTarget::Import)),
        // (in the text editor chosen under Developer tools, as Edit (F4) does: it was always Notepad, issue 1138)
        link_row(p, "edit-file", L::FilePen, t!("Edit settings file"), Some(t!("settings.toml opens in a text editor")), |_, cx| {
            if let Some(path) = settings::path() {
                crate::workspace::edit_in_text_editor(vec![path], cx.global::<Settings>().text_editor_path.clone());
            }
        }),
    ]);
    part_at(out.len(), Sub::GeneralStartup);
    out.extend(vec![
        card(
            p,
            L::Power,
            // (what starts it on Linux is the user's sign-in to the desktop)
            if cfg!(windows) { t!("Open rustyfiles when Windows starts") } else { t!("Open rustyfiles when you sign in") },
            None,
            switch("start-win", p, start_on, move |window, _| {
                if let Ok(exe) = std::env::current_exe().map(|e| rf_win::package::launch_path(&e)) {
                    if let Err(e) = rf_win::dialogs::set_start_with_windows(&exe, !start_on) {
                        log::warn!("start with Windows: {e}");
                    }
                }
                window.refresh();
            }),
        ),
    ]);
    // (both need the notification area's icon, which Linux does not have yet: rf-linux's `tray`)
    if cfg!(windows) {
        out.push(card(
            p,
            L::PanelBottom,
            t!("Keep running in the background when the window is closed"),
            Some(t!("An icon stays in the notification area; new windows open instantly")),
            sw("background", p, s.run_in_background, |s, v| s.run_in_background = v),
        ));
    }
    part_at(out.len(), Sub::GeneralOps);
    if cfg!(windows) {
        out.push(card(
            p,
            L::Bell,
            t!("Notify when long operations finish"),
            Some(t!("When copying, moving or compressing took over 10 seconds and rustyfiles isn't in front")),
            sw("notify-ops", p, s.notify_long_ops, |s, v| s.notify_long_ops = v),
        ));
    }
    out.extend(vec![
        card(
            p,
            L::Volume2,
            t!("Play a sound when long operations finish"),
            Some(if cfg!(windows) { t!("When a copy, move or compression that took longer than 10 seconds finishes, Windows' sound plays; the error sound if it failed") } else { t!("When a copy, move or compression that took longer than 10 seconds finishes, the desktop's notification sound plays; the error sound if it failed") }),
            sw("sound-ops", p, s.sound_long_ops, |s, v| s.sound_long_ops = v),
        ),
        card(
            p,
            L::ListChecks,
            t!("Transfer progress"),
            Some(t!("Where the progress of a running copy, move or delete is shown. The ring on the Status Center button works in every case.")),
            dropdown(
                "transfer-progress",
                p,
                s.transfer_progress,
                vec![
                    (crate::settings::TransferProgress::StatusBar, t!("Status bar").into()),
                    (crate::settings::TransferProgress::FloatingCard, t!("Floating card").into()),
                    (crate::settings::TransferProgress::StatusCenter, t!("Status Center only").into()),
                ],
                |s, v| s.transfer_progress = v,
            ),
        ),
        // discussion 700
        card(
            p,
            L::Eraser,
            t!("Clear finished operations"),
            Some(t!("Finished operations leave the Status Center by themselves after this long")),
            dropdown(
                "status-clear",
                p,
                s.status_clear_hours,
                vec![(0, t!("Never #2").into()), (1, t!("After 1 hour").into()), (24, t!("After 1 day").into()), (168, t!("After 1 week").into())],
                |s, v| s.status_clear_hours = v,
            ),
        ),
    ]);
    part_at(out.len(), Sub::FilesCopy);
    #[cfg(windows)]
    out.extend(vec![
        card(
            p,
            L::Zap,
            t!("Fast file operations"),
            Some(t!("Copying, moving to another drive and permanent deletion use our own parallel engine. When off, Windows' engine does everything.")),
            sw("fast-ops", p, s.fast_file_ops, |s, v| s.fast_file_ops = v),
        ),
    ]);
    if cfg!(windows) {
        out.push(disk_kinds(p, s, cx));
    }
    part_at(out.len(), Sub::FilesDelete);
    #[cfg(windows)]
    out.extend(vec![
        card(
            p,
            L::Trash,
            t!("Fast Recycle Bin"),
            Some(t!("On NTFS drives, deleted items go to the Recycle Bin in one step (20,000 files in under a second). When off, Windows' engine does it.")),
            sw("fast-recycle", p, s.fast_recycle, |s, v| s.fast_recycle = v),
        ),
    ]);
    part_at(out.len(), Sub::FilesCopy);
    #[cfg(windows)]
    out.extend(vec![
        card(
            p,
            L::SquareTerminal,
            t!("Leave no download mark when copying into WSL"),
            Some(t!("In WSL, Windows writes a separate \"Zone.Identifier\" file beside a file downloaded from the internet. When on, copying deletes it.")),
            sw("wsl-zone", p, s.wsl_drop_zone, |s, v| s.wsl_drop_zone = v),
        ),
    ]);
    out.extend(vec![
        card(
            p,
            L::ShieldCheck,
            t!("Verify copies"),
            Some(t!("Each file is compared with its source after copying. Full verification reads the copy back from the disk and takes longer.")),
            dropdown(
                "copy-verify",
                p,
                s.copy_verify,
                vec![
                    (crate::settings::CopyVerify::Off, t!("Off").into()),
                    (crate::settings::CopyVerify::Quick, t!("Quick: size and date").into()),
                    (crate::settings::CopyVerify::Full, t!("Full: content").into()),
                ],
                |s, v| s.copy_verify = v,
            ),
        ),
        card(
            p,
            L::Gauge,
            t!("Copy speed limit"),
            Some(t!("So copies to a network share or a USB stick don't choke the connection.")),
            dropdown(
                "copy-limit",
                p,
                s.copy_speed_limit,
                std::iter::once((0, t!("Unlimited").to_string())).chain([5u32, 10, 25, 50, 100, 250].into_iter().map(|m| (m, format!("{m} MB/s")))).collect(),
                |s, v| s.copy_speed_limit = v,
            ),
        ),
    ]);
    part_at(out.len(), Sub::Performance);
    out.extend(vec![
        card(
            p,
            L::Activity,
            t!("Performance info in the status bar"),
            Some(t!("Folder listing time and renderer (GPU / CPU)")),
            sw("perf-info", p, s.show_perf_info, |s, v| s.show_perf_info = v),
        ),
    ]);
    // (Linux has one renderer, which is not switched: no row)
    #[cfg(windows)]
    out.push(
        shell(p)
            .child(card_body(
                p,
                L::Activity,
                t!("Rendering mode").into(),
                Some(t!("Automatic: the graphics card is checked at start and, if it works, the interface is drawn on the GPU. While the GPU is busy (games, rendering) it moves to the CPU and back when the GPU is free. You won't notice the switch.").into()),
                Some(dropdown(
                    "renderer",
                    p,
                    s.renderer,
                    vec![(RendererPref::Auto, t!("Automatic").into()), (RendererPref::Gpu, "GPU".into()), (RendererPref::Cpu, "CPU".into())],
                    |s, v| s.renderer = v,
                )),
            ))
            .child(div().pl(px(56.)).pr_4().pb_3().text_xs().text_color(p.text_tertiary).child(live))
            .into_any_element(),
    );
    part_at(out.len(), Sub::Integration);
    #[cfg(windows)]
    out.extend(vec![
        card(
            p,
            L::AppWindow,
            t!("Set as default file manager"),
            Some(t!("Folders, Win+E and File Explorer itself (also when started from search or its shortcut) open in rustyfiles. Applies to this user only and can be reverted at any time.")),
            switch("dfm", p, dfm_on, move |window, _| {
                let exe = std::env::current_exe().map(|e| rf_win::package::launch_path(&e).display().to_string()).unwrap_or_default();
                std::thread::spawn(move || {
                    let classes = rf_win::default_fm::CLASSES;
                    let r = if dfm_on { rf_win::default_fm::disable(classes) } else { rf_win::default_fm::enable(&exe, classes) };
                    if let Err(e) = r {
                        log::warn!("default file manager: {e:#}");
                    }
                    crate::DEFAULT_FM.store(rf_win::default_fm::is_enabled(classes), std::sync::atomic::Ordering::Relaxed);
                });
                window.refresh();
            }),
        ),
        card(
            p,
            L::ExternalLink,
            t!("Folder windows opened in File Explorer"),
            Some(t!("A new File Explorer window that shows a folder on disk is closed and the same place opens in rustyfiles, whoever opened it (a program or you). Places that are not on disk, such as This PC and Control Panel, stay in File Explorer. Works while rustyfiles is running.")),
            sw("catch-explorer", p, s.catch_explorer_windows, |s, v| s.catch_explorer_windows = v),
        ),
    ]);
    // The one switch for the jobs that need administrator rights (off by default; crate::admin_helper): Windows asks once when it is
    // turned on, and again when it is turned off (the helper and its task are removed then). Shown once a feature uses it
    // (`admin_helper::OFFERED`), or in a debug build, or when it is on already.
    part_at(out.len(), Sub::Admin);
    // (none on Linux, debug build or not: there is no helper there)
    if cfg!(windows) && (crate::admin_helper::OFFERED || cfg!(debug_assertions) || crate::admin_helper::ON.load(std::sync::atomic::Ordering::Relaxed)) {
        let on = crate::admin_helper::ON.load(std::sync::atomic::Ordering::Relaxed);
        let busy = crate::admin_helper::busy();
        let mut row = div().child(card(
            p,
            L::ShieldCheck,
            t!("Features that need administrator rights"),
            Some(t!("Turning it on asks Windows for administrator rights once; from then on the features that need them work without asking. Off, rustyfiles never asks for administrator rights. Turning it off undoes everything it did.")),
            switch("admin-helper", p, on, move |window, cx| {
                if !crate::admin_helper::busy() {
                    crate::admin_helper::toggle(!on, cx);
                }
                window.refresh();
            }),
        ));
        // what the switch does today (one line more for each feature that starts using the helper)
        row = row.child(
            div().pl(px(56.)).pr_4().pb_2().text_xs().text_color(p.text_tertiary).child(t!("For now: on hard disks (HDD), Disk usage reads the drive's file table, which is much faster than walking every folder.")),
        );
        let note = if busy { Some(t!("Waiting for Windows' permission window…").into()) } else { crate::admin_helper::note() };
        if let Some(n) = note {
            row = row.child(div().pl(px(56.)).pr_4().pb_3().text_xs().text_color(p.text_tertiary).child(n));
        }
        out.push(row.into_any_element());
    }
    // rustyfiles as the Windows shell from the next sign-in (experimental): the per-user Winlogon Shell value names the guard, which
    // gives Explorer back on its own when the shell cannot run (rf_win::shell_switch). Only an installed copy has the guard.
    part_at(out.len(), Sub::Integration);
    // (not in the Store edition: Winlogon would have to start the guard from the package's folder, which changes with every Store
    // update, and a sign-in whose shell is gone falls back to Explorer only through that same guard)
    #[cfg(windows)]
    if let Some(guard) = std::env::current_exe().ok().and_then(|e| rf_win::shell_switch::guard_next_to(&e)).filter(|_| !rf_win::package::is_packaged()) {
        let on = rf_win::shell_switch::is_on(&guard);
        out.push(card(
            p,
            L::Monitor,
            t!("rustyfiles as the Windows shell (experimental)"),
            Some(t!("From the next sign-in, rustyfiles' desktop, dock and Start open instead of Explorer. Turn it off and sign in again to get Explorer back. If something goes wrong, or Shift is held while signing in, Explorer opens by itself.")),
            switch("shell-switch", p, on, move |window, cx| {
                let guard = guard.clone();
                if on {
                    if let Err(e) = rf_win::shell_switch::set(&guard, false) {
                        log::warn!("shell switch off: {e}");
                    }
                    window.refresh();
                    return;
                }
                // turning it on is asked once more: it changes what Windows starts at the next sign-in
                let rx = crate::prompt::pick_rich(
                    t!("Make rustyfiles the Windows shell?"),
                    t!("At the next sign-in Explorer does not start; the desktop, taskbar and Start come from rustyfiles. Experimental: some parts of Windows (notifications, starting some apps) may be missing. To go back, turn this switch off and sign in again; holding Shift while signing in also opens Explorer that once.").to_string(),
                    None,
                    vec![(t!("Yes, turn it on").into(), crate::prompt::Kind::Primary), (t!("Cancel").into(), crate::prompt::Kind::Normal)],
                    window,
                    cx,
                );
                cx.spawn(async move |cx| {
                    if rx.await == Ok(0) {
                        if let Err(e) = rf_win::shell_switch::set(&guard, true) {
                            log::warn!("shell switch on: {e}");
                        }
                        cx.update(|cx| {
                            // the Dock is the shell then: its switch goes on with this one (issue 1085)
                            crate::dock_page::switch_on_for_shell(cx);
                            cx.refresh_windows()
                        });
                    }
                })
                .detach();
            }),
        ));
    }
    // another program is the folder handler for this user (Discord, 2026-11-29: File Pilot's leftover entry, its program gone, made
    // every folder answer "Application not found", and it also wins over the switch above): said, with a way to take its place
    #[cfg(windows)]
    if let Some(other) = rf_win::default_fm::other_folder_handler(rf_win::default_fm::CLASSES) {
        let who = other.program.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| other.command.clone());
        let mut text = t!("{program} is registered as the program that opens folders: Windows opens them with it, and rustyfiles' default file manager setting has no effect.").replace("{program}", &who);
        if !other.program_exists {
            text.push(' ');
            text.push_str(t!("That program can't be found anymore, so folders may not open at all (\"Application not found\")."));
        }
        let take = button("dfm-take-over", p, t!("Use rustyfiles anyway"), |window, _| {
            let exe = std::env::current_exe().map(|e| rf_win::package::launch_path(&e).display().to_string()).unwrap_or_default();
            std::thread::spawn(move || {
                let classes = rf_win::default_fm::CLASSES;
                // (its values are kept and put back when the default file manager is turned off)
                let r = rf_win::default_fm::enable(&exe, classes).and_then(|_| rf_win::default_fm::take_over_folders(&exe, classes));
                if let Err(e) = r {
                    log::warn!("default file manager, taking over: {e:#}");
                }
                crate::DEFAULT_FM.store(rf_win::default_fm::is_enabled(classes), std::sync::atomic::Ordering::Relaxed);
            });
            window.refresh();
        });
        out.push(card(p, L::TriangleAlert, t!("Another program opens folders"), Some(&text), take));
    }
    part_at(out.len(), Sub::FilesArchives);
    #[cfg(windows)]
    out.extend(archives);
    part_at(out.len(), Sub::Integration);
    // other apps' Open / Save / folder dialogs show rustyfiles (needs rusty_explorer_dialog.dll)
    #[cfg(windows)]
    out.push(card(
        p,
        L::FolderOpen,
        t!("rustyfiles in Open / Save dialogs"),
        Some(if has_dll {
            t!("Apps' open, save and select-folder dialogs open in rustyfiles. Apps that add their own options to the dialog keep Windows' one. Apps already running pick it up once restarted.")
        } else {
            t!("rustyfiles_dialog.dll is missing: install rustyfiles with the install script.")
        }),
        switch("dlg", p, dialogs_on, move |window, _| {
            if !has_dll && !dialogs_on {
                return;
            }
            std::thread::spawn(move || {
                let classes = rf_win::dialog_reg::CLASSES;
                let r = if dialogs_on { rf_win::dialog_reg::disable(classes) } else { crate::dialog_registration(crate::DialogReg::Enable).map(|_| ()) };
                if let Err(e) = r {
                    log::warn!("file dialogs: {e:#}");
                }
                crate::FILE_DIALOGS.store(rf_win::dialog_reg::is_enabled(classes), std::sync::atomic::Ordering::Relaxed);
            });
            window.refresh();
        }),
    ));
    #[cfg(windows)]
    out.push(card(
        p,
        L::Sparkles,
        t!("HyperGlass in the Open / Save window too"),
        Some(t!("Off, the window is matte: the program behind it does not show through and the text stays easy to read. On, it uses the main window's material.")),
        sw("picker-glass", p, s.picker_see_through, |s, v| s.picker_see_through = v),
    ));
    // (issue 473: a dialog kept its sidebar open only after its edge had been dragged wide, which nobody would guess)
    #[cfg(windows)]
    out.push(card(
        p,
        crate::rtl::facing(L::PanelLeft),
        t!("Sidebar open in the Open / Save window"),
        Some(t!("Off, the sidebar is a strip of icons that opens while the pointer is over it. Dragging its edge in a dialog changes this too.")),
        sw("picker-sidebar", p, !s.picker_sidebar_rail, |s, v| s.picker_sidebar_rail = !v),
    ));
    // the folders some apps' Open / Save windows always start in (set with the pin button of the dialog)
    for (i, (app, dir)) in s.dialog_folders.iter().enumerate() {
        let key = app.clone();
        out.push(card(
            p,
            L::Pin,
            app.trim_end_matches(".exe"),
            Some(&format!("{} {dir}", t!("Its Open / Save window always opens in:"))),
            button(("dlg-folder", i), p, t!("Remove"), move |_, cx| {
                let key = key.clone();
                crate::settings::update(cx, move |s| {
                    s.dialog_folders.remove(&key);
                });
            }),
        ));
    }
    // the apps whose Open / Save windows stay Windows' own (added with the dialog's own button, issue 371), in a card of their own
    // that opens: one card per program made the page long (the reporter: "a sub-section ... to keep the menu clean"). A program can
    // be added here too: one whose dialog fails to come up can't be added from the dialog (issue 371: FreeCAD).
    #[cfg(windows)]
    {
        let apps = s.dialog_windows_apps.clone();
        let pp = *p;
        let add = button("dlg-windows-add", p, t!("Add program…"), |_, cx| {
            // (on the shell thread, never inside the click: see the index's "Klasör ekle…")
            let (tx, rx) = futures::channel::oneshot::channel::<Option<std::path::PathBuf>>();
            let title = t!("Program that gets Windows' own Open / Save window").to_string();
            let label = t!("Programs").to_string();
            rf_win::sta::run(move |owner| {
                let _ = tx.send(rf_win::dialogs::pick(owner, &title, rf_win::dialogs::Pick::File { filters: &[(&label, "*.exe")] }));
            });
            cx.spawn(async move |cx| {
                let Ok(Some(exe)) = rx.await else { return };
                let Some(key) = exe.file_name().map(|n| n.to_string_lossy().trim().to_lowercase()).filter(|k| !k.is_empty()) else { return };
                cx.update(|cx| {
                    settings::update(cx, move |s| {
                        if !s.dialog_windows_apps.contains(&key) {
                            s.dialog_windows_apps.push(key);
                            s.dialog_windows_apps.sort();
                        }
                    })
                });
            })
            .detach();
        });
        out.push(expander(
            "dlg-windows-apps",
            p,
            L::AppWindow,
            t!("Programs that get Windows' own Open / Save window"),
            None,
            Some(add),
            move || {
                apps.iter()
                    .enumerate()
                    .map(|(i, app)| {
                        let key = app.clone();
                        sub(
                            &pp,
                            app.trim_end_matches(".exe"),
                            Some(t!("This program gets Windows' own Open / Save window.")),
                            button(("dlg-windows", i), &pp, t!("Remove"), move |_, cx| {
                                let key = key.clone();
                                crate::settings::update(cx, move |s| s.dialog_windows_apps.retain(|a| *a != key));
                            }),
                        )
                    })
                    .collect()
            },
            cx,
        ));
    }
    part_at(out.len(), Sub::ContextMenu);
    out.extend([
        card(
            p,
            L::FolderTree,
            t!("Show the flatten option"),
            Some(t!("Moves the files from all subfolders into a single level. Ctrl+Z undoes it.")),
            sw("flatten", p, s.show_flatten, |s, v| s.show_flatten = v),
        ),
        // issue 690: for the user's own scripts and launchers, read-only, off by default
    ]);
    part_at(out.len(), Sub::Developer);
    #[cfg(windows)]
    out.extend([
        card(
            p,
            L::SquareTerminal,
            t!("Let scripts read the open folders"),
            Some(t!("\"rustyfiles --state\" prints the open windows, their tabs' folders and the selection as JSON. Only programs of this Windows user can read it, and nothing can be changed through it.")),
            sw("state-api", p, s.state_api, |s, v| s.state_api = v),
        ),
    ]);
    part_at(out.len(), Sub::Diagnostics);
    out.extend([
        card(
            p,
            L::ScrollText,
            t!("Log file"),
            Some(t!("Warnings and errors are written to rustyfiles.log (1 MB at most; a full one becomes .old). It can be attached when reporting a problem.")),
            button("log-open", p, t!("Show in folder"), |_, cx| {
                if let Some(path) = crate::logfile::path() {
                    // (after this window's own update: a window cannot be given a tab while it handles the click, and a second
                    // window was made instead: see `workspace::show_in_folder_from`)
                    cx.defer(move |cx| crate::workspace::route_ipc(format!("{}{}", crate::workspace::SELECT_TAB_PREFIX, path.display()), cx));
                }
            }),
        ),
    ]);
    // the thumbnail cache's limit and a clear button (thumb_cache.rs)
    out.push(section(p, t!("Cache")));
    out.extend(crate::thumb_cache::cards(p, s, cx));
    out
}

fn open_url(url: &'static str) {
    std::thread::spawn(move || {
        let _ = rf_win::shell::open(std::path::Path::new(url));
    });
}

/// Update status and the button that fits it (Settings → About).
fn update_card(p: &Palette, s: &Settings) -> AnyElement {
    use crate::installer::State;
    let state = crate::installer::state();
    let text = match &state {
        State::NotInstalled => t!("This copy wasn't installed with the setup: get updates from GitHub.").to_string(),
        State::Store => t!("Microsoft Store updates this copy.").to_string(),
        State::StoreUpdate => t!("A new version is waiting in Microsoft Store.").to_string(),
        State::Idle => t!("Updates come from GitHub.").to_string(),
        State::Checking => t!("Checking…").to_string(),
        State::UpToDate => t!("rustyfiles is up to date.").to_string(),
        State::Available(v) => format!("{} {v}", t!("New version available:")),
        // (the percent sign where the language puts it: issue 1114, "%85" in a language that writes "85%")
        State::Downloading(v, pct) => format!("{} {v} · {}", t!("Downloading:"), crate::i18n::pct(*pct as f32)),
        State::Ready(v) => format!("{} {v}. {}", t!("Downloaded:"), t!("It is applied when you restart.")),
        State::Failed(e) => format!("{} {e}", t!("Could not check:")),
    };
    let control = match state {
        State::NotInstalled => button("upd-web", p, t!("Releases page"), |_, _| open_url(RELEASES_URL)),
        // (the app's own page in the Store, Store ID 9N240DPGLG00: its updates are offered there)
        State::Store => h_flex()
            .gap_2()
            .child(button("upd-check", p, t!("Check for updates"), |window, cx| {
                check_updates_now(cx);
                window.refresh();
            }))
            .child(button("upd-store", p, t!("Open in Microsoft Store"), |_, _| open_url(STORE_PAGE)))
            .into_any_element(),
        State::StoreUpdate => button("upd-store", p, t!("Open in Microsoft Store"), |_, _| open_url(STORE_PAGE)),
        // Looking again stays possible here too: a release that came out after the download is taken instead, so the one restart
        // lands on the newest version (the user, 2026-12-08: "there is no button to check again once a new version was found")
        State::Ready(_) => h_flex()
            .gap_2()
            .child(button("upd-again", p, t!("Check again"), |window, cx| {
                check_updates_now(cx);
                window.refresh();
            }))
            .child(button("upd-restart", p, t!("Restart and update"), |_, _| {
                std::thread::spawn(crate::installer::restart_to_update);
            }))
            .into_any_element(),
        // (found while "Download updates automatically" is off: downloaded only when asked). Looking again stays possible: a newer
        // release may have come out since (discussion 675: the card kept offering 1.0.5 while 1.0.6 was out)
        State::Available(_) => h_flex()
            .gap_2()
            .child(button("upd-again", p, t!("Check again"), |window, cx| {
                check_updates_now(cx);
                window.refresh();
            }))
            .child(button("upd-download", p, t!("Download"), |window, cx| {
                download_update_now(cx);
                window.refresh();
            }))
            .into_any_element(),
        State::Checking | State::Downloading(..) => div().into_any_element(),
        _ => button("upd-check", p, t!("Check for updates"), |window, cx| {
            check_updates_now(cx);
            window.refresh();
        }),
    };
    let _ = s;
    let icon = match state {
        State::Available(_) | State::Downloading(..) => L::Download,
        State::Ready(_) => L::CircleCheck,
        _ => L::RefreshCw,
    };
    // behind the row: a light sweeping while checking, a bar filling while downloading, full when done
    let tint = p.accent;
    let layer = match state {
        // The sweep runs at the display's rate: drawn at the slow redraw's pace it stuttered at about 5 frames a second (user,
        // 2026-12-04). It asks for frames only while the card is on screen.
        State::Checking => Some(
            glow(tint, 0.22)
                .w(relative(0.3))
                .with_animation(
                    "upd-sweep",
                    Animation::new(std::time::Duration::from_millis(1200)).repeat().with_easing(ease_in_out),
                    |el, t| el.left(relative(-0.3 + 1.3 * t)),
                )
                .into_any_element(),
        ),
        State::Downloading(_, pct) => Some(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(relative(pct as f32 / 100.0))
                .overflow_hidden()
                .bg(tint.opacity(0.18))
                .child(
                    // a soft highlight running along the filled part, at the display's rate: it asks for frames only while the card
                    // is on screen (a hidden or closed Settings window draws nothing)
                    glow(tint, 0.2).w(px(120.)).with_animation(
                        "upd-run",
                        Animation::new(std::time::Duration::from_millis(1000)).repeat(),
                        |el, t| el.left(relative(-0.2 + 1.2 * t)),
                    ),
                )
                .into_any_element(),
        ),
        State::Ready(_) => Some(div().absolute().inset_0().bg(tint.opacity(0.14)).into_any_element()),
        _ => None,
    };
    shell(p)
        .relative()
        .overflow_hidden()
        .when(matches!(state, State::Ready(_)), |d| d.border_color(tint.opacity(0.6)))
        .children(layer)
        .child(card_body(p, icon, t!("Updates").into(), Some(text.into()), Some(control)))
        .into_any_element()
}

/// A soft band of light: transparent at both edges, `alpha` in the middle.
fn glow(c: Hsla, alpha: f32) -> Div {
    let half = |from: f32, to: f32| {
        div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(c.opacity(from), 0.), linear_color_stop(c.opacity(to), 1.)))
    };
    div().absolute().top_0().bottom_0().flex().child(half(0., alpha)).child(half(alpha, 0.))
}

/// "Check for updates": runs off the UI thread and redraws while it checks, and downloads what it finds only while "Download
/// updates automatically" is on (off: the card offers a Download button, `installer::check`).
/// The Store edition's page in the Microsoft Store (Store ID from Partner Center): updates are installed there.
pub(crate) const STORE_PAGE: &str = "ms-windows-store://pdp/?ProductId=9N240DPGLG00";

pub(crate) fn check_updates_now(cx: &mut App) {
    // (the channel as it is now: the check itself runs off this thread)
    crate::installer::set_beta_updates(cx.global::<Settings>().takes_betas());
    let download = cx.global::<Settings>().auto_update;
    cx.spawn(async move |cx| {
        let run = cx.background_executor().spawn(async move { crate::installer::check(download) });
        crate::installer::redraw_while_busy(cx).await;
        run.await;
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

/// The card's Download button: the update the check found is downloaded now, off the UI thread.
fn download_update_now(cx: &mut App) {
    cx.spawn(async move |cx| {
        let run = cx.background_executor().spawn(async { crate::installer::download_available() });
        crate::installer::redraw_while_busy(cx).await;
        run.await;
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

/// The About page's "Topluluk" section (the website and the Discord server of the original project). Hidden in this repository's
/// builds: those places are not ours to send this build's users to. The section is kept, to come back with one switch.
const SHOW_COMMUNITY: bool = false;
const SITE_URL: &str = "https://rustyfiles.com";
const DISCORD_URL: &str = "https://discord.gg/K2banZ36zJ";
const RELEASES_URL: &str = "https://github.com/Vatthanachai/rusty-explorer/releases";

/// The About page's top: the logo beside the name (the brand wordmark, as on rustyfiles.com and the speed test card), drawn once per
/// theme at twice its size so it stays sharp up to 200 % scaling.
fn about_wordmark(p: &Palette) -> AnyElement {
    use std::sync::{Arc, Mutex};
    static DRAWN: Mutex<[Option<Arc<gpui_kit::RenderImage>>; 2]> = Mutex::new([None, None]);
    const HEIGHT: f32 = 44.0;
    let ink = if p.dark { crate::brand::WORDMARK_INK } else { "#1b1a1f" };
    let image = {
        let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
        let slot = &mut drawn[p.dark as usize];
        if slot.is_none() {
            *slot = crate::brand::wordmark_image((HEIGHT * 2.0) as u32, ink);
        }
        slot.clone()
    };
    let Some(image) = image else { return div().into_any_element() };
    div()
        .px_1()
        .pt_2()
        .pb_3()
        .child(gpui_kit::img(image).h(px(HEIGHT)).w(px(HEIGHT * crate::brand::wordmark_aspect())))
        .into_any_element()
}

fn about(p: &Palette, cx: &mut App) -> Vec<AnyElement> {
    let ver = crate::installer::version_full();
    let version = format!("{} {}", t!("Version:"), crate::rtl::isolated(&ver));
    let pp = *p;
    let s = cx.global::<Settings>().clone();
    // the Store edition is updated by the Store: the switches for our own updates have nothing to switch there
    let own_updates: Vec<AnyElement> = if !crate::installer::APP_UPDATES_ENABLED || rf_win::package::is_packaged() {
        Vec::new()
    } else {
        vec![
        card(
            p,
            L::Download,
            t!("Download updates automatically"),
            Some(t!("Checked and downloaded in the background; applied at the next start.")),
            sw("auto-upd", p, s.auto_update, |s, v| s.auto_update = v),
        ),
        channel_card(p, &s),
        ]
    };
    let mut v = vec![
        about_wordmark(p),
        card(
            p,
            L::FolderOpen,
            "Rusty Explorer",
            Some(&version),
            button("copy-ver", p, t!("Copy"), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(format!("Rusty Explorer {ver}")))),
        ),
        section(p, "GitHub"),
        link_row(p, "gh-star", L::Star, t!("Star it on GitHub"), Some(t!("If rustyfiles is useful to you, it helps others find it.")), |_, _| open_url(crate::installer::REPO)),
    ];
    if crate::installer::SHOW_DONATE_ROW {
        v.push(link_row(p, "coffee", L::Coffee, t!("Buy a coffee to support me"), Some("buymeacoffee.com/ai1love6"), |_, _| open_url(crate::installer::DONATE)));
    }
    v.push(link_row(p, "gh-notes", L::ScrollText, t!("Release notes"), None, |_, _| open_url(RELEASES_URL)));
    if SHOW_COMMUNITY {
        v.extend([
            section(p, t!("Community")),
            link_row(p, "site", L::Globe, t!("Website"), Some("rustyfiles.com"), |_, _| open_url(SITE_URL)),
            link_row(p, "discord", L::Users, t!("Discord server"), Some(t!("Ask questions, share ideas, hear about new versions.")), |_, _| open_url(DISCORD_URL)),
            div()
                .px_1()
                .text_xs()
                .text_color(p.text_secondary)
                .child(t!("A lightweight file manager written in Rust + GPUI that never freezes."))
                .into_any_element(),
        ]);
    }
    v.extend([
        section(p, t!("Help and support")),
        // in rustyfiles itself: it is a file manager, and the folder opened in File Explorer even with rustyfiles as the default
        // one (issue 1163)
        link_row(p, "open-log", L::FolderOpen, t!("Open log and settings folder"), settings::app_dir().map(|d| d.display().to_string()).as_deref(), |_, cx| {
            if let Some(d) = settings::app_dir() {
                crate::open_main_window_in_front(Some(rf_core::history::Location::Path(d)), cx);
            }
        }),
        section(p, t!("Open source")),
        link_row(
            p,
            "icons8-credit",
            L::Image,
            "Icons8",
            Some("icons8.com"),
            |_, _| open_url("https://icons8.com/icon/Ey9jEx96rxU0/undo"),
        ),
        expander(
            "libs",
            p,
            L::Library,
            t!("Third-party libraries"),
            None,
            None,
            move || {
                [
                    ("GPUI", "Apache-2.0"),
                    ("gpui-kit", "Apache-2.0"),
                    ("Velopack", "MIT"),
                    ("windows-rs", "MIT / Apache-2.0"),
                    ("Lucide icons", "ISC"),
                    ("zip, sevenz-rust2, tar, flate2, zstd", "MIT / Apache-2.0"),
                    ("notify", "CC0 / Artistic-2.0"),
                    ("jiff", "MIT / Unlicense"),
                    ("serde, toml", "MIT / Apache-2.0"),
                ]
                .iter()
                .map(|(n, l)| sub(&pp, n, Some(l), div().into_any_element()))
                .collect()
            },
            cx,
        ),
    ]);
    // (after the update card: the wordmark, the version, the update card)
    if crate::installer::APP_UPDATES_ENABLED {
        v.insert(2, update_card(p, &s));
        v.splice(3..3, own_updates);
    } else if crate::release_check::applies() {
        // (this repository's builds: no updater of their own, so the card only looks for a newer release: `release_check`)
        v.insert(2, release_card(p));
        v.insert(
            3,
            card(
                p,
                L::Download,
                t!("Check for a new version at start"),
                Some(t!("GitHub is asked once, a little after the program starts. Off: it is asked only when you press the button. Nothing is downloaded by itself.")),
                sw("release-at-start", p, s.release_check_at_start, |s, v| s.release_check_at_start = v),
            ),
        );
        v.insert(3, channel_card(p, &s));
    }
    v
}

/// The About page's choice between releases and betas. It shows what this copy does now, also before the user chose.
fn channel_card(p: &Palette, s: &Settings) -> AnyElement {
    let betas = s.takes_betas();
    let text = if betas {
        t!("Beta versions are offered too, before the release: new things arrive early, and so may bugs.")
    } else if crate::installer::is_beta(env!("CARGO_PKG_VERSION")) {
        t!("This copy is a beta version: it stays as it is until a newer release is out. An older release can be installed by hand.")
    } else {
        t!("Only releases are offered, no beta versions.")
    };
    let options = vec![(UpdateChannel::Release, t!("Release").to_string()), (UpdateChannel::Beta, t!("Beta").to_string())];
    let now = if betas { UpdateChannel::Beta } else { UpdateChannel::Release };
    card(p, L::Sparkles, t!("Update channel"), Some(text), dropdown("update-channel", p, now, options, |s, v| s.set_update_channel(v)))
}

/// The About page's update card in the builds without Velopack's updater: what the last look at the releases found, the installer of
/// a newer one downloaded and checked against the SHA-256 the release publishes, and then started or shown (`release_check`).
fn release_card(p: &Palette) -> AnyElement {
    use crate::release_check::{DownloadError, State};
    let state = crate::release_check::state();
    let text = match &state {
        State::Idle => t!("New versions are looked for in this repository's GitHub releases.").to_string(),
        State::Checking => t!("Checking…").to_string(),
        State::UpToDate => t!("rustyfiles is up to date.").to_string(),
        State::Available(r) if r.verifiable() || !crate::release_check::installs() => format!("{} {}", t!("New version available:"), r.version),
        // (nothing to check it against: not downloaded, the page is offered)
        State::Available(r) => format!("{} {}. {}", t!("New version available:"), r.version, t!("This release publishes no signed SHA-256; the installer is not downloaded.")),
        State::Failed(e) => format!("{} {e}", t!("Could not check:")),
        State::Downloading(v, pct) => format!("{} {v} · {}", t!("Downloading:"), crate::i18n::pct(*pct as f32)),
        State::Verified { version, .. } => format!("{} {version}. {}", t!("Downloaded:"), t!("Its SHA-256 matches the one signed with this project's key.")),
        State::DownloadFailed(DownloadError::Mismatch) => t!("The downloaded file's SHA-256 does not match the published one; the file was deleted.").to_string(),
        State::DownloadFailed(DownloadError::NoChecksum) => t!("This release publishes no readable SHA-256; the installer was not downloaded.").to_string(),
        State::DownloadFailed(DownloadError::BadSignature) => t!("The release's SHA-256 is not signed with this project's key; the installer was not downloaded.").to_string(),
        State::DownloadFailed(DownloadError::ChangedSince) => t!("The installer changed after it was verified; it was not started.").to_string(),
        State::DownloadFailed(DownloadError::Other(e)) => format!("{} {e}", t!("Could not download:")),
    };
    let check = |label: &'static str| {
        button("rel-check", p, label, |window, cx| {
            crate::release_check::check_now(cx);
            window.refresh();
        })
    };
    let control = match state {
        State::Checking | State::Downloading(..) => div().into_any_element(),
        State::Available(r) if r.verifiable() => h_flex()
            .gap_2()
            .child(check(t!("Check again")))
            .child(button("rel-get", p, t!("Download and verify"), |window, cx| {
                crate::release_check::download_now(cx);
                window.refresh();
            }))
            .into_any_element(),
        State::Available(r) => {
            let page = r.page.clone();
            h_flex()
                .gap_2()
                .child(check(t!("Check again")))
                .child(button("rel-page", p, t!("Releases page"), move |_, _| {
                    // (in the browser, off this thread)
                    let url = page.clone();
                    std::thread::spawn(move || {
                        let _ = rf_win::shell::open(std::path::Path::new(&url));
                    });
                }))
                .into_any_element()
        }
        State::Verified { .. } => h_flex()
            .gap_2()
            .child(button("rel-show", p, t!("Show in folder"), |_, cx| crate::release_check::show_setup(cx)))
            .child(button("rel-run", p, if cfg!(windows) { t!("Run the installer") } else { t!("Restart with the new version") }, |_, cx| crate::release_check::run_setup(cx)))
            .into_any_element(),
        State::UpToDate | State::Failed(_) | State::DownloadFailed(_) => check(t!("Check again")),
        State::Idle => check(t!("Check for updates")),
    };
    let icon = match crate::release_check::state() {
        State::Verified { .. } => L::CircleCheck,
        State::Available(_) | State::Downloading(..) => L::Download,
        _ => L::RefreshCw,
    };
    // (not the program's name: the version card right above already carries it)
    card(p, icon, t!("Updates"), Some(text.as_str()), control)
}

/// Shows or hides a section of the Home page (`Settings::home_hidden`).
fn show_home_section(s: &mut Settings, key: &str, show: bool) {
    s.home_hidden.retain(|h| h != key);
    if !show {
        s.home_hidden.push(key.to_string());
    }
}

/// Shows or hides a sidebar section (`Settings::sidebar_hidden`).
fn show_section(s: &mut Settings, key: &str, show: bool) {
    s.sidebar_hidden.retain(|h| h != key);
    if !show {
        s.sidebar_hidden.push(key.to_string());
    }
}

enum PickTarget {
    BackgroundImage,
    Ide,
    Export,
    Import,
    Terminal,
    TextEditor,
    Git,
}

/// Runs a Windows file dialog on the shell thread and applies the result.
fn pick_into(_window: &mut Window, cx: &mut App, title: &str, target: PickTarget) {
    let title = title.to_string();
    let (tx, rx) = futures::channel::oneshot::channel::<Option<std::path::PathBuf>>();
    let images = [(t!("Pictures"), "*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif")];
    let exe = [(t!("Programs"), "*.exe;*.cmd;*.bat")];
    let toml = [(t!("Settings file"), "*.toml")];
    let (images, exe, toml) = (
        images.map(|(a, b)| (a.to_string(), b.to_string())),
        exe.map(|(a, b)| (a.to_string(), b.to_string())),
        toml.map(|(a, b)| (a.to_string(), b.to_string())),
    );
    let kind = match target {
        PickTarget::BackgroundImage => 0,
        PickTarget::Ide => 1,
        PickTarget::Export => 2,
        PickTarget::Import => 3,
        PickTarget::Terminal => 4,
        PickTarget::TextEditor => 5,
        PickTarget::Git => 6,
    };
    rf_win::sta::run(move |owner| {
        use rf_win::dialogs::{Pick, pick};
        fn f(v: &[(String, String)]) -> Vec<(&str, &str)> {
            v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
        }
        let r = match kind {
            0 => pick(owner, &title, Pick::File { filters: &f(&images) }),
            1 | 4 | 5 | 6 => pick(owner, &title, Pick::File { filters: &f(&exe) }),
            2 => pick(owner, &title, Pick::Save { filters: &f(&toml), default_name: "rusty-explorer-ayarlar.toml" }),
            _ => pick(owner, &title, Pick::File { filters: &f(&toml) }),
        };
        let _ = tx.send(r);
    });
    cx.spawn(async move |cx| {
        let Ok(Some(path)) = rx.await else { return };
        let _ = cx.update(|cx| match kind {
            0 => settings::update(cx, |s| s.background_image = Some(path)),
            1 => settings::update(cx, |s| s.ide_path = path.display().to_string()),
            4 => settings::update(cx, |s| {
                s.terminal_path = path.display().to_string();
                s.terminal_profile.clear();
            }),
            5 => settings::update(cx, |s| s.text_editor_path = path.display().to_string()),
            6 => {
                let program = path.display().to_string();
                rf_win::git_program::forget(&program);
                settings::update(cx, |s| s.git_path = program)
            }
            2 => {
                let s = cx.global::<Settings>().clone();
                // (the Open / Save dialog choice is in the registry, and profile paths name this PC's folders: issue 432)
                #[cfg(windows)]
                let dialogs = Some(rf_win::dialog_reg::is_enabled(rf_win::dialog_reg::CLASSES));
                #[cfg(not(windows))]
                let dialogs = None;
                std::thread::spawn(move || {
                    let table = toml::Table::try_from(&s).unwrap_or_default();
                    if let Ok(text) = crate::settings_transfer::export_text(&table, dialogs, &crate::settings_transfer::profile()) {
                        let _ = std::fs::write(&path, text);
                    }
                });
            }
            _ => {
                let read = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|t| crate::settings_transfer::import_text(t.trim_start_matches('\u{feff}'), &crate::settings_transfer::profile()).ok());
                if let Some((text, dialogs)) = read {
                    // Programs the file would have rustyfiles start, and the Open / Save dialog registration, are asked about first:
                    // a settings file may come from someone else (a private security report).
                    let current = toml::Table::try_from(cx.global::<Settings>()).unwrap_or_default();
                    let imported: toml::Table = toml::from_str(&text).unwrap_or_default();
                    let programs = crate::settings_transfer::changed_programs(&imported, &current);
                    #[cfg(windows)]
                    let dialogs_on = dialogs == Some(true) && !rf_win::dialog_reg::is_enabled(rf_win::dialog_reg::CLASSES);
                    #[cfg(not(windows))]
                    let dialogs_on = false;
                    if programs.is_empty() && !dialogs_on {
                        crate::settings_transfer::apply_import(text, dialogs, true, cx);
                        return;
                    }
                    let Some(window) = cx.active_window() else { return };
                    let mut what: Vec<String> = programs.iter().map(|k| program_key_name(k).to_string()).collect();
                    if dialogs_on {
                        what.push(t!("rustyfiles' Open / Save windows").to_string());
                    }
                    let message = format!("{}\n\n• {}", t!("This file also changes programs rustyfiles starts. Take them only if you trust the file:"), what.join("\n• "));
                    let asked = window.update(cx, |_, window, cx| {
                        crate::prompt::pick_rich(
                            t!("Import settings"),
                            message,
                            None,
                            vec![
                                (t!("Take these too").into(), crate::prompt::Kind::Normal),
                                (t!("Keep mine").into(), crate::prompt::Kind::Primary),
                                (t!("Cancel").into(), crate::prompt::Kind::Normal),
                            ],
                            window,
                            cx,
                        )
                    });
                    if let Ok(rx) = asked {
                        cx.spawn(async move |cx| {
                            let take = match rx.await {
                                Ok(0) => true,
                                Ok(1) => false,
                                _ => return,
                            };
                            cx.update(|cx| crate::settings_transfer::apply_import(text, dialogs, take, cx));
                        })
                        .detach();
                    }
                }
            }
        });
    })
    .detach();
}

/// What the import question calls a key of [`crate::settings_transfer::PROGRAM_KEYS`].
fn program_key_name(key: &str) -> &'static str {
    match key {
        "git_path" => t!("Git program"),
        "ide_path" => t!("Code editor"),
        "terminal_path" => t!("Terminal"),
        "text_editor_path" => t!("Text editor"),
        "open_rules" => t!("Programs file types open with"),
        "toolbar_commands" => t!("Custom commands"),
        "app_icon" => t!("App icon"),
        _ => t!("Theme folder"),
    }
}

/// The drives to pick from for the drives-to-index card (issue 736), read off the UI thread like
/// the editors are: a network drive whose server is away answers slowly. With them, the letters
/// the automatic set would index with and without hard drives, so the card can draw every drive
/// with its switch already right. Refreshed while the page is open: a drive plugged in
/// meanwhile shows up.
type DrivePick = (Vec<rf_win::drives::Drive>, Vec<String>, Vec<String>, Vec<rf_win::syncroots::SyncRoot>);

fn drive_pick(cx: &mut App) -> DrivePick {
    static PICK: parking_lot::Mutex<Option<(std::time::Instant, DrivePick)>> = parking_lot::Mutex::new(None);
    static LOOKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let fresh = PICK.lock().as_ref().is_some_and(|(at, _)| at.elapsed() < std::time::Duration::from_secs(60));
    if !fresh && !LOOKING.swap(true, std::sync::atomic::Ordering::Relaxed) {
        cx.spawn(async move |cx| {
            let pick = cx
                .background_executor()
                .spawn(async {
                    let drives = rf_win::drives::list_drives();
                    let letters = |roots: Vec<std::path::PathBuf>| {
                        roots.iter().filter_map(|r| r.to_string_lossy().chars().next().map(|c| c.to_ascii_uppercase().to_string())).collect::<Vec<_>>()
                    };
                    (drives, letters(rf_win::indexer::local_roots(false)), letters(rf_win::indexer::local_roots(true)), rf_win::syncroots::list())
                })
                .await;
            *PICK.lock() = Some((std::time::Instant::now(), pick));
            LOOKING.store(false, std::sync::atomic::Ordering::Relaxed);
            let _ = cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    }
    PICK.lock().as_ref().map(|(_, d)| d.clone()).unwrap_or_else(|| (Vec::new(), Vec::new(), Vec::new(), Vec::new()))
}

/// The drives of the name index, one switch each (issue 736). Toggling one freezes the automatic
/// set into the list of drives to index, so a drive that appears later is not indexed unasked —
/// and a network drive (SMB share) only ever is when it was picked here.
fn index_drives_card(p: &Palette, s: &Settings, cx: &mut App) -> AnyElement {
    let (drives, auto_soft, auto_hard, clouds) = drive_pick(cx);
    let auto: HashSet<String> = if s.index_hard_drives { auto_hard } else { auto_soft }.into_iter().collect();
    let mut rows = v_flex().py_1();
    // (an empty slot of a card reader is no drive to index: Windows lists it, and it has nothing in it)
    for d in drives.into_iter().filter(|d| !d.no_media) {
        let letter = d.letter.to_ascii_uppercase().to_string();
        let on = s.index_drives.iter().any(|l| l.eq_ignore_ascii_case(&letter)) || (s.index_drives.is_empty() && auto.contains(&letter));
        let (auto_at_click, letter_at_click) = (auto.iter().cloned().collect::<Vec<String>>(), letter.clone());
        rows = rows.child(
            h_flex()
                .min_h(px(40.))
                .pl(px(56.))
                .pr_4()
                .gap_3()
                .items_center()
                .child(Icon::new(if d.kind == rf_win::drives::DriveKind::Network { L::Network } else { L::HardDrive }).size(px(14.)).text_color(p.text_secondary))
                .child(div().flex_1().min_w_0().text_sm().text_ellipsis().overflow_hidden().whitespace_nowrap().child(crate::places::drive_name(&d)))
                .child(switch(
                    ElementId::Name(SharedString::from(format!("idx-drive-{letter}"))),
                    p,
                    on,
                    move |_, cx| {
                        let (auto_at_click, letter) = (auto_at_click.clone(), letter_at_click.clone());
                        settings::update(cx, |s| {
                            let mut list: Vec<String> = if s.index_drives.is_empty() { auto_at_click } else { s.index_drives.clone() };
                            if list.iter().any(|l| l.eq_ignore_ascii_case(&letter)) {
                                list.retain(|l| !l.eq_ignore_ascii_case(&letter));
                            } else {
                                list.push(letter);
                                list.sort_by_key(|l| l.to_ascii_uppercase());
                            }
                            s.index_drives = list;
                        });
                    },
                )),
        );
    }
    // the cloud sync folders (OneDrive, Proton Drive, …): their directories are reparse points
    // the walk now enters, so a folder not picked here is left out of its drive's walk like an
    // excluded folder — the switch holds either way (issue 885)
    if !clouds.is_empty() {
        rows = rows
            .child(div().h(px(1.)).bg(p.divider))
            .child(
                h_flex()
                    .min_h(px(36.))
                    .pl(px(56.))
                    .pr_4()
                    .gap_2()
                    .items_center()
                    .child(Icon::new(L::Cloud).size(px(14.)).text_color(p.text_secondary))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().child(t!("Cloud folders")))
                            .child(div().text_xs().text_color(p.text_secondary).child(t!("Cloud folders such as OneDrive are picked here: a picked folder gets an index of its own, and an unpicked one is left out of its drive's walk."))),
                    ),
            );
        for r in clouds {
            let path = r.path.to_string_lossy().trim_end_matches('\\').to_string();
            let on = s.index_clouds.iter().any(|c| c.eq_ignore_ascii_case(&path));
            let picked = path.clone();
            rows = rows.child(
                h_flex()
                    .min_h(px(40.))
                    .pl(px(56.))
                    .pr_4()
                    .gap_3()
                    .items_center()
                    .child(Icon::new(L::Cloud).size(px(14.)).text_color(p.text_secondary))
                    .child(div().flex_1().min_w_0().text_sm().text_ellipsis().overflow_hidden().whitespace_nowrap().child(if r.name.is_empty() { path.clone() } else { r.name }))
                    .child(switch(
                        ElementId::Name(SharedString::from(format!("idx-cloud-{path}"))),
                        p,
                        on,
                        move |_, cx| {
                            let picked = picked.clone();
                            settings::update(cx, |s| {
                                if s.index_clouds.iter().any(|c| c.eq_ignore_ascii_case(&picked)) {
                                    s.index_clouds.retain(|c| !c.eq_ignore_ascii_case(&picked));
                                } else {
                                    s.index_clouds.push(picked);
                                }
                            });
                        },
                    )),
            );
        }
    }
    // the list stands under the card's words, not in the place of its control: a control keeps its own width, and the long line of
    // the cloud folders made the list wider than the card, with the switches cut off at its right end
    shell(p)
        .child(card_body(p, L::Network, t!("Drives to index").into(), Some(t!("Network drives (SMB shares) are indexed when picked here: changes are watched and the index is walked again now and then. Cloud folders (OneDrive and the like) are picked here too. With no drive picked, local drives are indexed automatically.")).map(Into::into), None))
        .child(rows)
        .into_any_element()
}

/// "Local drives' file names are kept in an index … · C:\ 2.1 million entries, 84 MB · E:\ indexing…"
fn name_index_status() -> String {
    let mut s = t!("File names on the local drives are kept in an index, so searching subfolders takes milliseconds. The index is built in the background and kept up to date.").to_string();
    let parts: Vec<String> = rf_win::indexer::status()
        .into_iter()
        .map(|(root, state, live, mem)| {
            let r = root.to_string_lossy().trim_end_matches('\\').to_string();
            match state {
                rf_win::indexer::State::Building => format!("{r} {}", t!("indexing…")),
                rf_win::indexer::State::Failed => format!("{r} {}", t!("couldn't be indexed")),
                rf_win::indexer::State::Ready => {
                    t!("{root} {n} items, {mb} MB").replace("{root}", &r).replace("{n}", &crate::bench_view::count(live as u64)).replace("{mb}", &(mem >> 20).to_string())
                }
            }
        })
        .collect();
    if !parts.is_empty() {
        s.push_str(" · ");
        s.push_str(&parts.join(" · "));
    }
    s
}

/// The folders left out of the search index: the user's (removable) and the built-in ones.
fn index_exclusions(p: &Palette, s: &Settings) -> AnyElement {
    let mut list = v_flex().py_1();
    for (i, dir) in s.index_excluded.iter().enumerate() {
        let d = dir.clone();
        list = list.child(
            h_flex()
                .min_h(px(40.))
                .pl(px(56.))
                .pr_4()
                .gap_3()
                .items_center()
                .child(Icon::new(L::FolderX).size(px(14.)).text_color(p.text_secondary))
                .child(div().flex_1().min_w_0().text_sm().text_ellipsis().overflow_hidden().whitespace_nowrap().child(dir.clone()))
                .child(
                    div()
                        .id(("idx-excl-rm", i))
                        .p_1()
                        .rounded(theme::RADIUS_SM)
                        .hover(|st| st.bg(p.pressed))
                        .child(Icon::new(L::X).size(px(14.)).text_color(p.text_secondary))
                        .on_click(move |_, _, cx| {
                            let d = d.clone();
                            settings::update(cx, |s| s.index_excluded.retain(|e| *e != d));
                        }),
                ),
        );
    }
    let defaults = rf_win::nameindex::default_excluded_names().join(", ") + if cfg!(windows) { ", Windows" } else { "" };
    shell(p)
        .child(
            h_flex()
                .min_h(px(48.))
                .pl(px(56.))
                .pr_4()
                .py_2()
                .gap_4()
                .items_center()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().child(t!("Folders left out of the index")))
                        .child(div().text_xs().text_color(p.text_secondary).child(format!(
                            "{} {defaults}. {}",
                            t!("Always:"),
                            t!("Searching inside these folders walks the disk. You can also right-click a folder and choose \"Leave out of the search index\".")
                        ))),
                )
                .child(button("idx-excl-add", p, t!("Add folder…"), |_, cx| {
                    // The dialog runs on the shell thread, never inside this click: its modal loop pumped the window's messages
                    // while the click still held the app, and the next one crashed it (issue 188: "click the Add Folders... Button
                    // ... crashes the App").
                    let (tx, rx) = futures::channel::oneshot::channel::<Option<std::path::PathBuf>>();
                    let title = t!("Folder to leave out of the index").to_string();
                    rf_win::sta::run(move |owner| {
                        let _ = tx.send(rf_win::dialogs::pick(owner, &title, rf_win::dialogs::Pick::Folder));
                    });
                    cx.spawn(async move |cx| {
                        let Ok(Some(dir)) = rx.await else { return };
                        let d = dir.to_string_lossy().trim_end_matches('\\').to_string();
                        cx.update(|cx| {
                            settings::update(cx, |s| {
                                if !s.index_excluded.iter().any(|e| e.eq_ignore_ascii_case(&d)) {
                                    s.index_excluded.push(d);
                                }
                            });
                        });
                    })
                    .detach();
                })),
        )
        .when(!s.index_excluded.is_empty(), |d| d.child(div().h(px(1.)).bg(p.divider)).child(list))
        .into_any_element()
}

#[cfg(test)]
mod search_tests {
    use super::{COLLECT, COLLECT_AT, Found, matching};
    use crate::settings_nav::{Cat, Sub};
    use crate::settings::Settings;
    use crate::theme::Palette;

    #[test]
    fn settings_are_found_by_every_word_of_the_query() {
        let f = |title: &str, desc: Option<&str>, sub: Sub| Found { title: title.into(), desc: desc.map(str::to_string), sub, expander: None };
        let all = vec![
            f("Arşivleri klasör gibi aç", Some("ZIP, 7z ve tar dosyaları"), Sub::FilesArchives),
            f("Önizleme paneli", None, Sub::FilesPreview),
            f("Önizleme paneli", None, Sub::FilesPreview),
            f("İlerleme çubuğu", None, Sub::AppearanceTheme),
        ];
        let titles = |q: &str| matching(all.clone(), q).into_iter().map(|f| f.title).collect::<Vec<_>>();
        assert_eq!(titles("arşiv"), vec!["Arşivleri klasör gibi aç"]);
        // a word of the description; every word must be there
        assert_eq!(titles("zip klasör"), vec!["Arşivleri klasör gibi aç"]);
        assert!(titles("zip panel").is_empty());
        // the same setting drawn twice is one result; the Turkish İ folds
        assert_eq!(titles("ÖNİZLEME"), vec!["Önizleme paneli"]);
        assert_eq!(titles("ilerleme"), vec!["İlerleme çubuğu"]);
        assert!(titles("   ").is_empty());
    }

    /// Pull request 1103: "Klasöre taşı" is a new row of the item menu, so its switch is off by default, and the search finds it by
    /// its name (the row is the menu's own label, translated already), and by its English name in another language (issue 381).
    #[test]
    fn the_move_to_a_folder_switch_is_off_by_default_and_found_by_its_name() {
        assert!(!Settings::default().menu.move_to);
        let _language = crate::i18n::hold_language();
        let both: &[&str] = &["klasöre taşı", "move to a folder", "move"];
        for (lang, queries) in [(crate::i18n::Lang::Tr, both), (crate::i18n::Lang::En, &both[1..])] {
            crate::i18n::set(lang);
            let entry = Found { title: crate::t!("Move to a folder").into(), desc: None, sub: Sub::ContextMenu, expander: Some("ctx") };
            for &q in queries {
                assert_eq!(matching(vec![entry.clone()], q).len(), 1, "query {q:?} missed in {lang:?}");
            }
        }
        crate::i18n::set(crate::i18n::Lang::Tr);
    }

    #[test]
    fn sidebar_rail_setting_is_searchable_by_rail_and_sidebar() {
        let _language = crate::i18n::hold_language();
        for lang in [crate::i18n::Lang::Tr, crate::i18n::Lang::En] {
            crate::i18n::set(lang);
            let entry = Found {
                title: crate::t!("Sidebar icon rail").into(),
                desc: Some(crate::t!("When on, collapses the sidebar into a narrow icon rail that slides out on hover. You can also drag its edge to switch.").into()),
                sub: Sub::AppearanceSidebar,
                expander: None,
            };
            for q in ["rail", "sidebar", "icon rail"] {
                assert_eq!(matching(vec![entry.clone()], q).len(), 1, "query {q:?} missed in {lang:?}");
            }
        }
        crate::i18n::set(crate::i18n::Lang::Tr);
    }

    // (the Dock and its page are Windows' own)
    #[cfg(windows)]
    /// Builds the Dock page the way the search does (the builders note their texts) and returns what was noted.
    fn noted_on_the_dock_page(s: &Settings, p: &Palette) -> Vec<Found> {
        COLLECT.with(|c| *c.borrow_mut() = Some(Vec::new()));
        COLLECT_AT.with(|a| a.set((Sub::DockGeneral, None)));
        let _ = crate::dock_page::page(p, s, None, None);
        COLLECT.with(|c| c.borrow_mut().take()).unwrap_or_default()
    }

    #[cfg(windows)]
    #[test]
    fn the_weather_from_position_card_stands_directly_after_the_weather_city_row() {
        crate::dock_page::while_turkish(|| {
            let p = Palette::light();
            let s = Settings { dock_enabled: true, ..Default::default() };
            let titles: Vec<String> = noted_on_the_dock_page(&s, &p).into_iter().map(|f| f.title).collect();
            let city = titles.iter().position(|t| t == "Hava durumu şehri").expect("the city row");
            assert_eq!(titles.get(city + 1).map(String::as_str), Some("Konumumu kullan"), "{titles:?}");
            // and it is in the left island's section, not after the last one: the next row after it is the middle island's first
            assert!(city + 2 < titles.len(), "the page goes on after the card: {titles:?}");
            assert_eq!(titles.iter().filter(|t| *t == "Konumumu kullan").count(), 1);
        });
    }

    #[cfg(windows)]
    #[test]
    fn the_dock_page_follows_the_look_page_and_the_search_finds_every_dock_setting_on_it() {
        crate::dock_page::while_turkish(|| {
            assert_eq!(crate::settings_nav::cat_of(Sub::DockGeneral), Cat::Shell, "the Dock is in Dock and shell");
            for p in [Palette::light(), Palette::dark()] {
                // dock off (the dimmed rows) and on (the live ones): the same texts are noted either way
                for dock_enabled in [false, true] {
                    let s = Settings { dock_enabled, ..Default::default() };
                    let noted = noted_on_the_dock_page(&s, &p);
                    let entries = crate::dock_page::entries();
                    // (the weather-from-position card stands right after the weather city's row, inside the page, and notes its texts too)
                    // (and the card of the right island's own buttons, at the end of the right island's section: one more)
                    // (and the card of what our control centre shows, right under that switch: one more)
                    let extra = crate::dock::weather_card::cards(&p, &s).len() + 2;
                    assert_eq!(noted.len(), entries.len() + extra, "one card per entry, none dropped and none twice");
                    assert_eq!(noted.last().map(|f| f.title.as_str()), Some("Durum simgeleri"), "the buttons' card closes the page");
                    for e in &entries {
                        // searched by its own title, and by a word of its description, it is found and opens the Dock page
                        let hits = matching(noted.clone(), e.title);
                        // (on its island's own sub-page: the Dock's settings are split by island)
                        assert!(hits.iter().any(|f| f.title == e.title && f.sub == e.section.sub()), "{} is not found by its title on its island's page", e.field);
                        if let Some(d) = e.desc {
                            let word = d.split_whitespace().find(|w| w.chars().count() > 6).unwrap_or(d);
                            assert!(matching(noted.clone(), word).iter().any(|f| f.title == e.title), "{} is not found by `{word}`", e.field);
                        }
                    }
                    assert!(noted.iter().all(|f| matches!(f.sub, Sub::DockGeneral | Sub::DockLeft | Sub::DockMiddle | Sub::DockRight)));
                }
            }
        });
    }
}

#[cfg(test)]
mod desktop_page_tests {
    use super::{COLLECT, COLLECT_AT, Found, PAGES, Page, experimental, matching, page_title};
    use crate::settings_nav::{Cat, Sub};
    use crate::settings::Settings;
    use crate::theme::Palette;

    // (the desktop and its page are Windows' own)
    #[cfg(windows)]
    fn noted_on_the_desktop_page(s: &Settings, p: &Palette) -> Vec<Found> {
        COLLECT.with(|c| *c.borrow_mut() = Some(Vec::new()));
        COLLECT_AT.with(|a| a.set((Sub::Desktop, None)));
        let _ = crate::desktop_page::page(p, s);
        COLLECT.with(|c| c.borrow_mut().take()).unwrap_or_default()
    }

    #[cfg(windows)]
    #[test]
    fn the_desktop_page_follows_the_dock_page_and_the_search_finds_every_desktop_setting_on_it() {
        crate::dock_page::while_turkish(|| {
            assert_eq!(crate::settings_nav::cat_of(Sub::Desktop), Cat::Shell, "the desktop is in Dock and shell, beside the Dock");
            for p in [Palette::light(), Palette::dark()] {
                for dock_enabled in [false, true] {
                    let s = Settings { dock_enabled, ..Default::default() };
                    let noted = noted_on_the_desktop_page(&s, &p);
                    let entries = crate::desktop_page::entries();
                    assert_eq!(noted.len(), entries.len(), "one card per entry, none dropped and none twice");
                    for e in &entries {
                        let hits = matching(noted.clone(), e.title);
                        assert!(hits.iter().any(|f| f.title == e.title && f.sub == Sub::Desktop), "{} is not found by its title", e.field);
                    }
                }
            }
        });
    }

    #[test]
    fn the_experimental_pages_are_marked_and_the_mark_is_not_part_of_their_names() {
        crate::i18n::while_turkish(|| {
            let exp: Vec<Page> = PAGES.iter().map(|x| x.0).filter(|p| experimental(*p)).collect();
            assert_eq!(exp, [Page::Ferry], "exactly these (the Dock and the desktop are no longer experimental)");
            for (page, _, name) in PAGES {
                let title = page_title(page, name);
                if experimental(page) {
                    assert!(title.starts_with(name) && title.ends_with("(deneysel)"), "{title}");
                    assert!(!name.contains("eney"), "the name in the list stays plain so the search and the translation find it: {name}");
                } else {
                    assert_eq!(title, name, "a page that is not experimental is not marked");
                }
            }
            // the mark and the title word have their English pair
            let en: std::collections::HashSet<&str> = crate::i18n_en::EN.iter().map(|(k, _)| *k).collect();
            assert!(en.contains("Deneysel") && en.contains("deneysel"));
            assert!(en.contains("Masaüstü"));
        });
    }

    /// The text of the function that starts with `signature`, from its opening brace to the matching closing one (string literals are
    /// skipped, so a brace inside a text does not count). The page's own braces end it, not a marker comment that may be moved.
    fn fn_body<'a>(src: &'a str, signature: &str) -> &'a str {
        let start = src.find(signature).unwrap_or_else(|| panic!("{signature} is not in the file any more"));
        let open = start + src[start..].find('{').expect("a body");
        let (mut depth, mut in_str, mut esc) = (0usize, false, false);
        for (i, c) in src[open..].char_indices() {
            if in_str {
                match (esc, c) {
                    (true, _) => esc = false,
                    (false, '\\') => esc = true,
                    (false, '"') => in_str = false,
                    _ => {}
                }
                continue;
            }
            match c {
                '"' => in_str = true,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &src[open..open + i + 1];
                    }
                }
                _ => {}
            }
        }
        panic!("{signature} has no closing brace");
    }

    #[test]
    fn the_body_finder_stops_at_the_functions_own_closing_brace() {
        let src = "fn a() { let s = \"}{\"; if x { y } }
fn b() { z }";
        assert_eq!(fn_body(src, "fn a("), "{ let s = \"}{\"; if x { y } }");
        assert_eq!(fn_body(src, "fn b("), "{ z }");
    }

    #[test]
    fn nothing_of_the_dock_or_the_desktop_is_on_the_developer_or_advanced_page() {
        // the pages' builders live in this file: their source must not read or write a dock_*, shell_* (but shell_submenu) or desktop_* field
        let src = include_str!("settings_view.rs");
        let dev = fn_body(src, "fn dev(p: &Palette");
        let adv = fn_body(src, "fn advanced(p: &Palette");
        // (a finder that found the wrong text would let anything through: both pages are long and are made of rows)
        assert!(dev.len() > 300 && adv.len() > 300, "{} {}", dev.len(), adv.len());
        for (name, body) in [("dev", dev), ("advanced", adv)] {
            for needle in [".dock_", ".shell_desktop", ".shell_win", ".shell_own", ".shell_tray", ".shell_hide", ".desktop_"] {
                assert!(!body.contains(needle), "{name} page still touches {needle}");
            }
        }
    }
}

#[cfg(test)]
mod hyperglass_tests {
    use super::{Hg, SLIDER_W, THUMB, slider_key, slider_value_at};
    use crate::settings::Settings;

    /// The list of pages gives way before the settings do: in a narrow pane it is a strip of icons, and the settings' column is
    /// then wide enough for a setting's words and its widest control side by side or one under the other.
    #[test]
    fn only_a_drives_root_has_a_drive_letter() {
        use std::path::Path;
        assert_eq!(super::drive_letter(Path::new(r"V:\")), Some('V'));
        assert_eq!(super::drive_letter(Path::new("c:")), Some('C'));
        assert_eq!(super::drive_letter(Path::new("D:/")), Some('D'));
        for other in [r"C:\Users", r"\\server\share", "", "C", r"1:\", r"C:\\"] {
            assert_eq!(super::drive_letter(Path::new(other)), None, "{other:?}");
        }
    }

    #[test]
    fn hiding_and_showing_a_drive_keeps_the_letters_once_and_in_order() {
        let mut s = crate::settings::Settings::default();
        super::set_drive_hidden(&mut s, 'v', true);
        super::set_drive_hidden(&mut s, 'D', true);
        super::set_drive_hidden(&mut s, 'V', true);
        assert_eq!(s.hidden_drives, ["D", "V"]);
        super::set_drive_hidden(&mut s, 'd', false);
        assert_eq!(s.hidden_drives, ["V"]);
        super::set_drive_hidden(&mut s, 'Z', false);
        super::set_drive_hidden(&mut s, '1', true);
        assert_eq!(s.hidden_drives, ["V"], "a drive that was not hidden, and what is no drive, change nothing");
        // a list written by hand is cleaned the first time it is changed
        s.hidden_drives = vec!["v:".into(), "x".into(), "V".into(), "?".into()];
        super::set_drive_hidden(&mut s, 'A', true);
        assert_eq!(s.hidden_drives, ["A", "V", "X"]);
    }

    #[test]
    fn a_colour_of_the_users_own_is_kept_as_rrggbb_or_refused_with_words() {
        assert_eq!(super::accent_answer("f7630c"), Ok("#F7630C".to_string()));
        assert_eq!(super::accent_answer(" #abc "), Ok("#AABBCC".to_string()));
        assert!(super::accent_answer("turuncu").is_err());
        assert!(super::accent_answer("").is_err());
        // every colour that is offered is a colour, and none is offered twice
        let unique: std::collections::HashSet<u32> = super::ACCENT_CHOICES.into_iter().collect();
        assert_eq!(unique.len(), super::ACCENT_CHOICES.len());
        assert!(super::ACCENT_CHOICES.iter().all(|c| *c <= 0xFF_FFFF));
    }

    #[test]
    fn a_narrow_pane_gets_the_strip_of_icons_and_a_readable_column() {
        assert!(!super::nav_is_strip(0.0), "a pane that was not measured yet gets the full list");
        assert!(super::nav_is_strip(480.0), "the narrowest window with the app's sidebar open");
        assert!(super::nav_is_strip(super::NAV_STRIP_BELOW - 1.0));
        assert!(!super::nav_is_strip(super::NAV_STRIP_BELOW));
        assert!(!super::nav_is_strip(1200.0));
        // the settings' column with the strip, in the narrowest pane the app's window allows (480): room for a list of the widest
        // kind (320) on a line of its own inside a card's padding, and for the words at their narrowest
        let column = 480.0 - super::NAV_STRIP_W - 48.0;
        assert!(column - 32.0 >= 320.0, "{column}");
        assert!(column - 32.0 >= super::WORDS_MIN + 34.0);
        // and with the full list just above the limit the column is no narrower than that
        assert!(super::NAV_STRIP_BELOW - super::NAV_W - 48.0 >= column - 16.0);
    }

    #[test]
    fn the_thumbs_travel_maps_to_0_through_100() {
        // a slider at x = 100: the thumb's centre runs from 100 + 9 to 100 + 220 - 9 (the classic round thumb), or from + 11 (the liquid one)
        for thumb in [THUMB, crate::liquid::SL_REST_W] {
            let at = |x: f32| slider_value_at(x, 100.0, SLIDER_W, thumb);
            assert_eq!(at(100.0), 0, "left of the track");
            assert_eq!(at(100.0 + thumb / 2.0), 0);
            assert_eq!(at(100.0 + SLIDER_W - thumb / 2.0), 100);
            assert_eq!(at(100.0 + SLIDER_W + 500.0), 100, "far right of the track, as a drag goes on past the end");
            assert_eq!(at(-300.0), 0);
            let mid = at(100.0 + SLIDER_W / 2.0);
            assert_eq!(mid, 50, "the middle of the track is the middle of the range");
            // the thumb drawn for a value is under the pointer that gave it
            for v in [0u8, 1, 37, 52, 99, 100] {
                let centre = 100.0 + f32::from(v) / 100.0 * (SLIDER_W - thumb) + thumb / 2.0;
                assert_eq!(at(centre), v);
            }
        }
        // the liquid thumb's drawn centre (liquid::slider_centre) is the pointer position that gives the value; it grows about its
        // centre while it is held, so the mapping always uses the resting width
        for v in 0..=100u8 {
            let centre = 100.0 + crate::liquid::slider_centre(SLIDER_W, f32::from(v) / 100.0);
            assert_eq!(slider_value_at(centre, 100.0, SLIDER_W, crate::liquid::SL_REST_W), v);
        }
        // a box too small to hold the thumb does not divide by zero
        assert_eq!(slider_value_at(5.0, 0.0, 0.0, THUMB), 0);
    }

    #[test]
    fn keys_move_a_slider_by_one_ten_or_to_an_end() {
        assert_eq!(slider_key(50, "right", false), Some(51));
        assert_eq!(slider_key(50, "up", false), Some(51));
        assert_eq!(slider_key(50, "left", false), Some(49));
        assert_eq!(slider_key(50, "down", false), Some(49));
        assert_eq!(slider_key(50, "right", true), Some(60));
        assert_eq!(slider_key(50, "left", true), Some(40));
        assert_eq!(slider_key(50, "pageup", false), Some(60));
        assert_eq!(slider_key(50, "pagedown", false), Some(40));
        assert_eq!(slider_key(50, "home", false), Some(0));
        assert_eq!(slider_key(50, "end", false), Some(100));
        // at the ends they stay (and are still taken, so the file list does not move)
        assert_eq!(slider_key(0, "left", false), Some(0));
        assert_eq!(slider_key(3, "left", true), Some(0));
        assert_eq!(slider_key(100, "right", false), Some(100));
        assert_eq!(slider_key(95, "pageup", false), Some(100));
        // a value the file had out of range counts as 100
        assert_eq!(slider_key(200, "left", false), Some(99));
        // other keys are not the slider's
        assert_eq!(slider_key(50, "a", false), None);
        assert_eq!(slider_key(50, "enter", false), None);
        assert_eq!(slider_key(50, "tab", false), None);
    }

    #[test]
    fn each_slider_reads_and_writes_its_own_setting() {
        let mut s = Settings::default();
        for (i, which) in Hg::ALL.into_iter().enumerate() {
            which.set(&mut s, 10 + i as u8);
        }
        assert_eq!([s.hg_frost, s.hg_tint, s.hg_refraction, s.hg_saturation, s.hg_surface], [10, 11, 12, 13, 14]);
        for (i, which) in Hg::ALL.into_iter().enumerate() {
            assert_eq!(which.get(&s), 10 + i as u8);
            assert_eq!(which as usize, i, "the slider id is the position on the card");
        }
        // a number out of range is cut on both sides
        Hg::Frost.set(&mut s, 250);
        assert_eq!(s.hg_frost, 100);
        s.hg_tint = 180;
        assert_eq!(Hg::Tint.get(&s), 100);
    }

    #[test]
    fn every_label_and_description_is_there() {
        for which in Hg::ALL {
            assert!(!which.title().is_empty() && !which.desc().is_empty());
        }
    }
}

#[cfg(test)]
mod font_tests {
    use super::sort_font_names;

    #[test]
    fn font_names_are_filtered_deduped_and_alphabetical() {
        let names = vec![
            "Tahoma".into(),
            ".SystemUIFont".into(),
            "@Yu Gothic".into(),
            "   ".into(),
            "".into(),
            "arial".into(),
            "Arial".into(),
            "Arial".into(),
            "BIZ UDGothic".into(),
            "游ゴシック".into(),
            "Consolas".into(),
            " @Vertical".into(),
        ];
        assert_eq!(
            sort_font_names(names),
            vec!["Arial", "arial", "BIZ UDGothic", "Consolas", "Tahoma", "游ゴシック"]
        );
    }
}

#[cfg(test)]
mod desc_cut_tests {
    use super::desc_cut;

    /// The visible part of a cut description, in characters.
    fn shown(text: &str) -> Option<usize> {
        desc_cut(text).map(|bytes| {
            assert!(text.is_char_boundary(bytes), "cut inside a character");
            text[..bytes].chars().count()
        })
    }

    #[test]
    fn a_long_description_is_cut_at_a_sentence_and_a_short_one_is_kept() {
        // up to 160 characters: the whole text
        assert_eq!(shown(&"x".repeat(160)), None);
        // longer, but what would be hidden is under 40 characters: the whole text too
        assert_eq!(shown(&"x".repeat(199)), None);
        // a sentence ends at the 130th character: the cut is right after its full stop
        let sentence = format!("{}. {}", "a".repeat(129), "b".repeat(169));
        assert_eq!(sentence.chars().count(), 300);
        assert_eq!(shown(&sentence), Some(130));
        // no sentence end between 120 and 160: at the last space in that range (before it)
        let words = "abcd ".repeat(60);
        assert_eq!(shown(&words), Some(159));
        // Turkish letters are more than one byte: the cut stays on a character boundary, in the range
        let turkish = "ğüşıöç ".repeat(45);
        let n = shown(&turkish).expect("315 characters are cut");
        assert!((120..=160).contains(&n), "{n}");
    }

    #[test]
    fn a_cut_after_a_full_stop_gets_no_ellipsis_and_one_inside_a_sentence_does() {
        assert_eq!(super::desc_short("One sentence. Two", 13), "One sentence.");
        assert_eq!(super::desc_short("one two three", 7), "one two…");
    }
}

#[cfg(test)]
mod placement_tests {
    /// The sub-page a setting's row lands on, read from its page function's source: the last `part_at(…, Sub::X)` before its title
    /// (`None`: before any mark, the page's own sub-page).
    fn sub_in_source(func: &str, title: &str) -> Option<String> {
        let src = include_str!("settings_view.rs");
        let start = src.find(&format!("\nfn {func}(")).unwrap_or_else(|| panic!("fn {func} is not in the file"));
        let end = src[start + 1..].find("\nfn ").map_or(src.len(), |e| start + 1 + e);
        let body = &src[start..end];
        let at = body.find(&format!("t!(\"{title}\")")).unwrap_or_else(|| panic!("{title} is not in fn {func}"));
        let before = &body[..at];
        let mark = before.rfind("part_at(")?;
        let sub = &before[mark..];
        let s = sub.find("Sub::")? + 5;
        Some(sub[s..].chars().take_while(|c| c.is_alphanumeric()).collect())
    }

    /// D1268: a result picked from the search opens its page with the query kept; typing again, or Back, shows the results.
    #[test]
    fn a_picked_result_shows_its_page_until_the_query_changes() {
        use super::shows_page;
        assert!(shows_page("", None), "no search: the page");
        assert!(!shows_page("arşiv", None), "a search: the results");
        assert!(shows_page("arşiv", Some("arşiv")), "a result picked for this query: its page");
        assert!(!shows_page("arşivler", Some("arşiv")), "the query changed since: the results again");
    }

    /// Back in Settings (review findings): from a picked result to the results; with the results themselves on screen, out of
    /// Settings (the tab's own Back), not up a level nobody sees; else up a level.
    #[test]
    fn back_goes_to_the_results_then_out_of_them_and_otherwise_up() {
        use super::{BackStep, back_step};
        use crate::settings_nav::{Cat, Place, Sub};
        let sub = Place::sub(Sub::FilesCopy);
        assert_eq!(back_step("kopya", Some("kopya"), sub), BackStep::Results);
        assert_eq!(back_step("kopya", None, sub), BackStep::Leave, "the results are on screen");
        assert_eq!(back_step("", None, sub), BackStep::To(Place::cat(Cat::Files)));
        assert_eq!(back_step("", None, Place::cat(Cat::Files)), BackStep::Leave);
        // a box cleared since a result was picked: that pick is over
        assert_eq!(super::result_for_now("", Some("kopya")), None);
        assert_eq!(super::result_for_now("kopya", Some("kopya")).as_deref(), Some("kopya"));
    }

    /// The subs named in a function's marks (`part_at`, `note_as`), from its source.
    fn marked_subs(src: &str, func: &str) -> Vec<String> {
        let start = src.find(&format!("fn {func}(")).unwrap_or_else(|| panic!("fn {func}"));
        let end = src[start..].find("\n}").map_or(src.len(), |e| start + e);
        let body = &src[start..end];
        let mut out = Vec::new();
        for mark in ["part_at(", "note_as("] {
            for (i, _) in body.match_indices(mark) {
                let rest = &body[i..];
                let line = &rest[..rest.find('\n').unwrap_or(rest.len())];
                if let Some(at) = line.find("Sub::") {
                    out.push(line[at + 5..].chars().take_while(|c| c.is_alphanumeric()).collect());
                }
            }
        }
        out
    }

    /// Nothing is lost when the pages are split: every sub-page a page's rows are marked for is one the page gives rows to
    /// (`SOURCES`; a part for a sub-page not listed there would never be drawn), and every sub-page has rows from some page.
    #[test]
    fn every_marked_row_is_drawn_and_no_sub_page_is_empty() {
        use super::{PAGES, Page, sources_of};
        use crate::settings_nav::SUBS;
        let view = include_str!("settings_view.rs");
        let dock = include_str!("dock_page.rs");
        let name = |sub: crate::settings_nav::Sub| format!("{sub:?}");
        for (func, src, page) in [
            ("general", view, Page::General),
            ("files", view, Page::Files),
            ("advanced", view, Page::Advanced),
            ("look", view, Page::Look),
            ("build_page", view, Page::Advanced),
        ] {
            let fed: Vec<String> = sources_of(page).into_iter().map(name).collect();
            for sub in marked_subs(src, func) {
                assert!(fed.contains(&sub), "fn {func} marks rows for {sub}, which {page:?} does not give rows to: they would never show");
            }
        }
        #[cfg(windows)]
        for sec in crate::dock_page::Section::ALL {
            assert!(sources_of(Page::Dock).contains(&sec.sub()), "{sec:?}");
        }
        let _ = dock;
        let fed: std::collections::HashSet<_> = PAGES.iter().flat_map(|x| sources_of(x.0)).collect();
        for info in &SUBS {
            assert!(fed.contains(&info.sub), "{:?} gets rows from no page: an empty page in the list", info.sub);
        }
    }

    #[test]
    fn a_heading_that_repeats_its_sub_page_name_is_not_drawn_and_one_that_says_more_is() {
        use super::heading_repeats;
        assert!(heading_repeats("Sağ tık menüsü", "Sağ tık menüsü"));
        assert!(heading_repeats("Ana sayfa", "Ana Sayfa"), "case does not matter");
        assert!(heading_repeats("SOL ADA", "Dock: sol ada"), "a part of the name");
        assert!(heading_repeats("Davranışlar", "Davranış"), "the name is a part of it");
        assert!(heading_repeats("Tema", "Tema ve renkler"));
        assert!(!heading_repeats("Sürücüler", "Kenar çubuğu"));
        assert!(!heading_repeats("Deneysel", "Windows ile bütünleşme"));
        assert!(!heading_repeats("Yazı", "Tema ve renkler"));
    }

    #[test]
    fn every_heading_of_the_appearance_page_lands_on_its_sub_page() {
        use super::AppearanceGroup as G;
        use crate::settings_nav::Sub;
        let want = [
            (G::Theme, Sub::AppearanceTheme),
            (G::Text, Sub::AppearanceTheme),
            (G::Window, Sub::AppearanceWindow),
            (G::Tabs, Sub::Tabs),
            (G::Toolbar, Sub::AppearanceBars),
            (G::Sidebar, Sub::AppearanceSidebar),
            (G::Files, Sub::FilesView),
            (G::Preview, Sub::FilesPreview),
            (G::Home, Sub::AppearanceHome),
        ];
        assert_eq!(want.len(), G::ALL.len());
        for (g, sub) in want {
            assert_eq!(g.sub(), sub);
            assert!(super::sources_of(super::Page::Appearance).contains(&sub), "{sub:?} is not fed by the Appearance page");
        }
    }

    #[test]
    fn the_settings_people_looked_for_elsewhere_are_on_the_sub_page_they_belong_to() {
        let on = |func: &str, title: &str| sub_in_source(func, title);
        // Discord, Dugl: the context menu's switches are with the context menu now, not among the tabs
        assert_eq!(on("general", "Always show every command in the right-click menu").as_deref(), Some("ContextMenu"));
        assert_eq!(on("general", "Variants as buttons beside their command").as_deref(), Some("ContextMenu"));
        assert_eq!(on("general", "Close buttons on tabs").as_deref(), Some("Tabs"));
        assert_eq!(on("general", "Language"), None, "the language stays on the page's own sub-page");
        assert_eq!(on("files", "Open archives like folders").as_deref(), Some("FilesArchives"));
        assert_eq!(on("files", "Fast search index").as_deref(), Some("FileSearch"));
        assert_eq!(on("files", "Size format").as_deref(), Some("GeneralLanguage"));
        assert_eq!(on("files", "Confirm before deleting").as_deref(), Some("FilesDelete"));
        assert_eq!(on("advanced", "rustyfiles as the Windows shell (experimental)").as_deref(), Some("Integration"));
        assert_eq!(on("advanced", "Verify copies").as_deref(), Some("FilesCopy"));
        assert_eq!(on("advanced", "Log file").as_deref(), Some("Diagnostics"));
        assert_eq!(on("advanced", "Export settings").as_deref(), Some("GeneralBackup"));
        // (review: DirectLook's window settings had landed on İçerik)
        assert_eq!(on("look", "Always on top"), None, "a window setting stays on DirectLook › Pencere");
        assert_eq!(on("look", "Loop videos").as_deref(), Some("LookContent"));
        assert_eq!(on("look", "Extensions to preview").as_deref(), Some("LookTypes"));
    }
}
