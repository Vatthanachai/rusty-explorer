//! "Check for updates" for the builds this repository publishes (`.github/workflows/fork-release.yml`): they are built with
//! `no-app-updates`, so Velopack's updater (`installer`) is off in them, and their releases carry only a Setup.exe per architecture,
//! none of the feed files an in-place update needs. This asks the releases of [`crate::installer::REPO`] whether a newer version is
//! out and, if so, offers that release's Setup.exe for this PC's architecture.
//!
//! One request to GitHub's API per check, off the interface thread, with a time limit: when the user presses the About page's button,
//! and at start only when "Check for a new version at start" is on (off by default: no request is made unless the user asks for it).
//! The request carries no more than the program's name and version.
//!
//! THE DOWNLOAD IS VERIFIED. When the user asks for it, the Setup.exe is downloaded together with the `.sha256` file the release
//! workflow publishes beside it and that file's Ed25519 signature (`.sha256.sig`), and kept only when the signature is one made with
//! this project's key ([`RELEASE_KEY`]) and the installer's SHA-256 is the one so signed; a release without both files is not
//! downloaded (its page is offered instead). It goes into a folder made new and empty for it, not the Downloads folder: an installer looks for
//! some of its DLLs in its own folder first, and Downloads is where a web page can leave a file without asking. Before it is
//! started the installer is opened so that nothing can change or delete it, hashed again through that same handle, and started while
//! the handle is still held: a file changed after the check is not run, not even one changed between that last hash and the start.
//! Why signed: the `.sha256` sits in the same release, so whoever could replace the installer there (a stolen token, a broken
//! workflow) could replace it too. The signing key is in no release and in no file of the repository, only in the release
//! workflow's secrets, so a changed release cannot carry a valid signature. The signed text names the installer, and the installer's
//! name the release's tag: an older signed installer put up under a newer tag is refused too. What it does NOT prove: that the
//! workflow itself built what it signed (the installers are not Authenticode-signed either). The workflow records that in a build
//! provenance attestation of each installer, which a person checks with `gh attestation verify` (SECURITY.md); this does not check
//! it. Nothing is installed without the user pressing the button.
//!
//! ON LINUX the file is the AppImage, verified the same way, and it takes the place of the AppImage this copy runs from.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use sha2::{Digest, Sha256};

/// A release newer than this copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// "1.1.7" (the tag without its "v").
    pub version: String,
    /// The release's page on GitHub.
    pub page: String,
    /// Its Setup.exe for this architecture, when the release has one: (file name, address).
    pub setup: Option<(String, String)>,
    /// The `.sha256` file published beside that Setup.exe, when there is one.
    pub checksum: Option<String>,
    /// That file's signature (`.sha256.sig`), when there is one.
    pub signature: Option<String>,
}

