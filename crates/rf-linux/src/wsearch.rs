//! rf-win's `wsearch`: searching through Windows Search's index. The Linux desktops' indexers (GNOME's LocalSearch, KDE's Baloo) are
//! not asked yet: no folder counts as indexed, so the search walks the folder itself.

use std::path::Path;

use crate::search::SearchHit;

pub fn is_indexed(_root: &Path) -> bool {
    false
}

pub fn search(
    _root: &Path,
    _query: &str,
    _max_results: usize,
    _cancelled: &dyn Fn() -> bool,
    _on_batch: &mut dyn FnMut(Vec<SearchHit>),
) -> anyhow::Result<usize> {
    anyhow::bail!("no search index on Linux")
}
