//! "Check for updates" for the builds this repository publishes (`.github/workflows/fork-release.yml`): they are built with
//! `no-app-updates`, so Velopack's updater (`installer`) is off in them, and their releases carry only a Setup.exe per architecture,
//! none of the feed files an in-place update needs. This asks the releases of [`crate::installer::REPO`] whether a newer version is
//! out and, if so, offers that release's Setup.exe for this PC's architecture (opened in the browser: the user runs it as they ran the
//! first one). Nothing is downloaded or installed by itself.
//!
//! One request to GitHub's API per check, off the interface thread, with a time limit: when the user presses the About page's button,
//! and at start only when "Check for a new version at start" is on (off by default: no request is made unless the user asks for it).
//! The request carries no more than the program's name and version.

use std::sync::Mutex;
use std::time::Duration;

/// A release newer than this copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// "1.1.7" (the tag without its "v").
    pub version: String,
    /// The release's page on GitHub.
    pub page: String,
    /// Its Setup.exe for this architecture, when the release has one.
    pub setup: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

pub fn state() -> State {
    STATE.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn set(s: State) {
    *STATE.lock().unwrap_or_else(|p| p.into_inner()) = s;
}

/// Whether this check is the one the About page shows: the builds without Velopack's updater, outside the Store (the Store updates its
/// edition).
pub fn applies() -> bool {
    !crate::installer::APP_UPDATES_ENABLED && !rf_win::package::is_packaged()
}

/// This PC's architecture as the release assets name it.
fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" }
}

/// How long one check may take before it is called a failure (a connection that stalls must not leave "Checking…" for ever).
const LIMIT: Duration = Duration::from_secs(10);

/// Whether an address from GitHub's answer is one of GitHub's own pages or downloads: the card opens it in the browser, and an answer
/// that is not what it should be must not make it open anything else.
fn on_github(url: &str) -> bool {
    url.starts_with("https://github.com/")
}

/// The newest release in GitHub's answer to `/releases` (`json`) that is newer than `current`: drafts never, pre-releases only with
/// `betas`; its Setup.exe is the asset whose name ends in `-win-<arch>-Setup.exe`. `None` when nothing is newer (or the answer is not a
/// list of releases). Pure.
pub fn newest(json: &str, current: &str, betas: bool, arch: &str) -> Option<Release> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).ok()?;
    let suffix = format!("-win-{arch}-Setup.exe");
    let mut best: Option<Release> = None;
    for r in &list {
        if r["draft"].as_bool().unwrap_or(false) || (r["prerelease"].as_bool().unwrap_or(false) && !betas) {
            continue;
        }
        let Some(tag) = r["tag_name"].as_str() else { continue };
        let version = tag.trim().trim_start_matches('v').to_string();
        if version.is_empty() || !crate::installer::newer_than_waiting(&version, current) {
            continue;
        }
        if best.as_ref().is_some_and(|b| !crate::installer::newer_than_waiting(&version, &b.version)) {
            continue;
        }
        let setup = r["assets"].as_array().and_then(|assets| {
            assets
                .iter()
                .find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(&suffix)))
                .and_then(|a| a["browser_download_url"].as_str())
                .filter(|u| on_github(u))
                .map(str::to_string)
        });
        let page = r["html_url"].as_str().filter(|u| on_github(u)).map(str::to_string).unwrap_or_else(|| format!("{}/releases/tag/{tag}", crate::installer::REPO));
        best = Some(Release { version, page, setup });
    }
    best
}

/// Asks GitHub and sets the state. Blocking: call it off the interface thread.
pub fn check(betas: bool) {
    set(State::Checking);
    let current = crate::installer::version();
    let api = crate::installer::REPO.replace("https://github.com/", "https://api.github.com/repos/") + "/releases?per_page=20";
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(LIMIT)).http_status_as_error(false).build().into();
    let answer = agent
        .get(api)
        .header("User-Agent", format!("rustyfiles/{current}"))
        .header("Accept", "application/vnd.github+json")
        .call();
    let state = match answer {
        Err(e) => State::Failed(e.to_string()),
        Ok(r) if r.status() != 200 => State::Failed(format!("GitHub {}", r.status())),
        Ok(mut r) => match r.body_mut().read_to_string() {
            Err(e) => State::Failed(e.to_string()),
            Ok(text) if serde_json::from_str::<Vec<serde_json::Value>>(&text).is_err() => State::Failed("GitHub".to_string()),
            Ok(text) => match newest(&text, &current, betas, arch()) {
                Some(r) => State::Available(r),
                None => State::UpToDate,
            },
        },
    };
    if let State::Available(r) = &state {
        log::info!("release check: {} is out", r.version);
    }
    set(state);
}

