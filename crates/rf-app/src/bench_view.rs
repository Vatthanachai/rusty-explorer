//! Settings → Speed test: runs [`crate::bench`] on a background thread and shows the results:
//! a race played back at real speed (like rustyfiles.com), a table with time, CPU and memory per
//! app, our engines against Windows', then a star request and local exports.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use parking_lot::Mutex;
use rf_win::bench::{App as BenchApp, AppKind, Machine, OpenResult};

use crate::bench::{OpenTest, Progress, Results};
use crate::settings::{self, Settings};
use crate::t;
use crate::theme::{self, Palette};

/// One dot of the race track stands for this long.
const DOT_MS: f64 = 20.0;

/// What the background run reports.
#[derive(Default)]
struct Shared {
    progress: Option<Progress>,
    done: Option<Result<Results, String>>,
}

struct State {
    detected: Vec<BenchApp>,
    machine: Option<Machine>,
    off: HashSet<AppKind>,
    running: Option<(Arc<Mutex<Shared>>, Arc<AtomicBool>)>,
    progress: Option<Progress>,
    results: Option<Results>,
    error: Option<String>,
    race: OpenTest,
    replay: Instant,
    /// "Copied" feedback on the share buttons.
    note: Option<(String, Instant)>,
}
impl Global for State {}

fn state(cx: &mut App) -> &mut State {
    if !cx.has_global::<State>() {
        let detected = rf_win::bench::detect();
        cx.set_global(State {
            detected,
            machine: None,
            off: HashSet::new(),
            running: None,
            progress: None,
            results: crate::bench::last_results(),
            error: None,
            race: OpenTest::Files100k,
            replay: Instant::now() - Duration::from_secs(600),
            note: None,
        });
        // the machine line reads the registry and asks the disk: not on the UI thread
        cx.spawn(async move |cx| {
            let m = cx.background_spawn(async { rf_win::bench::machine(&crate::bench::bench_dir()) }).await;
            cx.update(|cx| {
                cx.global_mut::<State>().machine = Some(m);
                cx.refresh_windows();
            });
        })
        .detach();
    }
    cx.global_mut::<State>()
}

// ---------------------------------------------------------------- formatting

fn ms(v: f64) -> String {
    if v >= 10_000.0 {
        format!("{:.1} s", v / 1000.0)
    } else if v >= 1000.0 {
        format!("{:.2} s", v / 1000.0)
    } else {
        format!("{v:.0} ms")
    }
}

fn mb(bytes: u64) -> String {
    format!("{} MB", (bytes as f64 / 1_048_576.0).round() as u64)
}

/// 2330750 → "2.330.750" (Turkish) / "2,330,750".
pub(crate) fn count(n: u64) -> String {
    let sep = if crate::i18n::t("1,000 files").starts_with("1.000") { '.' } else { ',' };
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

fn times(slow: f64, fast: f64) -> String {
    let x = slow / fast.max(1.0);
    if x >= 10.0 { format!("{x:.0}×") } else { format!("{x:.1}×") }
}

fn test_label(t: OpenTest) -> &'static str {
    match t {
        OpenTest::Start => t!("Start (empty folder)"),
        OpenTest::Files1k => t!("1,000 files"),
        OpenTest::Files10k => t!("10,000 files"),
        OpenTest::Files100k => t!("100,000 files"),
        OpenTest::Images => t!("2,000 pictures"),
    }
}

fn app_label(k: AppKind) -> &'static str {
    match k {
        AppKind::Rustyfiles => "Rusty Explorer",
        AppKind::Explorer => t!("File Explorer"),
        AppKind::Files => "Files",
        AppKind::FilePilot => "File Pilot",
        AppKind::Arke => "Arke",
        AppKind::ExplorerPlusPlus => "Explorer++",
        AppKind::DoubleCommander => "Double Commander",
        AppKind::Sigma => "Sigma",
    }
}

fn machine_line(m: &Machine) -> String {
    let mut parts = vec![m.cpu.clone()];
    if m.ram_gb > 0 {
        parts.push(format!("{} GB RAM", m.ram_gb));
    }
    if !m.disk.is_empty() {
        parts.push(m.disk.clone());
    }
    parts.push(m.windows.clone());
    parts.join(" · ")
}

/// rustyfiles' median and the slowest other app's on `test`, for the headline.
fn speedup(r: &Results, test: OpenTest, other: AppKind) -> Option<(f64, f64)> {
    let o = r.open.iter().find(|o| o.test == test)?;
    let ours = o.apps.iter().find(|a| a.app == AppKind::Rustyfiles)?.median()?.settled_ms;
    let theirs = o.apps.iter().find(|a| a.app == other)?.median()?.settled_ms;
    Some((ours, theirs))
}

// ---------------------------------------------------------------- running

fn start(cx: &mut App) {
    let st = state(cx);
    if st.running.is_some() {
        return;
    }
    let mut apps = vec![crate::bench::rustyfiles_app()];
    apps.extend(st.detected.iter().filter(|a| !st.off.contains(&a.kind)).cloned());
    let plan = crate::bench::Plan { apps, open: OpenTest::ALL.to_vec(), copy: true, engines: true };
    let shared = Arc::new(Mutex::new(Shared::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    st.running = Some((shared.clone(), cancel.clone()));
    st.error = None;
    st.progress = None;
    {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("rf-bench".into())
            .spawn(move || {
                let report = |p: Progress| shared.lock().progress = Some(p);
                let r = crate::bench::run(&plan, &report, &cancel).map_err(|e| format!("{e:#}"));
                shared.lock().done = Some(r);
                // the coffee strip quotes the newest results
                crate::donate::refresh();
            })
            .ok();
    }
    // mirror the thread's progress into the page until it finishes
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_millis(200)).await;
            let (p, done) = {
                let mut s = shared.lock();
                (s.progress.clone(), s.done.take())
            };
            let finished = cx.update(|cx| {
                let st = cx.global_mut::<State>();
                st.progress = p;
                if let Some(d) = done {
                    st.running = None;
                    match d {
                        Ok(r) => {
                            st.results = Some(r);
                            st.replay = Instant::now();
                        }
                        Err(e) if e == "cancelled" => {}
                        Err(e) => st.error = Some(e),
                    }
                    cx.refresh_windows();
                    return true;
                }
                cx.refresh_windows();
                false
            });
            if finished {
                break;
            }
        }
        replay_frames(cx).await;
    })
    .detach();
}

