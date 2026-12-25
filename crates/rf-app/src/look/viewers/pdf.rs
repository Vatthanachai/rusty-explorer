//! PDF: Windows' own PDF engine (`rf_win::look::pdf`) in a helper process of the viewer's own (`look_proc::Session`), driven from a
//! worker thread. Pages are laid out at their real proportions right away and rendered as they scroll into view, at the window's
//! width; only the pages near the view are kept in memory. The preview pane shows the same view (`pane_view`), as wide as the pane.
//!
//! WHY A HELPER (hardening plan, item 3, task T2): the engine is not our code, and a file that makes it crash ended the whole file
//! manager when the engine ran here; the preview pane opens a PDF that is merely selected. Now that file ends only the helper, and the
//! view says the file can no longer be shown. On Linux Poppler's programs draw the pages, started by the same helper.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rf_win::thumbs::Bgra;

use crate::look::viewer::{Prepared, Probe, ThemeChoice, Viewer};
use crate::look_proc::{MAX_PAGE_SIZES, Op, PdfFailure, Reply, Request, Session};
use crate::t;

/// Pages kept rendered around the one in view.
const KEEP: usize = 6;
/// Page widths are rendered in steps of this many pixels (no re-render on every resize pixel).
const WIDTH_STEP: f32 = 128.0;
const GAP: f32 = 12.0;
const PAD: f32 = 16.0;

enum Out {
    Page { page: u32, width: u32, img: Bgra },
    /// The real sizes of pages `from..` (until then they are assumed to be the first page's).
    Sizes { from: usize, sizes: Vec<(f32, f32)> },
    /// The helper failed (the engine crashed or hung on this file): nothing more comes, and this is said instead of the pages.
    Failed(String),
}

/// Pages whose size is read between two renders (a long PDF opens without reading them all).
const SIZES_AT_ONCE: usize = MAX_PAGE_SIZES as usize;
/// How long the helper may take to open the file: the longest the viewer waits for it (a slow share, `loader`).
const OPEN_LIMIT: Duration = Duration::from_secs(120);
/// How long the helper may take for a page or a batch of page sizes before it is taken for hung (and ended). A page 4096 wide takes
/// a second or two; this is for an engine that does not come back.
const PAGE_LIMIT: Duration = Duration::from_secs(30);
/// The most pages laid out (a damaged file may claim any number).
const MAX_PAGES: usize = 1_000_000;
/// A page's size when its own could not be read: A4 in DIPs.
const A4: (f32, f32) = (794.0, 1123.0);