/// Checks off the interface thread and redraws the windows while it runs and once it is done.
pub fn check_now(cx: &mut gpui_kit::App) {
    if matches!(state(), State::Checking) {
        return;
    }
    let betas = crate::installer::takes_betas(cx.global::<crate::settings::Settings>().beta_updates, env!("CARGO_PKG_VERSION"));
    // (shown at once: the button is pressed and the card says so before the thread starts)
    set(State::Checking);
    cx.spawn(async move |cx| {
        let run = cx.background_executor().spawn(async move { check(betas) });
        run.await;
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
    cx.refresh_windows();
}

/// At start: one check a little after the window is up, when the user turned it on (test copies with a settings folder of their own
/// never ask).
pub fn check_at_start(cx: &mut gpui_kit::App) {
    if !applies() || !cx.global::<crate::settings::Settings>().release_check_at_start || std::env::var_os("RUSTYFILES_CONFIG_DIR").is_some() {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(30)).await;
        cx.update(|cx| check_now(cx));
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, pre: bool, draft: bool, assets: &[&str]) -> serde_json::Value {
        serde_json::json!({
            "tag_name": tag,
            "prerelease": pre,
            "draft": draft,
            "html_url": format!("https://github.com/Vatthanachai/rustyfiles/releases/tag/{tag}"),
            "assets": assets.iter().map(|n| serde_json::json!({"name": n, "browser_download_url": format!("https://github.com/Vatthanachai/rustyfiles/releases/download/{tag}/{n}")})).collect::<Vec<_>>(),
        })
    }

    fn list(items: Vec<serde_json::Value>) -> String {
        serde_json::Value::Array(items).to_string()
    }

    #[test]
    fn a_newer_release_is_found_with_the_setup_of_this_architecture() {
        let json = list(vec![
            release("v1.1.7", false, false, &["rustyfiles-v1.1.7-win-x64-Setup.exe", "rustyfiles-v1.1.7-win-arm64-Setup.exe", "rustyfiles-v1.1.7-win-x64-Setup.exe.sha256"]),
            release("v1.1.6", false, false, &["rustyfiles-v1.1.6-win-x64-Setup.exe"]),
        ]);
        let r = newest(&json, "1.1.6", false, "x64").unwrap();
        assert_eq!(r.version, "1.1.7");
        assert_eq!(r.setup.as_deref(), Some("https://github.com/Vatthanachai/rustyfiles/releases/download/v1.1.7/rustyfiles-v1.1.7-win-x64-Setup.exe"));
        assert_eq!(r.page, "https://github.com/Vatthanachai/rustyfiles/releases/tag/v1.1.7");
        let arm = newest(&json, "1.1.6", false, "arm64").unwrap();
        assert_eq!(arm.setup.as_deref(), Some("https://github.com/Vatthanachai/rustyfiles/releases/download/v1.1.7/rustyfiles-v1.1.7-win-arm64-Setup.exe"));
    }

    #[test]
    fn nothing_newer_is_up_to_date() {
        let json = list(vec![release("v1.1.6", false, false, &[]), release("v1.1.5", false, false, &[])]);
        assert_eq!(newest(&json, "1.1.6", false, "x64"), None);
        assert_eq!(newest(&json, "1.2.0", false, "x64"), None, "a copy newer than every release");
        assert_eq!(newest("[]", "1.1.6", false, "x64"), None);
    }

    #[test]
    fn drafts_never_count_and_betas_only_when_asked() {
        let json = list(vec![release("v1.3.0", false, true, &[]), release("v1.2.0-beta.1", true, false, &[]), release("v1.1.7", false, false, &[])]);
        assert_eq!(newest(&json, "1.1.6", false, "x64").unwrap().version, "1.1.7");
        assert_eq!(newest(&json, "1.1.6", true, "x64").unwrap().version, "1.2.0-beta.1");
    }

    #[test]
    fn the_newest_is_taken_whatever_the_order_of_the_list() {
        let json = list(vec![release("v1.1.7", false, false, &[]), release("v1.1.10", false, false, &[]), release("v1.1.8", false, false, &[])]);
        assert_eq!(newest(&json, "1.1.6", false, "x64").unwrap().version, "1.1.10", "by numbers, not as text");
    }

    #[test]
    fn a_release_beats_its_own_betas_and_a_copy_on_a_beta_is_offered_the_release() {
        let json = list(vec![release("v1.2.0", false, false, &[]), release("v1.2.0-beta.2", true, false, &[])]);
        assert_eq!(newest(&json, "1.2.0-beta.1", true, "x64").unwrap().version, "1.2.0");
    }

    #[test]
    fn a_release_without_a_setup_still_offers_its_page() {
        let json = list(vec![release("v1.1.7", false, false, &["rustyfiles-v1.1.7-win-x64-Portable.zip"])]);
        let r = newest(&json, "1.1.6", false, "x64").unwrap();
        assert_eq!(r.setup, None);
        assert!(r.page.ends_with("/v1.1.7"));
    }

    #[test]
    fn an_address_outside_github_is_never_offered() {
        let json = list(vec![serde_json::json!({
            "tag_name": "v1.1.7", "prerelease": false, "draft": false,
            "html_url": "https://evil.invalid/page",
            "assets": [{"name": "rustyfiles-v1.1.7-win-x64-Setup.exe", "browser_download_url": "https://evil.invalid/setup.exe"}],
        })]);
        let r = newest(&json, "1.1.6", false, "x64").unwrap();
        assert_eq!(r.setup, None);
        assert_eq!(r.page, format!("{}/releases/tag/v1.1.7", crate::installer::REPO));
    }

    /// Manual, needs the network: this repository's real releases are read and an older copy is offered the newest one with its
    /// Setup.exe. `cargo test -p rf-app --lib release_check::tests::the_real_releases_offer_a_setup -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_real_releases_offer_a_setup() {
        let api = crate::installer::REPO.replace("https://github.com/", "https://api.github.com/repos/") + "/releases?per_page=20";
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(LIMIT)).build().into();
        let text = agent.get(api).header("User-Agent", "rustyfiles-test").call().unwrap().body_mut().read_to_string().unwrap();
        let r = newest(&text, "0.0.1", false, "x64").expect("a release");
        println!("{r:?}");
        assert!(r.setup.as_deref().is_some_and(|u| u.ends_with("-win-x64-Setup.exe")), "{r:?}");
    }

    #[test]
    fn an_answer_that_is_not_a_list_is_nothing() {
        assert_eq!(newest("{\"message\":\"API rate limit exceeded\"}", "1.1.6", false, "x64"), None);
        assert_eq!(newest("not json", "1.1.6", false, "x64"), None);
    }
}
