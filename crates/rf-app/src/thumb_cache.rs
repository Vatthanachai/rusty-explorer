//! The settings block of the thumbnail cache and the glue between the caches and it.
//!
//! WHAT THE CACHE IS: `image_cache::ImageCache` keeps decoded thumbnails and per-file / per-type
//! icons in MEMORY, least recently used out first once a byte budget is passed. There can be
//! several such caches (one per workspace window, the quick-search popup, the desktop view, the
//! preview windows share one); each tells this module how much it holds through a pair of
//! counters, so "how big is it now" is two atomic loads per cache: nothing is walked or read from
//! a disk, and nothing waits.
//!
//! THE DISK PART: finished thumbnails are also kept in files of rustyfiles' own under its data
//! folder (`rf_win::thumb_disk`, written and read by the thumbnail workers, never on the interface
//! thread), so that a folder opened again, or after a restart, reads its pictures instead of making
//! them. This module only shows it: the switch, its limit, its size as the last background look found
//! it, and the clear, which hands the deleting to a thread of its own.
//!
//! WHAT IT IS NOT: Windows' own thumbnail cache (the shell's database files in the user's Explorer folder) is
//! asked for pictures through the shell like any program does; its database files are never opened,
//! measured, emptied or deleted here. "Önbelleği temizle" empties the memory caches and our own
//! thumbnail files; it touches nothing of Windows'.
//!
//! The memory limit is a setting (`thumb_cache_mb`, absent from the settings file while it is the default
//! 64 MB), applied to each cache, so the total can be that much per cache that exists (the page
//! says so, and shows how many caches it adds up). The rule that turns the setting into a budget,
//! and which pictures go over it, is `rf_core::thumbcache`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::assets::IconName as L;
use gpui_kit::*;
use rf_core::thumbcache;

use crate::image_cache::ImageCache;
use crate::select_box::{Choice, select_box};
use crate::settings::Settings;
use crate::settings_view::{button, card, switch};
use crate::t;
use crate::theme::Palette;

/// What one cache holds: the bytes it charges and how many pictures it tracks.
#[derive(Default)]
pub struct CacheStats {
    bytes: AtomicUsize,
    images: AtomicUsize,
}

impl CacheStats {
    pub fn set(&self, bytes: usize, images: usize) {
        self.bytes.store(bytes, Ordering::Relaxed);
        self.images.store(images, Ordering::Relaxed);
    }
}

/// What "clear" removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cleared {
    pub images: usize,
    pub bytes: usize,
}

/// The caches that exist (weakly: a closed window's cache drops out) and the last clear's result.
#[derive(Default)]
struct Registry {
    caches: Vec<(WeakEntity<ImageCache>, Arc<CacheStats>)>,
    last_clear: Option<Cleared>,
    tracing: bool,
    /// The shared limit is to be looked at after the current update (`schedule_shared_limit`).
    limit_pending: bool,
}
impl Global for Registry {}

pub fn register(cache: WeakEntity<ImageCache>, stats: Arc<CacheStats>, cx: &mut App) {
    let start_trace = {
        let r = cx.default_global::<Registry>();
        r.caches.retain(|(w, _)| w.upgrade().is_some());
        r.caches.push((cache, stats));
        if crate::preview_trace::on() && !r.tracing {
            r.tracing = true;
            true
        } else {
            false
        }
    };
    if start_trace {
        cx.spawn(async move |cx| {
            let mut last = (usize::MAX, 0, 0, 0, 0, 0, 0, 0);
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
                cx.update(|cx| {
                    let (charged, ready, caches) = totals(cx);
                    let live: Vec<Entity<ImageCache>> = cx
                        .try_global::<Registry>()
                        .map(|r| r.caches.iter().filter_map(|(w, _)| w.upgrade()).collect())
                        .unwrap_or_default();
                    let mut seen = std::collections::HashSet::new();
                    let mut uniq_cache_bytes = 0usize;
                    for c in &live {
                        uniq_cache_bytes += c.read(cx).unique_ready_bytes(&mut seen);
                    }
                    let uniq_cache_imgs = seen.len();
                    let (shared_bytes, shared_imgs, extra_shared) = crate::image_cache::shared_thumbs_stats(&mut seen);
                    let uniq_all = uniq_cache_bytes + extra_shared;
                    let snap = (caches, charged, ready, uniq_cache_bytes, uniq_cache_imgs, shared_bytes, shared_imgs, uniq_all);
                    if snap != last {
                        last = snap;
                        crate::preview_trace::mark(&format!(
                            "thumb-stats caches={caches} charged_bytes={charged} ready_images={ready} unique_cache_bytes={uniq_cache_bytes} unique_cache_images={uniq_cache_imgs} shared_bytes={shared_bytes} shared_images={shared_imgs} unique_all_bytes={uniq_all}"
                        ));
                    }
                });
            }
        })
        .detach();
    }
}