/// The picture the GPU draws, taking the rendered page over (no copy of its buffer).
fn render_image(b: Bgra) -> Option<Arc<RenderImage>> {
    let buf = image::RgbaImage::from_raw(b.width, b.height, b.data)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

#[derive(Default)]
pub struct PdfViewer {
    view: Option<Entity<PdfView>>,
    /// The file opened off the UI thread (a network drive), see `Viewer::loader`.
    opened: Option<Opened>,
}

/// A PDF opened by its worker: the page sizes (or why it can't be shown) and the worker's channels.
struct Opened {
    /// Nothing shows PDFs on this computer, and `result` says what is missing.
    lacking: bool,
    result: Result<Vec<(f32, f32)>, String>,
    req: mpsc::Sender<(u32, u32)>,
    out: futures::channel::mpsc::UnboundedReceiver<Out>,
}

/// Starts the worker for `path` and waits up to `wait` for it to open the file and report the
/// page count and the first page's size (the window takes its shape; the other pages' sizes
/// follow while it is open), not for any rendering.
fn open_pdf(path: PathBuf, wait: Duration) -> Opened {
    let lacks = lacking();
    let (opened_tx, opened_rx) = mpsc::channel::<Result<Vec<(f32, f32)>, String>>();
    let (req, req_rx) = mpsc::channel::<(u32, u32)>();
    let (out_tx, out) = futures::channel::mpsc::unbounded::<Out>();
    if let Some(why) = lacks {
        return Opened { lacking: true, result: Err(why), req, out };
    }
    std::thread::Builder::new()
        .name("directlook-pdf".into())
        .spawn(move || worker(path, opened_tx, req_rx, out_tx))
        .ok();
    let result = opened_rx.recv_timeout(wait).unwrap_or_else(|_| Err(t!("The PDF could not be opened.").to_string()));
    Opened { lacking: false, result, req, out }
}

/// What this computer needs before it can show any PDF: on Linux programs that not every system has.
#[cfg(not(windows))]
fn lacking() -> Option<String> {
    use rf_win::look::pdf::Lacking;
    rf_win::look::pdf::lacking().map(|l| match l {
        Lacking::Programs => t!("Showing PDFs needs Poppler's programs. Install the package poppler-utils (on some systems poppler).").to_string(),
        Lacking::Walls => t!("Showing PDFs needs Linux 6.2 or later, which can keep the program that reads them away from your files.").to_string(),
    })
}

#[cfg(windows)]
fn lacking() -> Option<String> {
    None
}

/// The page sizes, or why there is nothing to show.
fn pages_or_error(result: Result<Vec<(f32, f32)>, String>) -> (Vec<(f32, f32)>, Option<String>) {
    match result {
        Ok(s) if !s.is_empty() => (s, None),
        Ok(_) => (Vec::new(), Some(t!("This PDF has no pages.").to_string())),
        Err(e) => (Vec::new(), Some(e)),
    }
}

/// The preview pane's PDF: DirectLook's pages, opened off the UI thread, as wide as the pane, on the pane's own background.
///
/// WHY: the pane showed PDFs through the preview handler Windows has for the type, which is whatever PDF program was installed
/// last (Nitro, Adobe, Edge). Each draws its own way, and Nitro's, the first time it opened on a 100 % screen beside a 150 % one,
/// laid its page out at two thirds of the pane's box, the rest black. Our own pages look the same on every machine and screen.
pub fn pane_view(path: PathBuf, cx: &mut App) -> Entity<PdfView> {
    cx.new(|cx| {
        // a file on a slow share takes its time here, not on the UI thread
        let task = cx.background_spawn(async move { open_pdf(path, Duration::from_secs(30)) });
        cx.spawn(async move |this, cx| {
            let Opened { lacking, result, req, out } = task.await;
            let _ = this.update(cx, |v: &mut PdfView, cx| {
                let (sizes, error) = pages_or_error(result);
                v.attach(sizes, error, req, out, cx);
                v.lacking = lacking;
                cx.notify();
            });
        })
        .detach();
        let mut v = PdfView::empty(PANE_PAD, gpui_kit::transparent_black());
        // the pane at the bottom is wide and low: a page as wide as the box showed only its top
        v.whole_pages = true;
        v
    })
}

/// The margin around the pages in the preview pane (DirectLook's is `PAD`): the pane is narrow.
const PANE_PAD: f32 = 8.0;

impl Viewer for PdfViewer {
    fn name(&self) -> &'static str {
        "pdf"
    }
    fn priority(&self) -> i32 {
        -1
    }
    fn can_handle(&self, f: &Probe) -> bool {
        f.is_file() && (f.ext == "pdf" || f.head.starts_with(b"%PDF-"))
    }
    fn loader(&self) -> Option<fn(&Probe) -> crate::look::viewer::Loaded> {
        // off the UI thread a slow share may take its time
        Some(|f| Box::new(open_pdf(f.path.clone(), Duration::from_secs(120))))
    }
    fn take_loaded(&mut self, loaded: crate::look::viewer::Loaded) {
        self.opened = loaded.downcast::<Opened>().ok().map(|o| *o);
    }
    fn prepare(&mut self, f: &Probe, cx: &mut App) -> Prepared {
        let name = super::file_name(&f.path);
        let Opened { result, req: req_tx, out: out_rx, .. } = self.opened.take().unwrap_or_else(|| open_pdf(f.path.clone(), Duration::from_secs(5)));
        let (sizes, error) = pages_or_error(result);
        let pages = sizes.len();
        let first = sizes.first().copied().unwrap_or((794.0, 1123.0)); // A4
        self.view = Some(cx.new(|cx| PdfView::new(sizes, error, req_tx, out_rx, cx)));
        let title = match pages {
            0 => name,
            1 => format!("{}: {name}", t!("1 page")),
            n => format!("{n} {}: {name}", t!("pages")),
        };
        // the window takes the first page's shape, a bit wider for the margins
        let mut p = Prepared::new((first.0 + 2.0 * PAD, first.1 + 2.0 * PAD), title);
        p.fit_ratio = 0.85;
        p.theme = Some(ThemeChoice::Dark);
        p.drag_by_body = false;
        p
    }
    fn render(&mut self, _window: &mut Window, _cx: &mut App) -> AnyElement {
        self.view.as_ref().map_or_else(|| div().into_any_element(), |v| v.clone().into_any_element())
    }
    fn cleanup(&mut self) {
        // dropping the view closes the request channel: the worker ends
        self.view = None;
    }
}