impl Release {
    /// Whether the installer can be downloaded and verified: all three files are there.
    pub fn verifiable(&self) -> bool {
        self.setup.is_some() && self.checksum.is_some() && self.signature.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Failed(String),
    /// Downloading the installer of `version`: percent done.
    Downloading(String, u8),
    /// Downloaded to `path`, its SHA-256 the published `sha256`.
    Verified { version: String, path: PathBuf, sha256: String },
    /// The download did not finish, or its SHA-256 was not the published one (the file is deleted then).
    DownloadFailed(DownloadError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    /// The installer's SHA-256 is not the one the release publishes.
    Mismatch,
    /// The release publishes no SHA-256 for the installer, or not one that can be read.
    NoChecksum,
    /// The installer changed in the folder after it was verified: it is not started.
    ChangedSince,
    /// The `.sha256` file is not signed with this project's key (or its signature is missing): nothing is downloaded.
    BadSignature,
    Other(String),
}

/// The state, and how many times it was forgotten ([`Card::forget`]).
struct Card {
    round: u64,
    state: State,
}

impl Card {
    /// Work that began in `round` says how it stands. `false`: the state was forgotten since, and nothing is shown of that work.
    fn set_in(&mut self, round: u64, s: State) -> bool {
        if self.round == round {
            self.state = s;
        }
        self.round == round
    }

    fn forget(&mut self) {
        self.round += 1;
        self.state = State::Idle;
    }
}

static CARD: Mutex<Card> = Mutex::new(Card { round: 0, state: State::Idle });

fn locked() -> std::sync::MutexGuard<'static, Card> {
    CARD.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn state() -> State {
    locked().state.clone()
}

fn set(s: State) {
    locked().state = s;
}

fn round_now() -> u64 {
    locked().round
}

/// Forgets what the last check found, and what a check or download that still runs will find: the update channel changed, and those
/// were for the other one.
pub(crate) fn forget() {
    locked().forget();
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
/// `betas`; its Setup.exe is the asset the release workflow names after the tag, `rusty-explorer-<tag>-win-<arch>-Setup.exe` (that
/// name is in the signed `.sha256`, so an installer of another version under this tag is not taken). `None` when nothing is newer (or
/// the answer is not a list of releases). Pure.
pub fn newest(json: &str, current: &str, betas: bool, arch: &str) -> Option<Release> {
    newest_with(json, current, betas, &|tag| if cfg!(windows) || cfg!(test) { setup_name(tag, arch) } else { appimage_name(tag) })
}

fn setup_name(tag: &str, arch: &str) -> String {
    format!("rusty-explorer-{tag}-win-{arch}-Setup.exe")
}

/// What Linux has in the Setup.exe's place: the AppImage of this processor, as the release workflow names it.
fn appimage_name(tag: &str) -> String {
    format!("rusty-explorer-{tag}-linux-{}.AppImage", std::env::consts::ARCH)
}

/// [`newest`] with the name of the file to install by the release's tag.
fn newest_with(json: &str, current: &str, betas: bool, file: &dyn Fn(&str) -> String) -> Option<Release> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).ok()?;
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
        let assets = r["assets"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        // (an asset by its name, its address only when it is GitHub's own)
        let asset = |want: &dyn Fn(&str) -> bool| {
            assets.iter().find_map(|a| {
                let name = a["name"].as_str().filter(|n| want(n))?;
                let url = a["browser_download_url"].as_str().filter(|u| on_github(u))?;
                Some((name.to_string(), url.to_string()))
            })
        };
        let setup_name = file(tag.trim());
        let setup = asset(&|n: &str| n == setup_name);
        let beside = |ext: &str| {
            let want = format!("{setup_name}{ext}");
            setup.as_ref().and_then(|_| asset(&|n: &str| n == want)).map(|(_, url)| url)
        };
        let (checksum, signature) = (beside(".sha256"), beside(".sha256.sig"));
        let page = r["html_url"].as_str().filter(|u| on_github(u)).map(str::to_string).unwrap_or_else(|| format!("{}/releases/tag/{tag}", crate::installer::REPO));
        best = Some(Release { version, page, setup, checksum, signature });
    }
    best
}

/// Whether this copy can put a newer one in its place: on Windows by the Setup.exe, on Linux when it runs from an AppImage in a folder
/// the user can write in. Another copy on Linux (an unpacked archive, a build) is offered the release's page.
pub fn installs() -> bool {
    #[cfg(windows)]
    return true;
    #[cfg(not(windows))]
    {
        // (asked once: the card asks on every drawing)
        static ANSWER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ANSWER.get_or_init(|| rf_win::package::replaceable_appimage().is_some())
    }
}

/// The release as this system is told of it: without its Setup.exe where that is no use.
fn offered(r: Release, installs: bool) -> Release {
    if installs { r } else { Release { setup: None, checksum: None, signature: None, ..r } }
}

/// Where GitHub is asked. For releases only it is asked for the newest one: in the list of the last twenty a release has no place once
/// twenty betas came after it.
fn address(betas: bool) -> String {
    let what = if betas { "/releases?per_page=20" } else { "/releases/latest" };
    crate::installer::REPO.replace("https://github.com/", "https://api.github.com/repos/") + what
}

/// GitHub's answer as the list [`newest`] reads: the newest release alone comes as one object. `None`: neither of the two. Pure.
fn as_list(answer: &str) -> Option<String> {
    match serde_json::from_str(answer).ok()? {
        serde_json::Value::Array(_) => Some(answer.to_string()),
        one @ serde_json::Value::Object(_) => Some(serde_json::Value::Array(vec![one]).to_string()),
        _ => None,
    }
}

/// Asks GitHub and sets the state, unless it was forgotten since `round`. Blocking: call it off the interface thread.
fn check(betas: bool, round: u64) {
    let current = crate::installer::version();
    let api = address(betas);
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(LIMIT)).http_status_as_error(false).build().into();
    let answer = agent
        .get(api)
        .header("User-Agent", format!("rusty-explorer/{current}"))
        .header("Accept", "application/vnd.github+json")
        .call();
    let state = match answer {
        Err(e) => State::Failed(e.to_string()),
        Ok(r) if r.status() != 200 => State::Failed(format!("GitHub {}", r.status())),
        Ok(mut r) => match r.body_mut().read_to_string() {
            Err(e) => State::Failed(e.to_string()),
            Ok(text) => match as_list(&text) {
                None => State::Failed("GitHub".to_string()),
                Some(list) => match newest(&list, &current, betas, arch()) {
                    Some(r) => State::Available(offered(r, installs())),
                    None => State::UpToDate,
                },
            },
        },
    };
    if let State::Available(r) = &state {
        log::info!("release check: {} is out", r.version);
    }
    locked().set_in(round, state);
}