/// Whether the limit is one for all windows together (`Settings::thumb_cache_shared`).
pub fn shared(cx: &App) -> bool {
    cx.try_global::<Settings>().is_some_and(|s| s.thumb_cache_shared)
}

/// Asks for [`enforce_shared_limit`] after the current update, once however many caches ask in it. Nothing when the limit is
/// each window's own.
pub fn schedule_shared_limit(cx: &mut App) {
    if !shared(cx) {
        return;
    }
    let r = cx.default_global::<Registry>();
    if r.limit_pending {
        return;
    }
    r.limit_pending = true;
    // (after the update: the cache that asked is being updated, and could not be read or changed from here)
    cx.defer(|cx| {
        cx.default_global::<Registry>().limit_pending = false;
        enforce_shared_limit(cx);
    });
}

/// The limit for all windows together (issue 1342). Each window's cache keeps to the limit on its own as before; this takes the
/// pictures of all of them, and those the next window is to start with (`SHARED_THUMBS`), as one: a picture held by several counts
/// once and goes from all of them, else the memory would stay. Which go is `rf_core::thumbcache::shared_victims`: first those no
/// window holds, then the least recently used on the one clock, never what a window drew last. Memory only, like the rest; it walks
/// the pictures held (a few thousand at most) and only when the windows' charges together pass the limit.
pub fn enforce_shared_limit(cx: &mut App) {
    use std::collections::{HashMap, HashSet};
    use thumbcache::SharedPicture;
    if !shared(cx) {
        return;
    }
    let budget = budget(cx);
    let live: Vec<Entity<ImageCache>> = match cx.try_global::<Registry>() {
        Some(r) => r.caches.iter().filter_map(|(w, _)| w.upgrade()).collect(),
        None => return,
    };
    let shared_held = crate::image_cache::shared_thumbs_entries();
    // (what the windows are charged plus the next-window cache is never less than the memory the pictures take: within the
    // limit, nothing to walk)
    let (charged, _, _) = totals(cx);
    if charged + shared_held.iter().map(|(_, b)| *b).sum::<usize>() <= budget {
        return;
    }
    let keep = thumbcache::protected_bytes(budget, live.len());
    // picture → (newest use, bytes, protected, the caches and keys holding it)
    let mut pictures: HashMap<usize, (u64, usize, bool, Vec<(usize, u64)>)> = HashMap::new();
    for (ci, c) in live.iter().enumerate() {
        let mut held = c.read(cx).ready_pictures();
        held.sort_unstable_by(|a, b| b.1.cmp(&a.1));
        let mut newest = 0usize;
        for (key, tick, bytes, id) in held {
            let protect = newest < keep;
            newest += bytes;
            let p = pictures.entry(id).or_insert((0, bytes, false, Vec::new()));
            p.0 = p.0.max(tick);
            p.2 |= protect;
            p.3.push((ci, key));
        }
    }
    for (id, bytes) in shared_held {
        pictures.entry(id).or_insert((0, bytes, false, Vec::new()));
    }
    let list: Vec<SharedPicture> =
        pictures.iter().map(|(&id, &(last_use, bytes, protected, _))| SharedPicture { id, last_use, bytes, protected }).collect();
    let total: usize = list.iter().map(|p| p.bytes).sum();
    let victims = thumbcache::shared_victims(&list, total, budget);
    if victims.is_empty() {
        return;
    }
    let mut per_cache: Vec<Vec<u64>> = vec![Vec::new(); live.len()];
    let mut freed = 0usize;
    let gone: HashSet<usize> = victims.iter().copied().collect();
    for id in &victims {
        if let Some((_, bytes, _, holders)) = pictures.get(id) {
            freed += bytes;
            for &(ci, key) in holders {
                per_cache[ci].push(key);
            }
        }
    }
    crate::image_cache::forget_shared_thumbs(&gone);
    for (c, keys) in live.iter().zip(per_cache) {
        if !keys.is_empty() {
            c.update(cx, |c, cx| c.drop_pictures(&keys, cx));
        }
    }
    if crate::preview_trace::on() {
        crate::preview_trace::mark(&format!("thumb-shared-limit total={total} budget={budget} freed_bytes={freed} freed_images={}", victims.len()));
    }
}

