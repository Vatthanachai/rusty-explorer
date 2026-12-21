//! rf-win's `neighbours`: telling a packaged Windows app (Photos, Media Player) the folder's order, so its Previous and Next walk the
//! folder as the list does. The desktop has no such request: no file opens in such an app, and the helper process is never started.

use std::path::Path;

pub fn opens_in_packaged_app(_path: &Path) -> bool {
    false
}

pub fn walks_its_neighbours(_aumid: &str) -> bool {
    false
}

pub fn is_packaged_progid(_progid: &str) -> bool {
    false
}

pub fn sort_property(_key: rf_core::sort::SortKey) -> &'static str {
    ""
}

/// The helper's argument, so a process started with it (from a Windows build's habit) ends at once instead of opening a window.
pub const ARG: &str = "--open-with-folder";

pub fn launch(_path: &Path, _property: &str, _ascending: bool) -> anyhow::Result<()> {
    anyhow::bail!("no packaged apps on Linux")
}

pub fn helper_main() -> i32 {
    1
}

pub fn launch_in_this_process(_path: &Path, _property: &str, _ascending: bool) -> anyhow::Result<()> {
    anyhow::bail!("no packaged apps on Linux")
}
