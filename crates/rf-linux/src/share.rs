//! rf-win's `share`: Windows' share sheet. The Linux desktops have no common one: preparing the items says so, and nothing is shown.

use std::path::PathBuf;

/// The items of a sheet; never made on Linux.
pub struct Prepared {
    never: std::convert::Infallible,
}

pub fn prepare(_paths: &[PathBuf]) -> anyhow::Result<Prepared> {
    anyhow::bail!("Linux has no share sheet")
}

pub fn show(_hwnd: isize, items: Prepared, _title: &str) -> anyhow::Result<()> {
    match items.never {}
}