/// Redraws while the race replays.
async fn replay_frames(cx: &mut AsyncApp) {
    loop {
        let more = cx.update(|cx| {
            let st = cx.global::<State>();
            let longest = st.results.as_ref().map_or(0.0, |r| race_longest(r, st.race));
            let going = st.replay.elapsed().as_secs_f64() * 1000.0 < longest + 300.0;
            cx.refresh_windows();
            going
        });
        if !more {
            break;
        }
        cx.background_executor().timer(Duration::from_millis(33)).await;
    }
}

fn race_longest(r: &Results, test: OpenTest) -> f64 {
    r.open
        .iter()
        .find(|o| o.test == test)
        .map_or(0.0, |o| o.apps.iter().filter_map(|a| a.median()).map(|m| m.settled_ms).fold(0.0, f64::max))
}

fn replay(test: OpenTest, cx: &mut App) {
    let st = state(cx);
    st.race = test;
    st.replay = Instant::now();
    cx.spawn(async move |cx| replay_frames(cx).await).detach();
}

// ---------------------------------------------------------------- local exports

fn summary_text(r: &Results) -> String {
    let mut lines = vec![format!("Rusty Explorer · {}", machine_line(&r.machine))];
    for o in &r.open {
        if !matches!(o.test, OpenTest::Files100k | OpenTest::Start) {
            continue;
        }
        // "*": the app was already running (Files keeps a process in the background), so the
        // time isn't a start from scratch: the card and the table say so, the text must too
        let row: Vec<String> = o
            .apps
            .iter()
            .filter_map(|a| a.median().map(|m| format!("{} {}{}", app_label(a.app), ms(m.settled_ms), if m.shared { "*" } else { "" })))
            .collect();
        if !row.is_empty() {
            lines.push(format!("{}: {}", test_label(o.test), row.join(", ")));
        }
    }
    let any_shared = r.open.iter().filter(|o| matches!(o.test, OpenTest::Files100k | OpenTest::Start)).any(|o| o.apps.iter().any(|a| a.median().is_some_and(|m| m.shared)));
    if let Some(v) = &r.engines.copy_small {
        if let (Some(a), Some(b)) = (v.ours_ms, v.windows_ms) {
            lines.push(format!("{}: Rusty Explorer {} · Windows {}", t!("Copying 10,000 small files"), ms(a), ms(b)));
        }
    }
    if any_shared {
        lines.push(format!("* {}", t!("the app was already running (not a start from scratch)")));
    }
    lines.join("\n")
}

fn open_url(url: String) {
    std::thread::spawn(move || {
        let _ = rf_win::shell::open(std::path::Path::new(&url));
    });
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The first line of the card's headline: what was opened.
fn folder_phrase(t: OpenTest) -> &'static str {
    match t {
        OpenTest::Start => t!("Opens an empty folder"),
        OpenTest::Files1k => t!("Opens a 1,000-file folder"),
        OpenTest::Files10k => t!("Opens a 10,000-file folder"),
        OpenTest::Files100k => t!("Opens a 100,000-file folder"),
        OpenTest::Images => t!("Opens a folder of 2,000 pictures"),
    }
}

/// `text` as SVG tspans, with the part `{x}` stands for in `accent` (the rest takes the text element's own colour).
fn with_accent(text: &str, x: &str, accent: &str) -> String {
    match text.split_once("{x}") {
        Some((a, b)) => format!("{}<tspan fill=\"{accent}\">{}</tspan>{}", esc(a), esc(x), esc(b)),
        None => esc(text),
    }
}

