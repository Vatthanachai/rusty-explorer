//! Updates through Velopack, as on Windows (rf-app's installer.rs): the same GitHub releases,
//! the `osx` channel (releases.osx.json). A copy that Velopack did not pack (this repository's
//! releases, a build from macos/build.sh) does not update itself: it asks GitHub for the newest
//! release and offers its page (as rf-app's release_check.rs does). The Swift side sends that
//! request; what is asked and what the answer means is decided here.

use std::sync::Mutex;

use velopack::sources::GithubSource;
use velopack::{UpdateCheck, UpdateInfo, UpdateManager, VelopackApp};

const REPO: &str = "https://github.com/Vatthanachai/rusty-explorer";

/// What the last check found.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum UpdateState {
    /// Not packed by Velopack: it cannot update itself, GitHub is asked instead (`release_check_answer`).
    NotInstalled,
    UpToDate,
    /// A newer release is out, to be installed by hand: its page on GitHub.
    Available { version: String, page: String },
    /// Downloaded and waiting for a restart: the new version.
    Ready { version: String },
    Failed { message: String },
}

/// The downloaded update, kept for the restart.
static PENDING: Mutex<Option<UpdateInfo>> = Mutex::new(None);

/// First thing the app does: Velopack's hooks run here, and an update downloaded before is
/// applied as the app starts (it then starts again on the new version).
#[uniffi::export]
pub fn updates_startup() {
    VelopackApp::build().set_auto_apply_on_startup(true).run();
}

/// Whether a version is a beta ("0.9.8-beta.1"; build metadata after "+" does not count).
pub(crate) fn is_beta(version: &str) -> bool {
    version.split('+').next().unwrap_or("").contains('-')
}

/// Which versions are offered as updates (Settings › About).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UpdateChannel {
    Release,
    Beta,
}

/// Whether beta versions are offered to this copy, as on Windows (installer::takes_betas): the channel the user chose decides,
/// also on a copy that is a beta. With none chosen, `old_switch` (the setting from before the channels) asks for them, and so
/// does a copy that is a beta itself.
#[uniffi::export]
pub fn channel_takes_betas(channel: Option<UpdateChannel>, old_switch: bool, version: String) -> bool {
    match channel {
        Some(channel) => channel == UpdateChannel::Beta,
        None => old_switch || is_beta(&version),
    }
}

/// Where GitHub is asked. For releases only it is asked for the newest one: in the list of the last twenty a release has no place
/// once twenty betas came after it.
#[uniffi::export]
pub fn release_check_address(betas: bool) -> String {
    let what = if betas { "/releases?per_page=20" } else { "/releases/latest" };
    REPO.replace("https://github.com/", "https://api.github.com/repos/") + what
}

/// The most of an answer that is read: twenty releases with long notes are far below it.
const ANSWER_MAX: usize = 8 * 1024 * 1024;

/// What GitHub's answer to [`release_check_address`] means for a copy of the version `current`.
#[uniffi::export]
pub fn release_check_answer(status: u16, body: Vec<u8>, current: String, betas: bool) -> UpdateState {
    if status != 200 {
        return UpdateState::Failed { message: format!("GitHub {status}") };
    }
    let answer = if body.len() <= ANSWER_MAX { serde_json::from_slice(&body).ok() } else { None };
    // (the newest release alone comes as one object)
    let list = match answer {
        Some(serde_json::Value::Array(list)) => list,
        Some(one @ serde_json::Value::Object(_)) => vec![one],
        _ => return UpdateState::Failed { message: "GitHub".to_string() },
    };
    match newest(&list, &current, betas) {
        Some((version, page)) => UpdateState::Available { version, page },
        None => UpdateState::UpToDate,
    }
}

