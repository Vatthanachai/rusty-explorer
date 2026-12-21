//! rf-win's `rotate`: turning a picture without decoding it (Windows' imaging component rewrites a JPEG's orientation). Not on Linux
//! yet: the row is not offered.

use std::path::Path;

pub fn can_rotate(_p: &Path) -> bool {
    false
}

pub fn rotate(_path: &Path, _clockwise: bool) -> anyhow::Result<()> {
    anyhow::bail!("turning a picture is not on Linux yet")
}