/// The result card as SVG (1200 × 675, the size social sites show whole), in the look of rustyfiles' posts: the near-black
/// background with its dot grid and green glow, the wordmark, a headline in Bricolage Grotesque that says in words what was
/// measured, the bars, and the big numbers in Doto, each with what it counts and both times under it.
fn card_svg(r: &Results) -> String {
    const INK: &str = "#f2f0ec";
    const DIM: &str = "#9d9ba2";
    const FAINT: &str = "#6c6a72";
    // the green of the logo's R (was ember orange before the green R icon)
    const GREEN: &str = "#3ddc76";
    // (quoted: a family name with "96pt" in it is not a CSS identifier, and an unquoted one dropped the whole list)
    const HEAD: &str = "font-family=\"'Bricolage Grotesque 96pt', 'Bricolage Grotesque 96pt SemiBold', 'Segoe UI'\" font-weight=\"600\"";
    const BODY: &str = "font-family=\"'Bricolage Grotesque', 'Segoe UI'\" font-weight=\"400\"";
    const NUM: &str = "font-family=\"'Doto', 'Doto Black', 'Segoe UI'\" font-weight=\"900\"";
    let (w, h, m): (f64, f64, f64) = (1200.0, 675.0, 64.0);
    let test = if r.open.iter().any(|o| o.test == OpenTest::Files100k) { OpenTest::Files100k } else { r.open.iter().map(|o| o.test).find(|t| *t != OpenTest::Start).unwrap_or(OpenTest::Files10k) };
    let row = r.open.iter().find(|o| o.test == test);
    let mut rows: Vec<(AppKind, f64, bool)> = row.map(|o| o.apps.iter().filter_map(|a| a.median().map(|m| (a.app, m.settled_ms, m.shared))).collect()).unwrap_or_default();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    // at most four bars: rustyfiles and File Explorer always, then the fastest of the others (one very slow app would shrink the
    // others to dots)
    let mut keep: Vec<(AppKind, f64, bool)> = rows.iter().filter(|x| matches!(x.0, AppKind::Rustyfiles | AppKind::Explorer)).cloned().collect();
    for x in &rows {
        if keep.len() >= 4 {
            break;
        }
        if !keep.iter().any(|k| k.0 == x.0) {
            keep.push(x.clone());
        }
    }
    keep.sort_by(|a, b| a.1.total_cmp(&b.1));
    let ours = rows.iter().find(|x| x.0 == AppKind::Rustyfiles).map(|x| x.1);
    let explorer = rows.iter().find(|x| x.0 == AppKind::Explorer).map(|x| x.1);

    // the background, the wordmark, who measured it where
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">
<defs>
<pattern id="dots" width="24" height="24" patternUnits="userSpaceOnUse"><circle cx="12" cy="12" r="1" fill="#ffffff" fill-opacity="0.055"/></pattern>
<radialGradient id="glow" cx="0.86" cy="0.02" r="0.62"><stop offset="0" stop-color="{GREEN}" stop-opacity="0.30"/><stop offset="1" stop-color="{GREEN}" stop-opacity="0"/></radialGradient>
<radialGradient id="glow2" cx="0.02" cy="1.0" r="0.45"><stop offset="0" stop-color="#16a34a" stop-opacity="0.13"/><stop offset="1" stop-color="#16a34a" stop-opacity="0"/></radialGradient>
<linearGradient id="hot" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="{GREEN}"/><stop offset="1" stop-color="#86efac"/></linearGradient>
</defs>
<rect width="{w}" height="{h}" fill="#050505"/>
<rect width="{w}" height="{h}" fill="url(#dots)"/>
<rect width="{w}" height="{h}" fill="url(#glow)"/>
<rect width="{w}" height="{h}" fill="url(#glow2)"/>
{}
<text x="{}" y="74" {BODY} font-size="21" fill="{DIM}" text-anchor="end">{}</text>
<text x="{}" y="98" {BODY} font-size="15" fill="{FAINT}" text-anchor="end">{}</text>
"##,
        crate::brand::wordmark_nested(m as f32, 46.0, 50.0, INK),
        w - m,
        esc(t!("Speed test on my PC")),
        w - m,
        esc(&machine_line(&r.machine)),
    );

    // the headline, in words: what was opened, and how it went against File Explorer
    let second = match (ours, explorer) {
        (Some(a), Some(b)) if b > a * 1.05 => with_accent(t!("{x} faster than File Explorer"), &times(b, a), GREEN),
        (Some(_), Some(_)) => esc(t!("as fast as File Explorer")),
        (Some(a), None) => with_accent(t!("in {x}"), &ms(a), GREEN),
        _ => String::new(),
    };
    s.push_str(&format!(
        r##"<text x="{m}" y="196" {HEAD} font-size="56" letter-spacing="-1.2" fill="{INK}">{}</text>
<text x="{m}" y="260" {HEAD} font-size="56" letter-spacing="-1.2" fill="{INK}">{second}</text>
"##,
        esc(folder_phrase(test)),
    ));

    // the bars: each app opening that folder, from a cold start
    let longest = keep.iter().map(|x| x.1).fold(1.0, f64::max);
    let (lx, bx, bw) = (m, m + 200.0, w - 2.0 * m - 200.0 - 110.0);
    s.push_str(&format!(
        r##"<text x="{m}" y="316" {BODY} font-size="16" fill="{FAINT}">{}</text>"##,
        esc(&format!("{} · {} · {}", t!("Opening a folder, at real speed"), test_label(test), t!("shorter is better")))
    ));
    for (i, (app, v, shared)) in keep.iter().enumerate() {
        let y = 334.0 + i as f64 * 30.0;
        let len = (v / longest * bw).max(8.0);
        let mine = *app == AppKind::Rustyfiles;
        s.push_str(&format!(
            r##"<text x="{lx}" y="{}" {} font-size="18" fill="{}">{}</text><rect x="{bx}" y="{}" width="{bw:.0}" height="12" rx="6" fill="#ffffff" fill-opacity="0.04"/><rect x="{bx}" y="{}" width="{len:.0}" height="12" rx="6" fill="{}"/><text x="{}" y="{}" {HEAD} font-size="18" fill="{}" text-anchor="end">{}{}</text>"##,
            y + 15.0,
            if mine { HEAD } else { BODY },
            if mine { INK } else { DIM },
            esc(app_label(*app)),
            y + 4.0,
            y + 4.0,
            if mine { "url(#hot)" } else { "#3a3940" },
            w - m,
            y + 15.0,
            if mine { GREEN } else { DIM },
            esc(&ms(*v)),
            if *shared { " *" } else { "" },
        ));
    }

    // the big numbers, each with what it counts and both times
    struct Cell {
        big: String,
        word: &'static str,
        what: String,
        times: String,
    }
    let mut cells: Vec<Cell> = Vec::new();
    for (v, what) in [(&r.engines.copy_small, t!("Copying 10,000 small files")), (&r.engines.unzip, t!("Extracting a ZIP: 10,000 files"))] {
        if let Some(v) = v
            && let (Some(a), Some(b)) = (v.ours_ms, v.windows_ms)
        {
            cells.push(Cell { big: times(b, a), word: t!("faster"), what: what.to_string(), times: format!("Rusty Explorer {} · Windows {}", ms(a), ms(b)) });
        }
    }
    // the memory with that folder open, when it is less than File Explorer's (Task Manager's figure)
    let memory = |k: AppKind| row.and_then(|o| o.apps.iter().find(|a| a.app == k)).and_then(|a| a.median()).filter(|m| m.private_ws > 0).map(|m| m.private_ws);
    if let (Some(a), Some(b)) = (memory(AppKind::Rustyfiles), memory(AppKind::Explorer))
        && b as f64 > a as f64 * 1.1
    {
        cells.push(Cell {
            big: mb(a),
            word: "",
            what: t!("memory with the folder open").to_string(),
            times: format!("{} {}", app_label(AppKind::Explorer), mb(b)),
        });
    }
    let cells = &cells[..cells.len().min(3)];
    let (cy, ch) = (500.0, 112.0);
    if !cells.is_empty() {
        let cw = (w - 2.0 * m) / cells.len() as f64;
        s.push_str(&format!(r##"<rect x="{m}" y="{cy}" width="{}" height="{ch}" rx="18" fill="#ffffff" fill-opacity="0.035" stroke="#ffffff" stroke-opacity="0.09"/>"##, w - 2.0 * m));
        for (i, c) in cells.iter().enumerate() {
            let x = m + i as f64 * cw + 28.0;
            if i > 0 {
                s.push_str(&format!(r##"<line x1="{0}" y1="{1}" x2="{0}" y2="{2}" stroke="#ffffff" stroke-opacity="0.09"/>"##, x - 28.0, cy + 16.0, cy + ch - 16.0));
            }
            // the multiplier's "×" in Bricolage: Doto's would be a dot pattern too small to read
            let (num, sign) = match c.big.strip_suffix('×') {
                Some(n) => (n.to_string(), "×"),
                None => (c.big.clone(), ""),
            };
            // the digits in Doto; a decimal point in Bricolage (Doto's is one dot, lost beside the digits)
            let digits = match num.split_once('.') {
                Some((a, b)) => format!("{}</tspan><tspan {HEAD} font-size=\"40\">.</tspan><tspan {NUM} font-size=\"46\">{}", esc(a), esc(b)),
                None => esc(&num),
            };
            s.push_str(&format!(
                r##"<text x="{x}" y="{}" fill="{GREEN}"><tspan {NUM} font-size="46">{}</tspan><tspan {HEAD} font-size="30" dx="3">{sign}</tspan><tspan {BODY} font-size="19" fill="{DIM}" dx="8">{}</tspan></text><text x="{x}" y="{}" {BODY} font-size="17" fill="{INK}">{}</text><text x="{x}" y="{}" {BODY} font-size="14" fill="{FAINT}">{}</text>"##,
                cy + 50.0,
                digits,
                esc(c.word),
                cy + 76.0,
                esc(&c.what),
                cy + 97.0,
                esc(&c.times),
            ));
        }
    }

    // the footer
    let shared_note = if keep.iter().any(|x| x.2) { format!(" · * {}", t!("the app was already running (not a start from scratch)")) } else { String::new() };
    // the program's name, not rustyfiles.com: that site is the original project's, not where this build comes from
    s.push_str(&format!(
        r##"<text x="{m}" y="{}" {HEAD} font-size="20" fill="{GREEN}">{}</text><text x="{}" y="{}" {BODY} font-size="14" fill="{FAINT}" text-anchor="end">{}{}</text></svg>"##,
        h - 34.0,
        esc(crate::i18n::NAME),
        w - m,
        h - 34.0,
        esc(t!("Self-reported result · free and open source · Windows")),
        esc(&shared_note),
    ));
    s
}

fn hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => Some(h.hwnd.get()),
        _ => None,
    }
}

fn note(msg: &str, cx: &mut App) {
    state(cx).note = Some((msg.to_string(), Instant::now()));
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(2600)).await;
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

fn copy_picture(window: &Window, cx: &mut App) {
    let Some(r) = state(cx).results.clone() else { return };
    let owner = hwnd(window);
    let svg = card_svg(&r);
    // drawn off the UI thread: the first drawing also reads the system's fonts, which took long enough to freeze the window
    cx.spawn(async move |cx| {
        let pic = cx.background_executor().spawn(async move { rf_win::bench::render_card(&svg, 1.0, crate::brand::FONTS) }).await;
        let _ = cx.update(|cx| match pic {
            Ok(pic) => {
                // also kept as a file next to the results, for attaching
                let path = crate::bench::bench_dir().join("rusty-explorer-speed-test.png");
                let _ = std::fs::write(&path, &pic.png);
                #[cfg(windows)]
                let ok = owner.is_some_and(|h| rf_win::clipboard::set_image(windows::Win32::Foundation::HWND(h as *mut _), pic.width, pic.height, &pic.rgba, &pic.png).is_ok());
                #[cfg(not(windows))]
                let ok = owner.is_some_and(|h| rf_win::clipboard::set_image(rf_win::sta::HWND(h), pic.width, pic.height, &pic.rgba, &pic.png).is_ok());
                note(if ok { t!("Result card copied") } else { t!("Couldn't copy to the clipboard") }, cx);
            }
            Err(e) => {
                log::warn!("bench card: {e:#}");
                note(t!("Couldn't draw the card"), cx);
            }
        });
    })
    .detach();
}

/// Saves the card to Downloads and opens it.
fn save_picture(cx: &mut App) {
    let Some(r) = state(cx).results.clone() else { return };
    let svg = card_svg(&r);
    std::thread::spawn(move || {
        let Ok(pic) = rf_win::bench::render_card(&svg, 1.0, crate::brand::FONTS) else { return };
        let dir = rf_win::known::KnownFolder::Downloads.path().unwrap_or_else(std::env::temp_dir);
        let path = rf_win::fileops::unique_name(&dir, "Rusty Explorer speed test", ".png");
        if std::fs::write(&path, &pic.png).is_ok() {
            let _ = rf_win::shell::open(&path);
        }
    });
    note(t!("Card saved to Downloads"), cx);
}

fn copy_text(window: &Window, cx: &mut App) {
    let _ = window;
    let Some(r) = state(cx).results.clone() else { return };
    cx.write_to_clipboard(ClipboardItem::new_string(summary_text(&r)));
    note(t!("Results copied"), cx);
}

// ---------------------------------------------------------------- page

fn button(id: impl Into<ElementId>, p: &Palette, icon: L, label: impl Into<SharedString>, primary: bool, run: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    h_flex()
        .id(id)
        .h(px(32.))
        .px_3()
        .gap_2()
        .items_center()
        .rounded(theme::RADIUS_SM)
        .text_sm()
        .when(primary, |d| d.bg(p.accent).text_color(p.accent_text).hover(|s| s.opacity(0.9)))
        .when(!primary, |d| d.bg(p.hover).border_1().border_color(p.border).hover(|s| s.bg(p.pressed)))
        .active(|s| s.opacity(0.8))
        .child(Icon::new(icon).size(px(14.)))
        .child(label.into())
        .on_click(move |_, window, cx| run(window, cx))
        .into_any_element()
}

fn shell(p: &Palette) -> Div {
    v_flex().w_full().rounded(theme::RADIUS).bg(p.hover).border_1().border_color(p.border)
}

pub fn page(p: &Palette, cx: &mut App) -> Vec<AnyElement> {
    let st = state(cx);
    let running = st.running.is_some();
    let mut out = Vec::new();

    // intro: what it does, on which machine, with which apps
    let machine = st.machine.as_ref().map(machine_line).unwrap_or_default();
    let mut chips = h_flex().gap_2().flex_wrap().child(chip(p, "bench-app-rf", "Rusty Explorer", true, true, |_| {}));
    let installed: Vec<AppKind> = st.detected.iter().map(|a| a.kind).collect();
    for kind in [AppKind::Explorer, AppKind::Files, AppKind::FilePilot, AppKind::Arke, AppKind::ExplorerPlusPlus, AppKind::DoubleCommander, AppKind::Sigma] {
        let here = installed.contains(&kind);
        let on = here && !st.off.contains(&kind);
        let label = if here { app_label(kind).to_string() } else { format!("{} · {}", app_label(kind), t!("not installed")) };
        chips = chips.child(chip(p, ("bench-app", kind as usize), &label, on, !here || running, move |cx| {
            let off = &mut state(cx).off;
            if !off.remove(&kind) {
                off.insert(kind);
            }
        }));
    }
    let action = if running {
        button("bench-stop", p, L::X, t!("Stop"), false, |_, cx| {
            if let Some((_, c)) = &state(cx).running {
                c.store(true, Ordering::Relaxed);
            }
        })
    } else {
        button("bench-start", p, L::Play, if st.results.is_some() { t!("Run again") } else { t!("Start the test") }, true, |_, cx| start(cx))
    };
    let mut intro = v_flex()
        .p_4()
        .gap_3()
        .child(
            h_flex()
                .gap_3()
                .items_center()
                .child(Icon::new(L::Gauge).size(px(22.)).text_color(p.accent))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(t!("Speed test on this PC")))
                        .child(div().text_xs().text_color(p.text_secondary).child(if machine.is_empty() { t!("Reading this PC…").to_string() } else { machine })),
                )
                .child(action),
        )
        .child(chips)
        .child(div().text_xs().text_color(p.text_secondary).child(t!(
            "Each app opens the same folders in turn; time, CPU and memory are measured. Other apps' windows open and close during the test: don't touch the mouse or keyboard. It takes about 5–10 minutes; the test files are made the first time (~1.3 GB, in local app data)."
        )));
    if running {
        let (frac, label) = match &st.progress {
            Some(Progress::Step { i, n, label }) => (*i as f32 / (*n).max(1) as f32, format!("{} {i}/{n} · {label}", t!("Step"))),
            Some(Progress::Preparing(what, f)) => (*f * 0.05, format!("{} {what}", t!("Preparing test files:"))),
            None => (0.0, t!("Starting…").to_string()),
        };
        intro = intro.child(
            v_flex()
                .gap_1p5()
                .child(div().h(px(4.)).w_full().rounded_full().bg(p.divider).child(div().h_full().w(relative(frac.clamp(0.01, 1.0))).rounded_full().bg(p.accent)))
                .child(div().text_xs().text_color(p.text_secondary).child(label)),
        );
    }
    if let Some(e) = &st.error {
        intro = intro.child(div().text_sm().text_color(p.danger).child(format!("{} {e}", t!("The test couldn't finish:"))));
    }
    out.push(shell(p).child(intro).into_any_element());

    let Some(r) = st.results.clone() else { return out };
    let race = st.race;
    let elapsed = st.replay.elapsed().as_secs_f64() * 1000.0;
    let note_text = st.note.as_ref().filter(|n| n.1.elapsed() < Duration::from_millis(2500)).map(|n| n.0.clone());
    out.push(race_card(p, &r, race, elapsed));
    out.push(table_card(p, &r));
    if let Some(e) = engines_card(p, &r) {
        out.push(e);
    }
    let star_asked = cx.global::<Settings>().star_asked;
    if !star_asked {
        out.push(star_card(p, &r));
    }
    out.push(share_card(p, note_text));
    out.push(
        h_flex()
            .pt_1()
            .gap_2()
            .text_xs()
            .text_color(p.text_tertiary)
            .child(div().flex_1().min_w_0().child(t!(
                "Medians of 3 runs (a warm-up run isn't counted). Time: from starting the app until its window stops changing for 500 ms. * The app was already running: CPU counts from when the window appeared, memory is the whole process. Memory is the figure Task Manager shows."
            )))
            .child(
                div()
                    .id("bench-delete")
                    .cursor_pointer()
                    .text_color(p.accent)
                    .hover(|s| s.underline())
                    .child(t!("Delete test files"))
                    .on_click(|_, _, cx| {
                        std::thread::spawn(|| {
                            let _ = crate::bench::delete_test_files();
                        });
                        state(cx).results = None;
                        cx.refresh_windows();
                    }),
            )
            .into_any_element(),
    );
    out
}