/// The newest release that is newer than `current`, and its page: drafts never, pre-releases only with `betas`.
fn newest(list: &[serde_json::Value], current: &str, betas: bool) -> Option<(String, String)> {
    let mut best: Option<(String, String)> = None;
    for r in list {
        if r["draft"].as_bool().unwrap_or(false) || (r["prerelease"].as_bool().unwrap_or(false) && !betas) {
            continue;
        }
        let Some(tag) = r["tag_name"].as_str() else { continue };
        let version = tag.trim().trim_start_matches('v');
        // (it is shown to the user: only what a version is made of)
        if version.is_empty() || version.len() > 40 || !version.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c)) {
            continue;
        }
        if !newer(version, best.as_ref().map_or(current, |(v, _)| v)) {
            continue;
        }
        // (the page is opened in the browser: nothing but this repository's releases)
        let releases = format!("{REPO}/releases");
        let page = r["html_url"].as_str().filter(|u| u.starts_with(&format!("{releases}/"))).map(str::to_string).unwrap_or(releases);
        best = Some((version.to_string(), page));
    }
    best
}

/// Whether version `a` is newer than `b` (rf-app's installer::newer_than_waiting): the numbers first, then a release beats a
/// pre-release of the same numbers, then the pre-releases by their numbers.
fn newer(a: &str, b: &str) -> bool {
    fn split(v: &str) -> (Vec<u64>, Option<Vec<u64>>) {
        let v = v.trim().trim_start_matches('v').split('+').next().unwrap_or("");
        let (core, pre) = match v.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (v, None),
        };
        let nums = |s: &str| s.split(['.', '-']).map(|p| p.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect::<Vec<u64>>();
        let mut c = nums(core);
        c.resize(3, 0);
        (c, pre.map(nums))
    }
    let ((ac, ap), (bc, bp)) = (split(a), split(b));
    if ac != bc {
        return ac > bc;
    }
    match (ap, bp) {
        (None, Some(_)) => true,
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn manager(betas: bool) -> Option<UpdateManager> {
    UpdateManager::new(GithubSource::new(REPO, None, betas), None, None).ok()
}

/// The installed version as Velopack knows it, or None for a copy it did not pack.
#[uniffi::export]
pub fn installed_version() -> Option<String> {
    UpdateManager::new(GithubSource::new(REPO, None, false), None, None).ok().map(|m| m.get_current_version_as_string())
}

/// Whether the delta packages are less to download than the full one (see rf-app's
/// installer::deltas_are_the_smaller_download for why Velopack's own choice is not kept).
pub(crate) fn deltas_are_the_smaller_download(deltas: &[u64], full: u64) -> bool {
    let sum = deltas.iter().fold(0u64, |all, one| all.saturating_add(*one));
    !deltas.is_empty() && sum < full
}

/// Looks for a newer version and downloads it. Blocks: call it off the main thread.
#[uniffi::export]
pub fn update_check(betas: bool) -> UpdateState {
    let Some(um) = manager(betas) else { return UpdateState::NotInstalled };
    if let Some(ready) = um.get_update_pending_restart() {
        return UpdateState::Ready { version: ready.Version };
    }
    match um.check_for_updates() {
        Ok(UpdateCheck::UpdateAvailable(mut info)) => {
            let deltas: Vec<u64> = info.DeltasToTarget.iter().map(|a| a.Size).collect();
            if !deltas.is_empty() && !deltas_are_the_smaller_download(&deltas, info.TargetFullRelease.Size) {
                info.DeltasToTarget.clear();
                info.BaseRelease = None;
            }
            let version = info.TargetFullRelease.Version.clone();
            match um.download_updates(&info, None) {
                Ok(()) => {
                    *PENDING.lock().unwrap() = Some(*info);
                    UpdateState::Ready { version }
                }
                Err(e) => UpdateState::Failed { message: e.to_string() },
            }
        }
        Ok(_) => UpdateState::UpToDate,
        Err(e) => UpdateState::Failed { message: e.to_string() },
    }
}

/// Applies the downloaded update once the app has quit, and starts the new version. The app
/// should quit right after this returns true.
#[uniffi::export]
pub fn update_apply_and_restart() -> bool {
    let Some(um) = manager(false) else { return false };
    let asset = match PENDING.lock().unwrap().clone() {
        Some(info) => info.TargetFullRelease.clone(),
        None => match um.get_update_pending_restart() {
            Some(a) => a,
            None => return false,
        },
    };
    um.wait_exit_then_apply_updates(&asset, false, true, Vec::<String>::new()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn betas_and_deltas_are_told_apart() {
        assert!(is_beta("0.9.8-beta.1"));
        assert!(!is_beta("0.9.8"));
        assert!(!is_beta("0.9.8+abc"));
        assert!(deltas_are_the_smaller_download(&[10, 10], 39));
        assert!(!deltas_are_the_smaller_download(&[10, 10, 10, 10], 39));
        assert!(!deltas_are_the_smaller_download(&[], 39));
        // a build from build.sh is not a Velopack install
        assert_eq!(update_check(false), UpdateState::NotInstalled);
    }

    #[test]
    fn the_chosen_channel_decides_about_betas() {
        for version in ["1.3.0", "1.3.0-beta.1"] {
            for old in [false, true] {
                assert!(!channel_takes_betas(Some(UpdateChannel::Release), old, version.into()));
                assert!(channel_takes_betas(Some(UpdateChannel::Beta), old, version.into()));
            }
        }
        assert!(!channel_takes_betas(None, false, "1.3.0".into()));
        assert!(channel_takes_betas(None, true, "1.3.0".into()), "the switch from before the channels");
        assert!(channel_takes_betas(None, false, "1.3.0-beta.1".into()), "a beta takes the next beta");
        assert!(release_check_address(false).ends_with("/repos/Vatthanachai/rusty-explorer/releases/latest"));
        assert!(release_check_address(true).contains("api.github.com/repos/Vatthanachai/rusty-explorer/releases?"));
    }

    fn release(tag: &str, beta: bool) -> String {
        format!(r#"{{"tag_name":"{tag}","prerelease":{beta},"draft":false,"html_url":"{REPO}/releases/tag/{tag}"}}"#)
    }

    fn answer(body: &str, current: &str, betas: bool) -> UpdateState {
        release_check_answer(200, body.as_bytes().to_vec(), current.into(), betas)
    }

    fn offered(version: &str) -> UpdateState {
        UpdateState::Available { version: version.into(), page: format!("{REPO}/releases/tag/v{version}") }
    }

    #[test]
    fn the_newest_release_of_the_channel_is_offered() {
        let list = format!("[{},{},{}]", release("v1.3.0-beta.2", true), release("v1.3.0-beta.10", true), release("v1.2.5", false));
        assert_eq!(answer(&list, "1.2.5", true), offered("1.3.0-beta.10"));
        assert_eq!(answer(&list, "1.2.5", false), UpdateState::UpToDate);
        assert_eq!(answer(&list, "1.3.0-beta.1", false), UpdateState::UpToDate, "neither the next beta nor an older release");
        assert_eq!(answer(&list, "1.3.0-beta.10", true), UpdateState::UpToDate);
        // the newest release alone, as `/releases/latest` answers
        assert_eq!(answer(&release("v1.3.0", false), "1.3.0-beta.1", false), offered("1.3.0"));
        assert_eq!(answer(&release("v1.3.0", false), "1.3.0", false), UpdateState::UpToDate);
        assert_eq!(answer(&release("v1.4.0", false).replace("\"draft\":false", "\"draft\":true"), "1.3.0", true), UpdateState::UpToDate);
    }

    #[test]
    fn a_broken_answer_is_a_failure_and_opens_nothing_else() {
        for body in ["", "null", "12", "\"v9\"", "[{", "\u{0}"] {
            assert!(matches!(answer(body, "1.0.0", true), UpdateState::Failed { .. }), "{body:?}");
        }
        assert_eq!(release_check_answer(404, b"{}".to_vec(), "1.0.0".into(), false), UpdateState::Failed { message: "GitHub 404".into() });
        assert!(matches!(release_check_answer(200, vec![b' '; ANSWER_MAX + 1], "1.0.0".into(), true), UpdateState::Failed { .. }));
        // entries that are no releases are passed over
        assert_eq!(answer(r#"[1,null,{},{"tag_name":7},{"tag_name":""},{"tag_name":"v9 <b>"}]"#, "1.0.0", true), UpdateState::UpToDate);
        // a page elsewhere is not opened
        let elsewhere = r#"{"tag_name":"v9.0.0","html_url":"https://example.com/releases/"}"#;
        assert_eq!(answer(elsewhere, "1.0.0", false), UpdateState::Available { version: "9.0.0".into(), page: format!("{REPO}/releases") });
        assert!(!newer("99999999999999999999999.0", "1.0"), "a number too large counts as 0");
    }
}