/// The byte budget a cache works with (the default when there is no setting yet, e.g. in a process
/// that has no settings global).
pub fn budget(cx: &App) -> usize {
    thumbcache::budget_bytes(cx.try_global::<Settings>().and_then(|s| s.thumb_cache_mb))
}

/// (bytes charged, pictures tracked, caches alive) over every cache.
pub fn totals(cx: &App) -> (usize, usize, usize) {
    let Some(r) = cx.try_global::<Registry>() else { return (0, 0, 0) };
    r.caches.iter().filter(|(w, _)| w.upgrade().is_some()).fold((0, 0, 0), |(b, i, n), (_, s)| {
        (b + s.bytes.load(Ordering::Relaxed), i + s.images.load(Ordering::Relaxed), n + 1)
    })
}

/// (pixel bytes, pictures) that all windows and the next-window cache hold, each picture once: what the shared limit counts.
fn unique_held(cx: &App) -> (usize, usize) {
    let live: Vec<Entity<ImageCache>> = match cx.try_global::<Registry>() {
        Some(r) => r.caches.iter().filter_map(|(w, _)| w.upgrade()).collect(),
        None => return (0, 0),
    };
    let mut seen = std::collections::HashSet::new();
    let mut bytes = 0usize;
    for c in &live {
        bytes += c.read(cx).unique_ready_bytes(&mut seen);
    }
    let (_, _, extra) = crate::image_cache::shared_thumbs_stats(&mut seen);
    (bytes + extra, seen.len())
}

/// Empties every cache. Only memory: see the module comment.
pub fn clear_all(cx: &mut App) -> Cleared {
    let live: Vec<Entity<ImageCache>> = match cx.try_global::<Registry>() {
        Some(r) => r.caches.iter().filter_map(|(w, _)| w.upgrade()).collect(),
        None => Vec::new(),
    };
    let mut total = Cleared { images: 0, bytes: 0 };
    for c in live {
        let (images, bytes) = c.update(cx, |c, cx| c.clear_all(cx));
        total.images += images;
        total.bytes += bytes;
    }
    cx.default_global::<Registry>().last_clear = Some(total);
    // our own thumbnail files too (on a thread of its own: there can be tens of thousands)
    rf_win::thumb_disk::clear_async(crate::settings::local_data_dir().map(|d| d.join("thumbcache")));
    total
}