fn chip(p: &Palette, id: impl Into<ElementId>, label: &str, on: bool, locked: bool, toggle: impl Fn(&mut App) + 'static) -> AnyElement {
    h_flex()
        .id(id)
        .h(px(28.))
        .px_3()
        .gap_1p5()
        .items_center()
        .rounded_full()
        .border_1()
        .text_sm()
        .when(on, |d| d.bg(p.selection).border_color(p.accent))
        .when(!on, |d| d.border_color(p.border).text_color(p.text_secondary))
        .when(!locked, |d| d.hover(|s| s.bg(p.pressed)).on_click(move |_, _, cx| {
            toggle(cx);
            cx.refresh_windows();
        }))
        .when(on, |d| d.child(Icon::new(L::Check).size(px(12.)).text_color(p.accent)))
        .child(label.to_string())
        .into_any_element()
}

fn race_card(p: &Palette, r: &Results, race: OpenTest, elapsed: f64) -> AnyElement {
    // (they go on to a second line where the page is narrow)
    let mut tabs = h_flex().gap_1().flex_wrap();
    for (i, o) in r.open.iter().enumerate() {
        let t = o.test;
        let on = t == race;
        tabs = tabs.child(
            div()
                .id(("bench-tab", i))
                .px_3()
                .h(px(28.))
                .flex()
                .items_center()
                .rounded(theme::RADIUS_SM)
                .text_sm()
                .when(on, |d| d.bg(p.selection).text_color(p.text))
                .when(!on, |d| d.text_color(p.text_secondary).hover(|s| s.bg(p.pressed)))
                .child(test_label(t))
                .on_click(move |_, _, cx| replay(t, cx)),
        );
    }
    let o = r.open.iter().find(|o| o.test == race);
    let rows: Vec<(AppKind, Option<OpenResult>, Option<String>)> =
        o.map(|o| o.apps.iter().map(|a| (a.app, a.median().cloned(), a.error.clone())).collect()).unwrap_or_default();
    let longest = rows.iter().filter_map(|r| r.1.as_ref().map(|m| m.settled_ms)).fold(1.0, f64::max);
    let best = rows.iter().filter_map(|r| r.1.as_ref().map(|m| m.settled_ms)).fold(f64::MAX, f64::min);
    let mut lanes = v_flex().gap_3();
    for (app, m, err) in rows {
        let (track, value): (AnyElement, String) = match (&m, err) {
            (Some(m), _) => {
                let shown = elapsed.min(m.settled_ms);
                let done = elapsed >= m.settled_ms;
                let total_dots = (longest / DOT_MS).ceil().max(1.0);
                let lit = (shown / DOT_MS).ceil();
                let frac = (lit / total_dots).clamp(0.0, 1.0) as f32;
                let color = if app == AppKind::Rustyfiles { p.accent } else { p.text_secondary };
                (
                    div().h(px(8.)).w_full().rounded_full().bg(p.divider).child(div().h_full().w(relative(frac.max(0.005))).rounded_full().bg(color)).into_any_element(),
                    if done { format!("{}{}", ms(m.settled_ms), if m.shared { " *" } else { "" }) } else { t!("Listing…").to_string() },
                )
            }
            (None, Some(_)) => (div().text_xs().text_color(p.text_tertiary).child(t!("couldn't be measured")).into_any_element(), "—".into()),
            _ => (div().into_any_element(), "—".into()),
        };
        let winner = m.as_ref().is_some_and(|m| m.settled_ms == best && elapsed >= m.settled_ms);
        lanes = lanes.child(
            h_flex()
                .gap_3()
                .items_center()
                .child(div().w(px(120.)).flex_shrink_0().text_sm().child(app_label(app)))
                .child(div().flex_1().min_w_0().child(track))
                .child(
                    div()
                        .w(px(96.))
                        .flex_shrink_0()
                        .text_sm()
                        .text_right()
                        .font_weight(if winner { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                        .text_color(if winner { p.accent } else { p.text })
                        .child(value),
                ),
        );
    }
    shell(p)
        .p_4()
        .gap_4()
        .child(
            h_flex()
                .gap_3()
                .items_center()
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(t!("Opening a folder, at real speed")))
                .child(button("bench-replay", p, L::RotateCcw, t!("Replay"), false, move |_, cx| replay(race, cx))),
        )
        .child(tabs)
        .child(lanes)
        .into_any_element()
}

/// The details of each opening, one block per test: a row per app with its time and, beside it, what the machine paid (processor time,
/// memory). Stacked, not a table with a column per app: the settings page is narrow, and four columns of two lines did not fit in it
/// (the Files column was cut off and the cells broke mid-word).
fn table_card(p: &Palette, r: &Results) -> AnyElement {
    let mut list = v_flex();
    for (i, o) in r.open.iter().enumerate() {
        let best = o.apps.iter().filter_map(|a| a.median().map(|m| m.settled_ms)).fold(f64::MAX, f64::min);
        let mut block = v_flex().px_4().py_3().gap_1p5().when(i > 0, |d| d.border_t_1().border_color(p.divider)).child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(test_label(o.test)));
        for a in &o.apps {
            let (time, cost, winner) = match (a.median(), &a.error) {
                (Some(m), _) => {
                    // Task Manager's figure; older results: private bytes, else the working set
                    let mem = if m.private_ws > 0 { mb(m.private_ws) } else if m.private > 0 { mb(m.private) } else { mb(m.ram) };
                    (
                        format!("{}{}{}", ms(m.settled_ms), if m.shared { " *" } else { "" }, if m.timed_out { " ⏱" } else { "" }),
                        format!("{} {} · {} {}", t!("CPU"), ms(m.cpu_ms), t!("memory"), mem),
                        m.settled_ms == best,
                    )
                }
                (None, Some(e)) => ("—".to_string(), format!("{} ({})", t!("couldn't be measured"), e.chars().take(60).collect::<String>()), false),
                _ => ("—".to_string(), String::new(), false),
            };
            block = block.child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(div().w(px(112.)).flex_shrink_0().text_sm().text_color(p.text_secondary).truncate().child(app_label(a.app)))
                    .child(
                        div()
                            .w(px(84.))
                            .flex_shrink_0()
                            .text_sm()
                            .font_weight(if winner { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                            .text_color(if winner { p.accent } else { p.text })
                            .child(time),
                    )
                    .child(div().flex_1().min_w_0().text_xs().text_color(p.text_tertiary).child(cost)),
            );
        }
        list = list.child(block);
    }
    shell(p)
        .child(h_flex().px_4().pt_4().pb_1().child(div().font_weight(FontWeight::SEMIBOLD).child(t!("Details: time, CPU and memory"))))
        .child(list)
        .into_any_element()
}

fn engines_card(p: &Palette, r: &Results) -> Option<AnyElement> {
    let e = &r.engines;
    let mut rows: Vec<(String, String, String, String)> = Vec::new();
    // "işlemci süresi: rustyfiles 1.20 s · Windows 3.40 s · bellek: +12 MB · +40 MB"
    let cost = |ours: (Option<f64>, Option<f64>), theirs: Option<(Option<f64>, Option<f64>, &str)>| -> String {
        let mb = |m: f64| format!("+{m:.0} MB");
        let mut parts = Vec::new();
        if let Some(c) = ours.0 {
            let mut s = format!("{}: Rusty Explorer {}", t!("CPU time"), ms(c));
            if let Some((Some(tc), _, name)) = theirs {
                s.push_str(&format!(" · {name} {}", ms(tc)));
            }
            parts.push(s);
        }
        if let Some(m) = ours.1 {
            let mut s = format!("{}: {}", t!("memory"), mb(m));
            if let Some((_, Some(tm), _)) = theirs {
                s.push_str(&format!(" · {}", mb(tm)));
            }
            parts.push(s);
        }
        parts.join(" · ")
    };
    let mut versus = |label: &str, v: &Option<crate::bench::Versus>, windows_name: &str| {
        let Some(v) = v else { return };
        let usage = cost((v.ours_cpu_ms, v.ours_mb), Some((v.windows_cpu_ms, v.windows_mb, windows_name)));
        let (Some(a), Some(b)) = (v.ours_ms, v.windows_ms) else {
            if let Some(a) = v.ours_ms {
                rows.push((label.to_string(), format!("Rusty Explorer {}", ms(a)), String::new(), usage));
            }
            return;
        };
        // within 10 %: the disk sets the pace for both
        let verdict = if (a - b).abs() <= a.max(b) * 0.1 {
            t!("the same speed").to_string()
        } else if b > a {
            t!("{x} faster").replace("{x}", &times(b, a))
        } else {
            t!("{x} slower").replace("{x}", &times(a, b))
        };
        rows.push((label.to_string(), format!("Rusty Explorer {} · {windows_name} {}", ms(a), ms(b)), verdict, usage));
    };
    versus(t!("Copying: 10,000 small files"), &e.copy_small, "Windows");
    versus(t!("Copying: one 1 GB file"), &e.copy_big, "Windows");
    versus(t!("Extracting a ZIP: 10,000 files"), &e.unzip, "Windows");
    if let Some(s) = e.search_ms {
        let rate = e.search_entries as f64 / (s / 1000.0).max(0.001);
        let usage = cost((e.search_cpu_ms, e.search_mb), None);
        rows.push((t!("Search in subfolders").to_string(), format!("{} {} · {}", count(e.search_entries), t!("items"), ms(s)), t!("{n} items a second").replace("{n}", &count(rate as u64)), usage));
    }
    if rows.is_empty() {
        return None;
    }
    // each row stacked: the name with the verdict at its right, then the times, then what they cost (a fixed name column squeezed the
    // times into a column a few letters wide on the narrow settings page)
    let mut list = v_flex();
    for (i, (label, detail, verdict, usage)) in rows.into_iter().enumerate() {
        list = list.child(
            v_flex()
                .px_4()
                .py_3()
                .gap_1()
                .when(i > 0, |d| d.border_t_1().border_color(p.divider))
                .child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .child(div().flex_1().min_w_0().text_sm().font_weight(FontWeight::MEDIUM).child(label))
                        .when(!verdict.is_empty(), |d| d.child(div().flex_shrink_0().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(verdict))),
                )
                .child(div().text_sm().text_color(p.text_secondary).child(detail))
                // what each side cost the machine, under the times
                .when(!usage.is_empty(), |d| d.child(div().text_xs().text_color(p.text_tertiary).child(usage))),
        );
    }
    Some(
        shell(p)
            .child(h_flex().px_4().pt_4().pb_1().child(div().font_weight(FontWeight::SEMIBOLD).child(t!("rustyfiles' engines and Windows'"))))
            .child(list)
            .into_any_element(),
    )
}

