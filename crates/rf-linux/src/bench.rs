//! rf-win's `bench`: Settings › Speed test, which starts other file managers, finds their windows and photographs them with Win32
//! until they settle. Under Wayland a program can neither find nor photograph another one's window, so the page is not listed on
//! Linux (settings_nav) and these answer "nothing here"; the types are rf-win's, because rf-app keeps and reads saved results with them.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AppKind {
    Rustyfiles,
    Explorer,
    Files,
    FilePilot,
    Arke,
    ExplorerPlusPlus,
    DoubleCommander,
    Sigma,
}

impl AppKind {
    pub fn name(self) -> &'static str {
        match self {
            AppKind::Rustyfiles => "Rusty Explorer",
            AppKind::Explorer => "File Explorer",
            AppKind::Files => "Files",
            AppKind::FilePilot => "File Pilot",
            AppKind::Arke => "Arke",
            AppKind::ExplorerPlusPlus => "Explorer++",
            AppKind::DoubleCommander => "Double Commander",
            AppKind::Sigma => "Sigma File Manager",
        }
    }

    pub fn titles_its_folder(self) -> bool {
        !matches!(self, AppKind::DoubleCommander | AppKind::Sigma)
    }

    pub fn opens_a_folder(self) -> bool {
        self != AppKind::Sigma
    }
}

/// An app that can be measured: how to start it with a folder.
#[derive(Debug, Clone)]
pub struct App {
    pub kind: AppKind,
    pub exe: PathBuf,
    pub env: Vec<(String, String)>,
}

/// No other file manager is measured here.
pub fn detect() -> Vec<App> {
    Vec::new()
}

/// One app opening one folder.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct OpenResult {
    pub settled_ms: f64,
    pub window_ms: f64,
    pub cpu_ms: f64,
    pub ram: u64,
    pub peak_ram: u64,
    #[serde(default)]
    pub private: u64,
    #[serde(default)]
    pub private_ws: u64,
    pub shared: bool,
    pub timed_out: bool,
    pub changes: Vec<f64>,
    pub process: String,
}

fn not_here() -> anyhow::Error {
    anyhow::anyhow!("the speed test is not on Linux")
}

pub fn measure_open(_app: &App, _folder: &Path, _timeout: Duration, _cancel: &AtomicBool) -> anyhow::Result<OpenResult> {
    Err(not_here())
}

/// No test windows are ever opened.
pub fn close_test_windows() -> usize {
    0
}

pub fn shell_copy_quiet(_sources: &[PathBuf], _dest_dir: &Path) -> anyhow::Result<()> {
    Err(not_here())
}

// (kept with the results, as on Windows)
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Machine {
    pub cpu: String,
    pub cores: u32,
    pub ram_gb: u32,
    pub windows: String,
    pub disk: String,
}

/// Only the core count: the rest is read from the registry on Windows and is not shown on Linux.
pub fn machine(_test_dir: &Path) -> Machine {
    Machine {
        cpu: String::new(),
        cores: std::thread::available_parallelism().map_or(0, |n| n.get() as u32),
        ram_gb: 0,
        windows: String::new(),
        disk: String::new(),
    }
}

/// What a step run inside this process cost.
#[derive(Debug, Clone, Copy)]
pub struct InProcess {
    pub ms: f64,
    pub cpu_ms: f64,
    pub extra_mb: f64,
}

/// Runs `f` and reports only its time: CPU and memory are not measured here.
pub fn measure_in_process<T>(f: impl FnOnce() -> T) -> (T, InProcess) {
    let t = Instant::now();
    let out = f();
    (out, InProcess { ms: t.elapsed().as_secs_f64() * 1000.0, cpu_ms: 0.0, extra_mb: 0.0 })
}

/// A picture to share.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
}

/// No result card: the page that makes one is not shown.
pub fn render_card(_svg: &str, _scale: f32, _fonts: &'static [&'static [u8]]) -> anyhow::Result<Picture> {
    Err(not_here())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_measured() {
        assert!(detect().is_empty());
        let app = App { kind: AppKind::Rustyfiles, exe: PathBuf::from("/bin/true"), env: Vec::new() };
        assert!(measure_open(&app, Path::new("/tmp"), Duration::from_secs(1), &AtomicBool::new(false)).is_err());
        assert_eq!(close_test_windows(), 0);
        let (v, cost) = measure_in_process(|| 7);
        assert_eq!(v, 7);
        assert!(cost.ms >= 0.0);
    }
}
