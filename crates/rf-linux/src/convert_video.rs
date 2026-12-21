//! rf-win's `convert_video`: a video turned into another video, a GIF, its sound or one of its frames, by Windows' Media Foundation.
//! Linux has no such engine in this app yet (docs/linux-plan.th.md): the Convert menu offers no video targets there, and a job that
//! comes anyway (from the command line) says so.

use anyhow::Result;
use rf_convert::video::VideoJob;

/// How a conversion reports how far it is.
pub trait Reporter {
    /// How far the work is (0 to 1). `false` asks the work to stop.
    fn progress(&mut self, done: f64) -> bool;
    /// Something that did not stop the work but the user should know.
    fn note(&mut self, _what: &str) {}
}

/// The stop of a conversion the caller asked for.
#[derive(Debug)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("stopped")
    }
}

impl std::error::Error for Stopped {}

pub fn run(_job: &VideoJob, _rep: &mut dyn Reporter) -> Result<()> {
    anyhow::bail!("converting videos is not on Linux yet")
}

/// No encoder of Windows' to ask about.
pub fn encoders() -> rf_convert::Encoders {
    rf_convert::Encoders { hevc: false, mp3: false }
}

pub fn encoders_cached() -> rf_convert::Encoders {
    encoders()
}
