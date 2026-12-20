//! On Windows some thumbnails and icons are made by another program's code loaded into ours, and those are asked for in a helper
//! process. Linux loads nobody's code for them (see `thumb_os`), so no file is one of those.

use std::path::Path;

pub fn made_here(_path: &Path) -> bool {
    false
}

pub fn icon_by_others(_path: &Path) -> bool {
    false
}