/// Checks off the interface thread and redraws the windows while it runs and once it is done.
pub fn check_now(cx: &mut gpui_kit::App) {
    if matches!(state(), State::Checking | State::Downloading(..)) {
        return;
    }
    let betas = cx.global::<crate::settings::Settings>().takes_betas();
    let round = round_now();
    // (shown at once: the button is pressed and the card says so before the thread starts)
    set(State::Checking);
    cx.spawn(async move |cx| {
        let run = cx.background_executor().spawn(async move { check(betas, round) });
        run.await;
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
    cx.refresh_windows();
}

/// The SHA-256 a `.sha256` file names for `file_name`: its first line, "<64 hex digits>" and the file's name after it ("<hash>  name"
/// or "<hash> *name", as `sha256sum` writes it), which must be the installer's. The name is required: it is what ties the signed hash
/// to this release's installer. Lower case. Pure.
pub fn parse_checksum(text: &str, file_name: &str) -> Option<String> {
    let line = text.trim_start_matches('\u{feff}').lines().find(|l| !l.trim().is_empty())?;
    let mut parts = line.split_whitespace();
    let hash = parts.next()?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if parts.next()?.trim_start_matches('*') != file_name {
        return None;
    }
    Some(hash.to_ascii_lowercase())
}

/// The public half of the key the release workflow signs each `.sha256` with: Ed25519, as `openssl pkey -pubout -outform DER` writes
/// it (a 12-byte header, then the 32-byte key). The private half is only in the workflow's secrets (`RELEASE_SIGNING_KEY`).
pub(crate) const RELEASE_KEY: &[u8] = include_bytes!("../assets/release-key.der");

/// The DER header of an Ed25519 public key (SubjectPublicKeyInfo, OID 1.3.101.112).
const ED25519_DER_HEADER: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];

/// Whether `sig` is the Ed25519 signature of `text` by `key` (in the DER form of [`RELEASE_KEY`]). Pure.
pub(crate) fn signed_by(key: &[u8], text: &[u8], sig: &[u8]) -> bool {
    let Some(raw) = key.strip_prefix(&ED25519_DER_HEADER[..]).filter(|k| k.len() == 32) else { return false };
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, raw).verify(text, sig).is_ok()
}

/// Copies `from` into `to` while hashing it: (SHA-256 in lower-case hex, bytes). Stops with an error past `max` bytes. `progress` is
/// told the bytes so far after each piece.
fn copy_hashing(mut from: impl Read, mut to: impl Write, max: u64, mut progress: impl FnMut(u64)) -> std::io::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > max {
            return Err(std::io::Error::other("larger than an installer can be"));
        }
        hasher.update(&buf[..n]);
        to.write_all(&buf[..n])?;
        progress(done);
    }
    to.flush()?;
    Ok((hex(&hasher.finalize()), done))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of a file on disk, lower-case hex. (The tests' only: the installer is hashed through [`hold_and_hash`].)
#[cfg(test)]
fn sha256_of(path: &Path) -> std::io::Result<String> {
    copy_hashing(std::fs::File::open(path)?, std::io::sink(), u64::MAX, |_| {}).map(|(h, _)| h)
}

/// `path` opened so that, while the handle lives, nobody else can write, rename or delete it (others may still read it, which is
/// what starting it takes), and its SHA-256 read through that handle.
fn hold_and_hash(path: &Path) -> std::io::Result<(std::fs::File, String)> {
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_SHARE_READ alone: no FILE_SHARE_WRITE, no FILE_SHARE_DELETE
    #[cfg(windows)]
    let mut file = std::fs::OpenOptions::new().read(true).share_mode(0x1).open(path)?;
    // (Linux has no sharing mode: a file open for reading does not keep others from changing it. Nothing is installed from it there)
    #[cfg(not(windows))]
    let mut file = std::fs::OpenOptions::new().read(true).open(path)?;
    let (hash, _) = copy_hashing(&mut file, std::io::sink(), u64::MAX, |_| {})?;
    Ok((file, hash))
}

/// No installer is this big; a server that sends more is not sending one.
const MAX_SETUP: u64 = 1 << 30;

/// Where the installer is put: a folder made for it now under `base` (the temporary folder), so nothing was in it before. Not the
/// Downloads folder (see the module notes), and not the app's own `%LOCALAPPDATA%\rusty-explorer`, which is the folder the installer
/// installs into.
fn download_dir(base: &Path) -> std::io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    for n in 0..100u32 {
        let dir = base.join(format!("rusty-explorer-setup-{}-{stamp}-{n}", std::process::id()));
        // (`create_dir`, not `create_dir_all`: one that is already there is someone else's, never used)
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no new folder for the installer could be made"))
}

/// A download that ends with an error once nobody waits for it (the state was forgotten since `round`).
struct Wanted<R> {
    from: R,
    round: u64,
}

impl<R: Read> Read for Wanted<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if round_now() != self.round {
            return Err(std::io::Error::other("the update channel changed"));
        }
        self.from.read(buf)
    }
}