/// A page size the helper sent (`f32` bits, DIPs), when it is one.
fn size_from(w: u32, h: u32) -> Option<(f32, f32)> {
    let (w, h) = (f32::from_bits(w), f32::from_bits(h));
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && w < 1e6 && h < 1e6).then_some((w, h))
}

/// What the view says when the helper failed on this file.
fn engine_stopped() -> String {
    #[cfg(windows)]
    return t!("Windows' PDF reader stopped on this file; it may be damaged.").to_string();
    #[cfg(not(windows))]
    t!("This file can't be read as a PDF; it may be damaged.").to_string()
}

fn worker(path: PathBuf, opened: mpsc::Sender<Result<Vec<(f32, f32)>, String>>, req: mpsc::Receiver<(u32, u32)>, out: futures::channel::mpsc::UnboundedSender<Out>) {
    let mut helper = match Session::start() {
        Ok(s) => s,
        Err(e) => {
            log::warn!("pdf: the look helper could not be started ({e})");
            let _ = opened.send(Err(t!("The PDF could not be opened.").to_string()));
            return;
        }
    };
    let (count, first) = match helper.ask(&Request { op: Op::PdfOpen, path, a: 0, b: 0 }, OPEN_LIMIT) {
        Ok(Reply::Numbers(v)) if v.len() == 3 => (v[0] as usize, size_from(v[1], v[2]).unwrap_or(A4)),
        Ok(Reply::Failed(why)) if why == PdfFailure::Password as u8 => {
            let _ = opened.send(Err(t!("This PDF is protected with a password; DirectLook doesn't open those yet.").to_string()));
            return;
        }
        Ok(_) => {
            let _ = opened.send(Err(t!("This file can't be read as a PDF; it may be damaged.").to_string()));
            return;
        }
        Err(_) => {
            let _ = opened.send(Err(engine_stopped()));
            return;
        }
    };
    // the first page's size now (every page assumed that size), the rest between renders
    let count = count.min(MAX_PAGES);
    if opened.send(Ok(vec![first; count])).is_err() {
        return;
    }
    let failed = |out: &futures::channel::mpsc::UnboundedSender<Out>| {
        let _ = out.unbounded_send(Out::Failed(engine_stopped()));
    };
    let mut next_size = 1usize;
    loop {
        let first_req = if next_size < count {
            match req.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => {
                    let want = (count - next_size).min(SIZES_AT_ONCE);
                    let asked = Request { op: Op::PdfSizes, path: PathBuf::new(), a: next_size as u32, b: want as u32 };
                    let sizes: Vec<(f32, f32)> = match helper.ask(&asked, PAGE_LIMIT) {
                        Ok(Reply::Numbers(v)) => v.chunks_exact(2).map(|p| size_from(p[0], p[1]).unwrap_or(first)).collect(),
                        Ok(_) => Vec::new(),
                        Err(_) => return failed(&out),
                    };
                    // (fewer than asked: the rest keep the first page's size)
                    let got = sizes.len().min(want);
                    if got > 0 && out.unbounded_send(Out::Sizes { from: next_size, sizes: sizes[..got].to_vec() }).is_err() {
                        return;
                    }
                    next_size += want;
                    continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        } else {
            match req.recv() {
                Ok(r) => r,
                Err(_) => return,
            }
        };
        // a fast scroll queues many pages: the newest requests are the ones in view, also those that come while older ones are drawn
        let mut batch = vec![first_req];
        batch.extend(req.try_iter());
        while let Some((page, width)) = batch.pop() {
            match helper.ask(&Request { op: Op::PdfRender, path: PathBuf::new(), a: page, b: width }, PAGE_LIMIT) {
                Ok(Reply::Picture(img)) => {
                    if out.unbounded_send(Out::Page { page, width, img }).is_err() {
                        return;
                    }
                }
                Ok(_) => log::warn!("pdf page {page}: not drawn"),
                Err(_) => return failed(&out),
            }
            batch.extend(req.try_iter());
        }
    }
}

/// How wide a `page` (its size in DIPs) is drawn in `room` (the width, and the height when the whole page must fit): as wide as the
/// room, never larger than twice the page's own size.
fn page_width(room: (f32, Option<f32>), page: (f32, f32)) -> f32 {
    let (pw, ph) = page;
    let w = room.0.max(100.0).min(pw * 2.0);
    match room.1 {
        Some(h) => w.min(h.max(40.0) * pw / ph.max(1.0)),
        None => w,
    }
}

pub struct PdfView {
    /// Page sizes in DIPs.
    sizes: Vec<(f32, f32)>,
    error: Option<String>,
    /// `error` is about this computer, not the file.
    lacking: bool,
    list: ListState,
    images: HashMap<u32, (u32, Arc<RenderImage>)>,
    pending: HashSet<(u32, u32)>,
    /// None while the file is still opening (the preview pane opens it off the UI thread).
    req: Option<mpsc::Sender<(u32, u32)>>,
    /// The size the view was laid out at (logical px), measured while painting; 0 until the first paint.
    size: Rc<Cell<(f32, f32)>>,
    /// Each page fits the view whole (the preview pane), not only its width (DirectLook, where the window takes the page's shape).
    whole_pages: bool,
    pad: f32,
    bg: Hsla,
    _task: Option<Task<()>>,
}

impl PdfView {
    fn new(
        sizes: Vec<(f32, f32)>,
        error: Option<String>,
        req: mpsc::Sender<(u32, u32)>,
        out: futures::channel::mpsc::UnboundedReceiver<Out>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut v = Self::empty(PAD, gpui_kit::rgb(0x2B2B2B).into());
        v.attach(sizes, error, req, out, cx);
        v
    }

    /// A view with nothing in it yet (`attach` gives it the file).
    fn empty(pad: f32, bg: Hsla) -> Self {
        Self {
            sizes: Vec::new(),
            error: None,
            lacking: false,
            list: ListState::new(0, ListAlignment::Top, px(800.)),
            images: HashMap::new(),
            pending: HashSet::new(),
            req: None,
            size: Rc::new(Cell::new((0., 0.))),
            whole_pages: false,
            pad,
            bg,
            _task: None,
        }
    }

    /// The opened file: its page sizes (or why it can't be shown) and the worker's channels.
    fn attach(
        &mut self,
        sizes: Vec<(f32, f32)>,
        error: Option<String>,
        req: mpsc::Sender<(u32, u32)>,
        mut out: futures::channel::mpsc::UnboundedReceiver<Out>,
        cx: &mut Context<Self>,
    ) {
        let list = ListState::new(sizes.len(), ListAlignment::Top, px(800.));
        let task = cx.spawn(async move |this, cx| {
            use futures::StreamExt;
            while let Some(o) = out.next().await {
                let (page, width, img) = match o {
                    Out::Page { page, width, img } => (page, width, img),
                    Out::Sizes { from, sizes } => {
                        if this.update(cx, |v, cx| v.set_sizes(from, sizes, cx)).is_err() {
                            break;
                        }
                        continue;
                    }
                    Out::Failed(why) => {
                        let _ = this.update(cx, |v, cx| {
                            v.error = Some(why);
                            cx.notify();
                        });
                        break;
                    }
                };
                let Some(ri) = render_image(img) else { continue };
                let ok = this.update(cx, |v, cx| {
                    v.pending.remove(&(page, width));
                    if let Some((_, old)) = v.images.insert(page, (width, ri)) {
                        cx.drop_image(old, None);
                    }
                    v.evict(cx);
                    cx.notify();
                });
                if ok.is_err() {
                    break;
                }
            }
        });
        self.sizes = sizes;
        self.error = error;
        self.list = list;
        self.req = Some(req);
        self._task = Some(task);
    }

    /// The file could not be shown (not a PDF, damaged, a password, no pages): the preview pane then asks Windows' handler.
    /// (Where the computer lacks what shows PDFs, the view stays and says so.)
    pub fn failed(&self) -> bool {
        self.error.is_some() && !self.lacking
    }

    /// Real sizes of pages that were assumed to be the first page's size: only pages that differ
    /// are measured again.
    fn set_sizes(&mut self, from: usize, sizes: Vec<(f32, f32)>, cx: &mut Context<Self>) {
        let mut changed = false;
        for (k, s) in sizes.into_iter().enumerate() {
            let i = from + k;
            if let Some(old) = self.sizes.get_mut(i) {
                if *old != s {
                    *old = s;
                    self.list.splice(i..i + 1, 1);
                    changed = true;
                }
            }
        }
        if changed {
            cx.notify();
        }
    }

    /// Drops rendered pages far from the one in view.
    fn evict(&mut self, cx: &mut Context<Self>) {
        let top = self.list.logical_scroll_top().item_ix as i64;
        let far: Vec<u32> = self.images.keys().copied().filter(|&p| (p as i64 - top).abs() > KEEP as i64).collect();
        for p in far {
            if let Some((_, img)) = self.images.remove(&p) {
                cx.drop_image(img, None);
            }
        }
    }

    fn render_page(&mut self, ix: usize, window: &mut Window, _cx: &mut Context<Self>) -> AnyElement {
        let Some(&(pw, ph)) = self.sizes.get(ix) else { return div().into_any_element() };
        // as wide as the view (the preview pane is narrower than its window), the window until the view has been painted
        let (width, height) = match self.size.get() {
            (w, h) if w > 0. => (w, h),
            _ => (f32::from(window.bounds().size.width), 0.),
        };
        let room = (width - 2.0 * self.pad, (self.whole_pages && height > 0.).then(|| height - 2.0 * self.pad));
        let w = page_width(room, (pw, ph));
        let h = w * ph / pw.max(1.0);
        let scale = window.scale_factor();
        let want = (((w * scale) / WIDTH_STEP).ceil() * WIDTH_STEP) as u32;
        let page = ix as u32;
        let have = self.images.get(&page).map(|(width, img)| (*width, img.clone()));
        if have.as_ref().is_none_or(|(width, _)| *width != want) && !self.pending.contains(&(page, want)) {
            self.pending.insert((page, want));
            if let Some(req) = &self.req {
                let _ = req.send((page, want));
            }
        }
        div()
            .w_full()
            .flex()
            .justify_center()
            .pt(px(if ix == 0 { self.pad } else { 0. }))
            .pb(px(if ix + 1 == self.sizes.len() { self.pad } else { GAP }))
            .child(
                div()
                    .w(px(w))
                    .h(px(h))
                    .bg(gpui_kit::rgb(0xFFFFFF))
                    .shadow_md()
                    // an older, smaller render stretches until the sharp one arrives
                    .when_some(have, |d, (_, img)| d.child(gpui_kit::img(img).size_full())),
            )
            .into_any_element()
    }
}

impl Render for PdfView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(e) = &self.error {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Icon::new(L::File).size(px(40.)))
                .child(div().max_w(px(420.)).text_center().child(e.clone()))
                .into_any_element();
        }
        if self.req.is_none() {
            return div().size_full().flex().items_center().justify_center().bg(self.bg).text_sm().child(t!("Opening…")).into_any_element();
        }
        let size = self.size.clone();
        div()
            .size_full()
            .relative()
            .bg(self.bg)
            // the view's own size, for the pages (a changed size lays them out again)
            .child(
                canvas(
                    move |bounds, window, _| {
                        let now = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        let was = size.get();
                        if (was.0 - now.0).abs() > 0.5 || (was.1 - now.1).abs() > 0.5 {
                            size.set(now);
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(list(self.list.clone(), cx.processor(|this, ix, window, cx| this.render_page(ix, window, cx))).size_full())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::page_width;

    const A4: (f32, f32) = (595.0, 842.0);

    #[test]
    fn a_page_is_as_wide_as_the_room() {
        assert_eq!(page_width((179.0, None), A4), 179.0);
        // a tall narrow pane: the width decides
        assert_eq!(page_width((179.0, Some(404.0)), A4), 179.0);
    }

    #[test]
    fn a_wide_low_room_shows_the_whole_page() {
        // the pane at the bottom: 600 wide, 200 high; the page as wide as the room would show only its top
        let w = page_width((600.0, Some(200.0)), A4);
        assert!((w - 200.0 * 595.0 / 842.0).abs() < 0.01, "{w}");
        // a landscape page in the same room
        let w = page_width((600.0, Some(200.0)), (842.0, 595.0));
        assert!((w - 200.0 * 842.0 / 595.0).abs() < 0.01, "{w}");
    }

    #[test]
    fn a_small_page_is_not_blown_up_past_twice_its_size() {
        assert_eq!(page_width((2000.0, None), (100.0, 100.0)), 200.0);
    }
}