/// The settings cards: the limit, and the size now with the clear button.
pub fn cards(p: &Palette, s: &Settings, cx: &App) -> Vec<AnyElement> {
    let current = thumbcache::limit_mb(s.thumb_cache_mb);
    let (mut bytes, mut images, caches) = totals(cx);
    if s.thumb_cache_shared {
        // (what the one limit is held to: a picture several windows show is in memory once)
        (bytes, images) = unique_held(cx);
    }
    let mut now = format!("{} {} · {}", images, t!("pictures"), rf_core::format::size(bytes as u64));
    if caches > 1 && !s.thumb_cache_shared {
        // (each window has its own cache with its own share of the limit: the sum can pass it)
        now = format!("{now} · {caches} {}", t!("caches in total"));
    }
    if let Some((files, disk_bytes)) = rf_win::thumb_disk::usage().filter(|_| s.thumb_disk_cache) {
        now = format!("{now}. {}: {} {} · {}", t!("On disk"), files, t!("files"), rf_core::format::size(disk_bytes));
    }
    if let Some(c) = cx.try_global::<Registry>().and_then(|r| r.last_clear) {
        now = format!("{now}. {}: {} {} · {}", t!("Last clear"), c.images, t!("pictures"), rf_core::format::size(c.bytes as u64));
    }
    let mut choices: Vec<u32> = thumbcache::CHOICES_MB.to_vec();
    if !choices.contains(&current) {
        // (a value written into the settings file by hand stays visible in the menu)
        choices.push(current);
        choices.sort_unstable();
    }
    let disk_on = s.thumb_disk_cache;
    let shared_on = s.thumb_cache_shared;
    let disk_current = thumbcache::disk_limit_mb(s.thumb_disk_mb);
    let mut disk_choices: Vec<u32> = thumbcache::DISK_CHOICES_MB.to_vec();
    if !disk_choices.contains(&disk_current) {
        disk_choices.push(disk_current);
        disk_choices.sort_unstable();
    }
    vec![
        card(
            p,
            L::Image,
            t!("Thumbnail cache"),
            Some(if cfg!(windows) { t!("Thumbnails and icons are kept in memory; the limit is for each window's own cache and when it is passed the least recently used go. Windows' own thumbnail cache is left alone.") } else { t!("Thumbnails and icons are kept in memory; the limit is for each window's own cache and when it is passed the least recently used go. The desktop's own thumbnail cache is left alone.") }),
            select_box("thumb-limit", p, format!("{current} MB"), move |_| {
                choices
                    .iter()
                    .map(|&mb| {
                        Choice::new(format!("{mb} MB"), mb == current, move |_, cx| {
                            crate::settings::update(cx, |s| s.thumb_cache_mb = thumbcache::setting_for(mb));
                        })
                    })
                    .collect()
            }),
        ),
        card(
            p,
            L::Image,
            t!("One limit for all windows"),
            Some(t!("When on, the limit applies to the caches of all windows together instead of to each window on its own; a picture several windows show counts once. Pictures of windows in the background go first.")),
            switch("thumb-shared", p, shared_on, move |_, cx| {
                crate::settings::update(cx, |s| s.thumb_cache_shared = !shared_on);
            }),
        ),
        card(
            p,
            L::HardDrive,
            t!("Also keep thumbnails on disk"),
            Some(t!("Thumbnails that are made are also written to rustyfiles' own folder; a folder opened a second time, or after a restart, reads them from there. A changed file is made again. Only speed changes.")),
            switch("thumb-disk", p, disk_on, move |_, cx| {
                crate::settings::update(cx, |s| s.thumb_disk_cache = !disk_on);
            }),
        ),
        card(
            p,
            L::HardDrive,
            t!("Limit of thumbnails on disk"),
            Some(t!("When it is passed the least recently used files are deleted.")),
            select_box("thumb-disk-limit", p, format!("{disk_current} MB"), move |_| {
                disk_choices
                    .iter()
                    .map(|&mb| {
                        Choice::new(format!("{mb} MB"), mb == disk_current, move |_, cx| {
                            crate::settings::update(cx, |s| s.thumb_disk_mb = thumbcache::disk_setting_for(mb));
                        })
                    })
                    .collect()
            }),
        ),
        card(
            p,
            L::Eraser,
            t!("In the cache now"),
            Some(now.as_str()),
            button("thumb-clear", p, t!("Clear cache"), |window, cx| {
                clear_all(cx);
                window.refresh();
            }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    /// The cache is memory only, and the clear must stay that way: none of the code that makes,
    /// measures or empties it may delete, create or open a file, or name Windows' thumbnail cache.
    #[test]
    fn the_cache_code_touches_no_file() {
        // (built from pieces so that this test does not contain what it forbids)
        let needles = [
            ["remove", "_file"].concat(),
            ["remove", "_dir"].concat(),
            ["std::", "fs"].concat(),
            ["fs", "::"].concat(),
            ["File::", "create"].concat(),
            ["File::", "open"].concat(),
            ["Open", "Options"].concat(),
            ["read", "_dir"].concat(),
            ["Create", "File"].concat(),
            ["Delete", "File"].concat(),
            ["SHFile", "Operation"].concat(),
            ["thumb", "cache_"].concat(),
            // the shell's thumbnail database folder, as a path would spell it in a string
            ["Windows", "\\\\", "Explorer"].concat(),
            ["Windows", "/", "Explorer"].concat(),
        ];
        for (name, src) in [("thumb_cache.rs", include_str!("thumb_cache.rs")), ("image_cache.rs", include_str!("image_cache.rs"))] {
            // (this test module names the needles; the code above it must not)
            let code = src.split("#[cfg(test)]").next().unwrap_or(src);
            for n in &needles {
                assert!(!code.contains(n.as_str()), "{name} contains {n}");
            }
        }
    }
}