/// Downloads `r`'s installer into `dir` and keeps it only when its SHA-256 is the published one and that is signed with
/// [`RELEASE_KEY`]. Blocking; sets `State::Downloading` as it goes, and gives up when the state was forgotten since `round`.
fn download_verified(r: &Release, dir: &Path, round: u64) -> Result<(PathBuf, String), DownloadError> {
    let (Some((name, url)), Some(sum_url), Some(sig_url)) = (&r.setup, &r.checksum, &r.signature) else { return Err(DownloadError::NoChecksum) };
    let ua = format!("rusty-explorer/{}", crate::installer::version());
    // (a download takes as long as it takes; only a connection that stops sending is given up on)
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();
    let other = |e: &dyn std::fmt::Display| DownloadError::Other(e.to_string());
    // (a small file as its bytes: the signature is over those exactly)
    let small = |url: &str, missing: DownloadError| -> Result<Vec<u8>, DownloadError> {
        let mut resp = agent.get(url).header("User-Agent", &ua).call().map_err(|e| other(&e))?;
        if resp.status() != 200 {
            return Err(missing);
        }
        resp.body_mut().with_config().limit(4096).read_to_vec().map_err(|_| missing)
    };
    // the published SHA-256 and its signature first: without both nothing is downloaded
    let text = small(sum_url, DownloadError::NoChecksum)?;
    let sig = small(sig_url, DownloadError::BadSignature)?;
    if !signed_by(RELEASE_KEY, &text, &sig) {
        log::warn!("release check: the .sha256 of {name} is not signed with this project's key");
        return Err(DownloadError::BadSignature);
    }
    let want = std::str::from_utf8(&text).ok().and_then(|t| parse_checksum(t, name)).ok_or(DownloadError::NoChecksum)?;
    let mut resp = agent.get(url).header("User-Agent", &ua).call().map_err(|e| other(&e))?;
    if resp.status() != 200 {
        return Err(DownloadError::Other(format!("GitHub {}", resp.status())));
    }
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).filter(|&n| n > 0);
    std::fs::create_dir_all(dir).map_err(|e| other(&e))?;
    let part = dir.join(format!("{name}.part"));
    let file = std::fs::File::create(&part).map_err(|e| other(&e))?;
    let version = r.version.clone();
    let body = Wanted { from: resp.body_mut().with_config().limit(MAX_SETUP).reader(), round };
    let copied = copy_hashing(body, std::io::BufWriter::new(file), MAX_SETUP, |done| {
        if let Some(total) = total {
            locked().set_in(round, State::Downloading(version.clone(), (done.min(total) * 100 / total) as u8));
        }
    });
    let got = match copied {
        Ok((hash, _)) => hash,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(other(&e));
        }
    };
    if got != want {
        // (not kept, not even under its .part name: nobody is to run it by mistake)
        let _ = std::fs::remove_file(&part);
        log::warn!("release check: the installer's SHA-256 {got} is not the published {want}");
        return Err(DownloadError::Mismatch);
    }
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&part, &path).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        other(&e)
    })?;
    log::info!("release check: {} downloaded and verified", path.display());
    Ok((path, want))
}