fn star_card(p: &Palette, r: &Results) -> AnyElement {
    let line = match speedup(r, OpenTest::Files100k, AppKind::Explorer) {
        Some((ours, theirs)) if theirs > ours => {
            t!("On this PC, rustyfiles opened the big folder {x} faster than File Explorer.").replace("{x}", &times(theirs, ours))
        }
        _ => t!("The test is done.").to_string(),
    };
    shell(p)
        .p_4()
        .gap_3()
        .child(
            h_flex()
                .gap_3()
                .items_center()
                .child(Icon::new(L::Star).size(px(20.)).text_color(p.accent))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(line))
                        .child(div().text_sm().text_color(p.text_secondary).child(t!(
                            "rustyfiles is free and made by one person. If you like it, star it on GitHub: it helps others find it."
                        ))),
                ),
        )
        // the buttons under the words (beside them they squeezed the sentence into a narrow column)
        .child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(button("bench-star", p, L::Star, t!("Star"), true, |_, cx| {
                    open_url(crate::installer::REPO.into());
                    settings::update(cx, |s| s.star_asked = true);
                }))
                .child(button("bench-starred", p, L::Check, t!("I did"), false, |_, cx| settings::update(cx, |s| s.star_asked = true))),
        )
        .into_any_element()
}

fn share_card(p: &Palette, note_text: Option<String>) -> AnyElement {
    shell(p)
        .p_4()
        .gap_3()
        .child(
            h_flex()
                .gap_3()
                .items_center()
                .child(Icon::new(L::Share2).size(px(20.)).text_color(p.accent))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(t!("Recommend to friends")))
                        .child(div().text_sm().text_color(p.text_secondary).child(t!("Share the result card: your PC's specs and the times in one picture."))),
                )
                .children(note_text.map(|n| div().text_sm().text_color(p.accent).child(n))),
        )
        .child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(button("bench-copy-card", p, L::Image, t!("Copy card"), true, |w, cx| copy_picture(w, cx)))
                .child(button("bench-save-card", p, L::Download, t!("Save card"), false, |_, cx| save_picture(cx)))
                .child(button("bench-copy-text", p, L::Copy, t!("Copy text"), false, |w, cx| copy_text(w, cx)))
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    /// Draws the card from the last results on this machine (when there are any) to %TEMP%.
    // (the speed test is Windows' own)
    #[cfg(windows)]
    #[test]
    fn card_renders() {
        for (name, r) in [("rf-bench-card.png", crate::bench::last_results().filter(|r| !r.open.is_empty())), ("rf-bench-card-sample.png", Some(sample()))] {
            let Some(r) = r else { continue };
            let pic = rf_win::bench::render_card(&super::card_svg(&r), 1.0, crate::brand::FONTS).unwrap();
            assert_eq!((pic.width, pic.height), (1200, 675));
            std::fs::write(std::env::temp_dir().join(name), &pic.png).unwrap();
        }
    }

    /// Results with every part of the card filled (numbers of a real run, rounded).
    fn sample() -> crate::bench::Results {
        use crate::bench::{AppRuns, Engines, OpenResults, OpenTest, Results, Versus};
        use rf_win::bench::{AppKind, Machine, OpenResult};
        let run = |ms: f64, mb: u64| OpenResult { settled_ms: ms, private_ws: mb << 20, ..Default::default() };
        let apps = [(AppKind::Rustyfiles, 211.0, 62), (AppKind::Explorer, 1148.0, 87), (AppKind::DoubleCommander, 1395.0, 140), (AppKind::Arke, 358.0, 64), (AppKind::ExplorerPlusPlus, 14913.0, 226)]
            .into_iter()
            .map(|(app, ms, mb)| AppRuns { app, runs: vec![run(ms, mb)], error: None })
            .collect();
        let v = |ours: f64, windows: f64| Some(Versus { ours_ms: Some(ours), windows_ms: Some(windows), ..Default::default() });
        Results {
            when: 0,
            version: "1.0.7".into(),
            machine: Machine { cpu: "AMD Ryzen 7 9800X3D 8-Core Processor".into(), cores: 16, ram_gb: 32, windows: "Windows 11 Pro (26300)".into(), disk: "SSD".into() },
            open: vec![OpenResults { test: OpenTest::Files100k, apps }],
            engines: Engines { copy_small: v(1779.0, 19379.0), unzip: v(3231.0, 26216.0), ..Default::default() },
        }
    }

    #[test]
    fn copied_summary_has_results_without_a_site_link() {
        let text = super::summary_text(&sample());
        assert!(text.contains("Rusty Explorer ·"));
        assert!(!text.contains("rustyfiles.com"));
    }

    #[test]
    fn the_card_is_signed_with_the_programs_name_not_the_original_site() {
        let svg = super::card_svg(&sample());
        assert!(svg.contains(">Rusty Explorer</text>"), "{svg}");
        assert!(!svg.contains("rustyfiles.com"));
    }

    #[test]
    fn counts_get_separators() {
        let c = super::count(2_330_750);
        assert!(c == "2.330.750" || c == "2,330,750", "{c}");
        assert_eq!(super::count(999), "999");
    }
}
