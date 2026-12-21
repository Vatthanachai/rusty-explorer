//! Velopack's names where Velopack is not (Linux: docs/linux-plan.th.md, steps 5 and 6). A Linux build is not installed or updated by
//! Velopack yet, so the update manager can't be made and `installer` says the copy was not installed by it: no checks, no downloads.
//! The other names exist so `installer` reads the same on both systems; nothing reaches them.

#![allow(non_snake_case, dead_code)]

pub mod sources {
    /// Where updates would come from.
    pub struct GithubSource;

    impl GithubSource {
        pub fn new(_repo: &str, _token: Option<&str>, _prerelease: bool) -> GithubSource {
            GithubSource
        }
    }
}

/// One release package.
#[derive(Clone, Debug, Default)]
pub struct VelopackAsset {
    pub Version: String,
    pub Size: u64,
}

/// What a check found.
#[derive(Clone, Debug, Default)]
pub struct UpdateInfo {
    pub TargetFullRelease: VelopackAsset,
    pub BaseRelease: Option<VelopackAsset>,
    pub DeltasToTarget: Vec<VelopackAsset>,
}

pub enum UpdateCheck {
    RemoteIsEmpty,
    NoUpdateAvailable,
    UpdateAvailable(Box<UpdateInfo>),
}

/// Never made: [`UpdateManager::new`] always fails, so the methods are never reached.
#[derive(Clone)]
pub struct UpdateManager {
    never: std::convert::Infallible,
}

impl UpdateManager {
    pub fn new(_source: sources::GithubSource, _options: Option<()>, _locator: Option<()>) -> Result<UpdateManager, String> {
        Err("not installed by Velopack".into())
    }

    pub fn get_current_version_as_string(&self) -> String {
        match self.never {}
    }

    pub fn get_update_pending_restart(&self) -> Option<VelopackAsset> {
        match self.never {}
    }

    pub fn check_for_updates(&self) -> Result<UpdateCheck, String> {
        match self.never {}
    }

    pub fn download_updates(&self, _info: &UpdateInfo, _progress: Option<std::sync::mpsc::Sender<i16>>) -> Result<(), String> {
        match self.never {}
    }

    pub fn wait_exit_then_apply_updates(&self, _asset: &VelopackAsset, _silent: bool, _restart: bool, _args: Vec<String>) -> Result<(), String> {
        match self.never {}
    }
}