/// The card's "Download and verify": the installer of the release found, off the interface thread.
pub fn download_now(cx: &mut gpui_kit::App) {
    let State::Available(r) = state() else { return };
    if !r.verifiable() {
        return;
    }
    let round = round_now();
    set(State::Downloading(r.version.clone(), 0));
    cx.spawn(async move |cx| {
        let version = r.version.clone();
        let run = cx.background_executor().spawn(async move {
            let dir = download_dir(&std::env::temp_dir()).map_err(|e| DownloadError::Other(e.to_string()))?;
            let done = download_verified(&r, &dir, round);
            if let Ok((path, _)) = &done
                && round_now() != round
            {
                // (finished as the channel changed: it is never offered, so it is not left behind)
                let _ = std::fs::remove_file(path);
            }
            // (only when it is empty: the folder was made for this one file)
            let _ = std::fs::remove_dir(&dir);
            done
        });
        // (the percent moves on the card while it downloads)
        let mut run = std::pin::pin!(run);
        let result = loop {
            let tick = cx.background_executor().timer(Duration::from_millis(200));
            match futures::future::select(run.as_mut(), tick).await {
                futures::future::Either::Left((result, _)) => break result,
                futures::future::Either::Right(_) => cx.update(|cx| cx.refresh_windows()),
            }
        };
        locked().set_in(round, match result {
            Ok((path, sha256)) => State::Verified { version, path, sha256 },
            Err(e) => State::DownloadFailed(e),
        });
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
    cx.refresh_windows();
}

/// "Restart with the new version" on Linux: the verified AppImage takes the place of the one this copy runs from, which goes on
/// running from the old file until it ends, and the new one is started.
#[cfg(not(windows))]
pub fn run_setup(cx: &mut gpui_kit::App) {
    let State::Verified { path, sha256, version } = state() else { return };
    cx.spawn(async move |cx| {
        let done = cx
            .background_executor()
            .spawn(async move {
                let image = rf_win::package::replaceable_appimage().ok_or_else(|| DownloadError::Other(crate::t!("The AppImage cannot be replaced where it is.").to_string()))?;
                put_in_place(&path, &sha256, &image)?;
                log::info!("release check: {} is {version} now", image.display());
                if let Some(dir) = path.parent() {
                    let _ = std::fs::remove_file(&path);
                    let _ = std::fs::remove_dir(dir);
                }
                Ok(())
            })
            .await;
        cx.update(|cx| match done {
            Ok(()) => crate::restart(cx),
            Err(e) => {
                set(State::DownloadFailed(e));
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// Puts `from` in the place of `image`, hashing it again as it is copied: a file that changed since it was verified is not put there.
#[cfg(not(windows))]
fn put_in_place(from: &Path, sha256: &str, image: &Path) -> Result<(), DownloadError> {
    let mut changed = false;
    let done = rf_win::package::replace_program(image, |to| {
        let (hash, _) = copy_hashing(std::fs::File::open(from)?, to, MAX_SETUP, |_| {})?;
        changed = hash != sha256;
        if changed { Err(std::io::Error::other("changed since it was verified")) } else { Ok(()) }
    });
    done.map_err(|e| if changed { DownloadError::ChangedSince } else { DownloadError::Other(format!("{}: {e}", image.display())) })
}

/// "Run the installer": held so that nothing can change it, hashed once more through that handle, and started while it is still
/// held, only when it is still the file that was verified.
#[cfg(windows)]
pub fn run_setup(cx: &mut gpui_kit::App) {
    let State::Verified { path, sha256, .. } = state() else { return };
    let (tx, rx) = futures::channel::oneshot::channel::<bool>();
    // (a thread of its own, as before: the shell's start of a program is not for the interface's thread)
    std::thread::spawn(move || {
        let held = hold_and_hash(&path).ok().filter(|(_, h)| *h == sha256);
        let started = held.is_some();
        if let Some((_file, _)) = held {
            // the handle (`_file`) is dropped only after the start: by then the program runs from the file
            let _ = rf_win::shell::open(&path);
        }
        let _ = tx.send(started);
    });
    cx.spawn(async move |cx| {
        if !rx.await.unwrap_or(false) {
            set(State::DownloadFailed(DownloadError::ChangedSince));
            cx.update(|cx| cx.refresh_windows());
        }
    })
    .detach();
}

/// "Show in folder": the downloaded installer, selected in a tab of rustyfiles.
pub fn show_setup(cx: &mut gpui_kit::App) {
    let State::Verified { path, .. } = state() else { return };
    // (after this window's own update, as the log's "show in folder" does: see `workspace::show_in_folder_from`)
    cx.defer(move |cx| crate::workspace::route_ipc(format!("{}{}", crate::workspace::SELECT_TAB_PREFIX, path.display()), cx));
}

/// At start: one check a little after the window is up, when the user turned it on (test copies with a settings folder of their own
/// never ask).
pub fn check_at_start(cx: &mut gpui_kit::App) {
    if !applies() || !cx.global::<crate::settings::Settings>().release_check_at_start || std::env::var_os("RUSTY_EXPLORER_CONFIG_DIR").is_some() {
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
            "html_url": format!("https://github.com/Vatthanachai/rusty-explorer/releases/tag/{tag}"),
            "assets": assets.iter().map(|n| serde_json::json!({"name": n, "browser_download_url": format!("https://github.com/Vatthanachai/rusty-explorer/releases/download/{tag}/{n}")})).collect::<Vec<_>>(),
        })
    }

    fn list(items: Vec<serde_json::Value>) -> String {
        serde_json::Value::Array(items).to_string()
    }

    #[test]
    fn a_newer_release_is_found_with_the_setup_of_this_architecture() {
        let json = list(vec![
            release("v1.1.7", false, false, &["rusty-explorer-v1.1.7-win-x64-Setup.exe", "rusty-explorer-v1.1.7-win-arm64-Setup.exe", "rusty-explorer-v1.1.7-win-x64-Setup.exe.sha256", "rusty-explorer-v1.1.7-win-x64-Setup.exe.sha256.sig"]),
            release("v1.1.6", false, false, &["rusty-explorer-v1.1.6-win-x64-Setup.exe"]),
        ]);
        let r = newest(&json, "1.1.6", false, "x64").unwrap();
        assert_eq!(r.version, "1.1.7");
        let url = |n: &str| format!("https://github.com/Vatthanachai/rusty-explorer/releases/download/v1.1.7/{n}");
        assert_eq!(r.setup, Some(("rusty-explorer-v1.1.7-win-x64-Setup.exe".to_string(), url("rusty-explorer-v1.1.7-win-x64-Setup.exe"))));
        assert_eq!(r.checksum, Some(url("rusty-explorer-v1.1.7-win-x64-Setup.exe.sha256")), "the .sha256 beside it");
        assert_eq!(r.signature, Some(url("rusty-explorer-v1.1.7-win-x64-Setup.exe.sha256.sig")), "and its signature");
        assert!(r.verifiable());
        assert_eq!(r.page, "https://github.com/Vatthanachai/rusty-explorer/releases/tag/v1.1.7");
        let arm = newest(&json, "1.1.6", false, "arm64").unwrap();
        assert_eq!(arm.setup.map(|s| s.1), Some(url("rusty-explorer-v1.1.7-win-arm64-Setup.exe")));
        assert_eq!(arm.checksum, None, "this release published no .sha256 for ARM64");
        assert!(!newest(&json, "1.1.6", false, "arm64").unwrap().verifiable(), "so it is not downloaded");
    }

    #[test]
    fn an_appimage_is_found_by_its_name() {
        let name = appimage_name("v1.1.7");
        assert!(name.starts_with("rusty-explorer-v1.1.7-linux-") && name.ends_with(".AppImage"), "{name}");
        let json = list(vec![release("v1.1.7", false, false, &["rusty-explorer-v1.1.7-win-x64-Setup.exe", &name, &format!("{name}.sha256"), &format!("{name}.sha256.sig")])]);
        let r = newest_with(&json, "1.1.6", false, &appimage_name).unwrap();
        assert!(r.verifiable());
        assert_eq!(r.setup.unwrap().0, name);
    }

    #[test]
    fn the_setup_for_windows_is_offered_only_there() {
        let name = "rusty-explorer-v1.1.7-win-x64-Setup.exe";
        let json = list(vec![release("v1.1.7", false, false, &[name, &format!("{name}.sha256"), &format!("{name}.sha256.sig")])]);
        let r = newest(&json, "1.1.6", false, "x64").unwrap();
        assert!(offered(r.clone(), true).verifiable());
        let linux = offered(r.clone(), false);
        assert!(linux.setup.is_none() && !linux.verifiable());
        assert_eq!((linux.version, linux.page), (r.version, r.page), "its page still is");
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
    fn a_beta_on_the_release_channel_waits_for_a_newer_release() {
        let betas_only = list(vec![release("v1.3.0-beta.2", true, false, &[]), release("v1.2.5", false, false, &[])]);
        assert_eq!(newest(&betas_only, "1.3.0-beta.1", false, "x64"), None, "neither the next beta nor an older release");
        assert_eq!(newest(&betas_only, "1.3.0-beta.1", true, "x64").unwrap().version, "1.3.0-beta.2");
        let out = list(vec![release("v1.3.0", false, false, &[]), release("v1.3.0-beta.2", true, false, &[])]);
        assert_eq!(newest(&out, "1.3.0-beta.1", false, "x64").unwrap().version, "1.3.0");
    }

    #[test]
    fn the_release_channel_asks_for_the_newest_release_alone() {
        assert!(address(false).ends_with("/repos/Vatthanachai/rusty-explorer/releases/latest"));
        assert!(address(true).ends_with("/repos/Vatthanachai/rusty-explorer/releases?per_page=20"));
        let one = release("v1.3.0", false, false, &[]).to_string();
        assert_eq!(newest(&as_list(&one).unwrap(), "1.2.5", false, "x64").unwrap().version, "1.3.0");
        let many = list(vec![release("v1.3.0", false, false, &[])]);
        assert_eq!(as_list(&many).as_deref(), Some(many.as_str()));
        // an answer that is no release: an error page, a cut one, another kind of value
        for broken in ["", "<html>", "{\"tag_name\":", "null", "7", "\"v9.9.9\""] {
            assert_eq!(as_list(broken), None, "{broken}");
        }
        assert_eq!(newest(&as_list("{\"message\":\"Not Found\"}").unwrap(), "1.2.5", false, "x64"), None);
        assert_eq!(newest(&as_list("{\"tag_name\":7,\"assets\":\"x\"}").unwrap(), "1.2.5", false, "x64"), None);
    }

    #[test]
    fn what_was_found_for_the_other_channel_is_not_shown() {
        let mut card = Card { round: 0, state: State::Checking };
        assert!(card.set_in(0, State::Failed("a".into())));
        card.forget();
        assert_eq!(card.state, State::Idle);
        assert!(!card.set_in(0, State::UpToDate), "a check that began before");
        assert_eq!(card.state, State::Idle);
        assert!(card.set_in(1, State::UpToDate));
        assert_eq!(card.state, State::UpToDate);
    }

    #[test]
    fn a_download_nobody_waits_for_ends() {
        let mut to = Vec::new();
        let stale = Wanted { from: &b"installer"[..], round: round_now().wrapping_sub(1) };
        assert!(copy_hashing(stale, &mut to, u64::MAX, |_| {}).is_err());
        assert!(to.is_empty());
    }

    #[test]
    fn a_release_without_a_setup_still_offers_its_page() {
        let json = list(vec![release("v1.1.7", false, false, &["rusty-explorer-v1.1.7-win-x64-Portable.zip"])]);
        let r = newest(&json, "1.1.6", false, "x64").unwrap();
        assert_eq!(r.setup, None);
        assert_eq!(r.checksum, None);
        assert!(!r.verifiable());
        assert!(r.page.ends_with("/v1.1.7"));
    }

    #[test]
    fn an_address_outside_github_is_never_offered() {
        let json = list(vec![serde_json::json!({
            "tag_name": "v1.1.7", "prerelease": false, "draft": false,
            "html_url": "https://evil.invalid/page",
            "assets": [
                {"name": "rusty-explorer-v1.1.7-win-x64-Setup.exe", "browser_download_url": "https://evil.invalid/setup.exe"},
                {"name": "rusty-explorer-v1.1.7-win-x64-Setup.exe.sha256", "browser_download_url": "https://evil.invalid/setup.exe.sha256"},
            ],
        })]);
        let r = newest(&json, "1.1.6", false, "x64").unwrap();
        assert_eq!(r.setup, None);
        assert_eq!(r.checksum, None);
        assert_eq!(r.page, format!("{}/releases/tag/v1.1.7", crate::installer::REPO));
    }

    #[test]
    fn a_setup_of_another_version_under_this_tag_is_not_taken() {
        // an older installer, its .sha256 and signature all genuine, put up again under a newer tag: that would install the old one
        let old = "rusty-explorer-v1.1.6-win-x64-Setup.exe";
        let json = list(vec![release("v1.1.8", false, false, &[old, &format!("{old}.sha256"), &format!("{old}.sha256.sig")])]);
        let r = newest(&json, "1.1.7", false, "x64").unwrap();
        assert_eq!(r.setup, None);
        assert!(!r.verifiable());
    }

    #[test]
    fn without_its_signature_a_setup_is_not_downloaded() {
        let name = "rusty-explorer-v1.1.7-win-x64-Setup.exe";
        let json = list(vec![release("v1.1.7", false, false, &[name, &format!("{name}.sha256")])]);
        let r = newest(&json, "1.1.6", false, "x64").unwrap();
        assert!(r.checksum.is_some());
        assert_eq!(r.signature, None);
        assert!(!r.verifiable(), "a .sha256 alone proves nothing about who made the release");
        let dir = std::env::temp_dir().join(format!("rf-release-unsigned-{}", std::process::id()));
        assert_eq!(download_verified(&r, &dir, round_now()), Err(DownloadError::NoChecksum), "and nothing is fetched for it");
        assert!(!dir.exists());
    }

    /// `key`'s public half in the DER form of [`RELEASE_KEY`].
    fn der(pair: &ring::signature::Ed25519KeyPair) -> Vec<u8> {
        use ring::signature::KeyPair;
        [&ED25519_DER_HEADER[..], pair.public_key().as_ref()].concat()
    }

    fn new_pair() -> ring::signature::Ed25519KeyPair {
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap()
    }

    #[test]
    fn a_signature_counts_only_for_its_own_text_and_key() {
        let (pair, other) = (new_pair(), new_pair());
        let text = format!("{HASH}  rusty-explorer-v1.1.7-win-x64-Setup.exe\n");
        let sig = pair.sign(text.as_bytes());
        assert!(signed_by(&der(&pair), text.as_bytes(), sig.as_ref()));
        let changed = text.replacen('0', "1", 1);
        assert!(!signed_by(&der(&pair), changed.as_bytes(), sig.as_ref()), "another hash");
        assert!(!signed_by(&der(&other), text.as_bytes(), sig.as_ref()), "another key");
        assert!(!signed_by(&der(&pair), text.as_bytes(), &sig.as_ref()[..63]), "cut short");
        assert!(!signed_by(&der(&pair), text.as_bytes(), &[]), "none");
        assert!(!signed_by(&der(&pair)[12..], text.as_bytes(), sig.as_ref()), "a key without its header is not read");
    }

    /// The key in the repository is the release workflow's: this text was signed with its private half the way the workflow signs a
    /// `.sha256` (`openssl pkeyutl -sign -rawin`). The text is no checksum, so the signature is of no use to anyone else.
    #[test]
    fn the_release_key_checks_what_the_workflow_signs() {
        assert_eq!(RELEASE_KEY.len(), 44);
        assert!(RELEASE_KEY.starts_with(&ED25519_DER_HEADER));
        let text = "Rusty Explorer release key check, not a checksum.\n";
        assert_eq!(parse_checksum(text, "rusty-explorer-v1.1.7-win-x64-Setup.exe"), None);
        let sig = "04bfb6669d3d4218e236a2d9a3d9eefa36638750c3be8d5fb5217d0d853f8d6e8634031c5ae94f2adc6c680b1f2b9aee14beef3f6be401408115d4f1062fab02";
        let sig: Vec<u8> = (0..sig.len()).step_by(2).map(|i| u8::from_str_radix(&sig[i..i + 2], 16).unwrap()).collect();
        assert!(signed_by(RELEASE_KEY, text.as_bytes(), &sig));
        assert!(!signed_by(RELEASE_KEY, b"Rusty Explorer release key check, not a checksum.", &sig), "one byte less");
    }

    /// Manual, needs the network: this repository's real releases are read and an older copy is offered the newest one with its
    /// Setup.exe. Needs a release made after the signing began: older ones publish no `.sha256.sig`. `cargo test -p rf-app --lib release_check::tests::the_real_releases_offer_a_setup -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_real_releases_offer_a_setup() {
        let api = crate::installer::REPO.replace("https://github.com/", "https://api.github.com/repos/") + "/releases?per_page=20";
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(LIMIT)).build().into();
        let text = agent.get(api).header("User-Agent", "rusty-explorer-test").call().unwrap().body_mut().read_to_string().unwrap();
        let r = newest(&text, "0.0.1", false, "x64").expect("a release");
        println!("{r:?}");
        assert!(r.setup.as_ref().is_some_and(|(n, _)| n.ends_with("-win-x64-Setup.exe")), "{r:?}");
        assert!(r.verifiable(), "the release publishes the .sha256 and its signature: {r:?}");
    }

    /// Against the real repository: the newest installer comes down, matches its published SHA-256, and a copy changed by one byte
    /// does not (needs a signed release, like the test above; run by hand: `cargo test -p rf-app --features rf-app/no-app-updates the_real_installer -- --ignored`).
    #[test]
    #[ignore]
    fn the_real_installer_downloads_and_verifies() {
        let current = crate::installer::version();
        let api = crate::installer::REPO.replace("https://github.com/", "https://api.github.com/repos/") + "/releases?per_page=20";
        let mut resp = ureq::get(api).header("User-Agent", format!("rusty-explorer/{current}")).call().unwrap();
        let r = newest(&resp.body_mut().read_to_string().unwrap(), "0.0.1", false, "x64").unwrap();
        assert!(r.verifiable(), "{r:?}");
        let dir = std::env::temp_dir().join(format!("rf-release-download-{}", std::process::id()));
        let (path, sha) = download_verified(&r, &dir, round_now()).unwrap();
        assert_eq!(sha256_of(&path).unwrap(), sha);
        assert!(!dir.join(format!("{}.part", r.setup.as_ref().unwrap().0)).exists(), "no .part left behind");
        // one byte changed: no longer the verified file
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[1000] ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        assert_ne!(sha256_of(&path).unwrap(), sha);
        let _ = std::fs::remove_dir_all(&dir);
    }

    const HASH: &str = "0f343b0931126a20f133d67c2b018a3b5cfb6c4bd3b2e6f3c2c3d5a7b1e1a7c9";

    #[test]
    fn the_checksum_file_is_read_as_sha256sum_writes_it() {
        let name = "rusty-explorer-v1.1.6-win-x64-Setup.exe";
        assert_eq!(parse_checksum(&format!("{HASH}  {name}"), name).as_deref(), Some(HASH));
        assert_eq!(parse_checksum(&format!("{HASH} *{name}\n"), name).as_deref(), Some(HASH), "binary mode");
        assert_eq!(parse_checksum(&format!("{}  {name}", HASH.to_uppercase()), name).as_deref(), Some(HASH), "upper case is the same hash");
        assert_eq!(parse_checksum(&format!("\u{feff}\n{HASH}  {name}"), name).as_deref(), Some(HASH), "a BOM and a blank line first");
    }

    #[test]
    fn a_checksum_for_another_file_or_not_a_hash_is_refused() {
        let name = "rusty-explorer-v1.1.6-win-x64-Setup.exe";
        assert_eq!(parse_checksum(&format!("{HASH}  rusty-explorer-v1.1.6-win-arm64-Setup.exe"), name), None, "another file's");
        assert_eq!(parse_checksum(&format!("{}  {name}", &HASH[..63]), name), None, "too short");
        assert_eq!(parse_checksum(&format!("{}g  {name}", &HASH[..63]), name), None, "not hex");
        assert_eq!(parse_checksum(HASH, name), None, "the hash alone: the name is what ties it to this installer");
        assert_eq!(parse_checksum("", name), None);
        assert_eq!(parse_checksum("<html>Not Found</html>", name), None);
    }

    #[test]
    fn the_copy_is_hashed_as_it_is_written() {
        let data = b"abc".repeat(50_000);
        let mut out = Vec::new();
        let mut seen = 0u64;
        let (hash, n) = copy_hashing(&data[..], &mut out, u64::MAX, |d| seen = d).unwrap();
        assert_eq!(out, data);
        assert_eq!(n, data.len() as u64);
        assert_eq!(seen, data.len() as u64, "the progress reaches the end");
        assert_eq!(hash, hex(&Sha256::digest(&data)));
        // the known value of "abc"
        let (abc, _) = copy_hashing(&b"abc"[..], std::io::sink(), u64::MAX, |_| {}).unwrap();
        assert_eq!(abc, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn a_copy_past_the_limit_stops() {
        assert!(copy_hashing(&[0u8; 10_000][..], std::io::sink(), 4_096, |_| {}).is_err());
    }

    #[test]
    fn a_file_on_disk_hashes_as_its_bytes() {
        let p = std::env::temp_dir().join(format!("rf-release-check-{}.bin", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(sha256_of(&p).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn each_download_gets_a_new_empty_folder() {
        let base = std::env::temp_dir().join(format!("rf-release-dirs-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let a = download_dir(&base).unwrap();
        // something left in the first folder (as a web page could leave a DLL in Downloads) never reaches the next download
        std::fs::write(a.join("version.dll"), b"x").unwrap();
        let b = download_dir(&base).unwrap();
        assert_ne!(a, b);
        assert!(b.starts_with(&base));
        assert_eq!(std::fs::read_dir(&b).unwrap().count(), 0, "made empty, not found");
        let _ = std::fs::remove_dir_all(&base);
    }

    // (the lock is Windows' own)
    #[cfg(windows)]
    #[test]
    fn the_held_installer_cannot_be_changed_or_deleted_until_it_is_let_go() {
        let p = std::env::temp_dir().join(format!("rf-release-held-{}.exe", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let (file, hash) = hold_and_hash(&p).unwrap();
        assert_eq!(hash, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(std::fs::OpenOptions::new().write(true).open(&p).is_err(), "no writing while held");
        assert!(std::fs::remove_file(&p).is_err(), "no deleting while held");
        assert!(std::fs::rename(&p, p.with_extension("old")).is_err(), "no swapping while held");
        assert_eq!(std::fs::read(&p).unwrap(), b"abc", "reading, as starting it does, still works");
        drop(file);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn a_held_program_still_starts() {
        // a small program of Windows' own stands in for the installer
        let Some(sys) = std::env::var_os("SystemRoot") else { return };
        let dir = std::env::temp_dir().join(format!("rf-release-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("whoami.exe");
        std::fs::copy(std::path::Path::new(&sys).join(r"System32\whoami.exe"), &exe).unwrap();
        let (file, _) = hold_and_hash(&exe).unwrap();
        let out = std::process::Command::new(&exe).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        drop(file);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_answer_that_is_not_a_list_is_nothing() {
        assert_eq!(newest("{\"message\":\"API rate limit exceeded\"}", "1.1.6", false, "x64"), None);
        assert_eq!(newest("not json", "1.1.6", false, "x64"), None);
    }
}
