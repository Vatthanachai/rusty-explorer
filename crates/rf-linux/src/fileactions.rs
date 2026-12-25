//! rf-win's `fileactions`: the type-specific rows of the file menu. On Linux: set a picture as the desktop's background (GNOME's and
//! the desktops that share its settings, or KDE Plasma's own tool) and install a font for the user (`~/.local/share/fonts`, which
//! fontconfig reads; no administrator). Windows Installer packages, "Run as administrator", mounting a disk image through a type's
//! verb, printing through one and drop handlers are Windows' alone: those rows are not offered. Blocking: off the UI thread.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_image(p: &Path) -> bool {
    matches!(ext(p).as_str(), "jpg" | "jpeg" | "png" | "bmp" | "gif" | "tif" | "tiff" | "webp" | "jfif" | "heic" | "avif" | "jxl")
}

pub fn is_font(p: &Path) -> bool {
    matches!(ext(p).as_str(), "ttf" | "otf" | "ttc" | "otc")
}

/// What "Run as administrator" applies to: nothing here (the desktop has no such verb).
pub fn is_runnable(_p: &Path) -> bool {
    false
}

pub fn is_msi(_p: &Path) -> bool {
    false
}

pub fn is_disk_image(p: &Path) -> bool {
    matches!(ext(p).as_str(), "iso" | "img")
}

/// A type's registered verb ("mount", "print"): Windows' registry; none here.
pub fn has_verb(_p: &Path, _verb: &str) -> bool {
    false
}

/// Whether the type takes files dropped on it through a shell handler: Windows' alone.
pub fn has_drop_handler(_p: &Path) -> bool {
    false
}

/// A `file://` address for a path: every byte but the unreserved ones and `/` percent-encoded.
pub(crate) fn file_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn run(program: &str, args: &[&std::ffi::OsStr]) -> anyhow::Result<()> {
    let exe = crate::shell::find_program(std::ffi::OsStr::new(program)).ok_or_else(|| anyhow::anyhow!("{program} is not installed"))?;
    let out = Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output()?;
    anyhow::ensure!(out.status.success(), "{program}: {} {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
    Ok(())
}

pub fn set_wallpaper(path: &Path) -> anyhow::Result<()> {
    let path = std::path::absolute(path)?;
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_ascii_uppercase();
    if desktop.split(':').any(|d| d == "KDE") {
        return run("plasma-apply-wallpaperimage", &[path.as_os_str()]);
    }
    let uri = file_uri(&path);
    run("gsettings", &["set".as_ref(), "org.gnome.desktop.background".as_ref(), "picture-uri".as_ref(), uri.as_ref()])?;
    // (GNOME 42 and later keep a second picture for the dark style; an older one has no such key, which is no error)
    let _ = run("gsettings", &["set".as_ref(), "org.gnome.desktop.background".as_ref(), "picture-uri-dark".as_ref(), uri.as_ref()]);
    Ok(())
}

/// The user's font folder, fontconfig's default.
fn font_dir() -> anyhow::Result<PathBuf> {
    Ok(dirs::data_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?.join("fonts"))
}

/// Installs a font for the current user: copies it into the user's font folder (an existing copy is kept) and has fontconfig read
/// the folder again when it is installed. Returns the installed copy.
pub fn install_font_for_user(path: &Path) -> anyhow::Result<PathBuf> {
    install_font_in(path, &font_dir()?)
}

fn install_font_in(path: &Path, dir: &Path) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().ok_or_else(|| anyhow::anyhow!(crate::tr::tr("invalid name")))?;
    let dest = dir.join(name);
    if !dest.exists() {
        std::fs::copy(path, &dest)?;
    }
    // (programs started after this see it either way: fontconfig notices a changed folder; fc-cache makes it at once)
    if let Err(e) = run("fc-cache", &[dir.as_os_str()]) {
        log::info!("fonts: {e:#}");
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_becomes_an_address_with_its_odd_characters_escaped() {
        assert_eq!(file_uri(Path::new("/home/u/Pictures/a b#1%.jpg")), "file:///home/u/Pictures/a%20b%231%25.jpg");
        assert_eq!(file_uri(Path::new("/tmp/ภาพ.png")), "file:///tmp/%E0%B8%A0%E0%B8%B2%E0%B8%9E.png");
    }

    #[test]
    fn only_what_linux_can_do_is_offered() {
        assert!(is_image(Path::new("/a/B.JPG")) && !is_image(Path::new("/a/b.txt")));
        assert!(is_font(Path::new("/a/f.OTF")) && !is_font(Path::new("/a/f.fon")));
        assert!(!is_runnable(Path::new("/a/run.sh")) && !is_msi(Path::new("/a/x.msi")));
        assert!(!has_verb(Path::new("/a/x.iso"), "mount") && !has_drop_handler(Path::new("/a/x.py")));
    }

    #[test]
    fn a_font_is_copied_once_into_the_users_folder() {
        let d = std::env::temp_dir().join(format!("rf-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let font = d.join("My Font.ttf");
        std::fs::write(&font, b"font").unwrap();
        let dir = d.join("fonts");
        let dest = install_font_in(&font, &dir).unwrap();
        assert_eq!(dest, dir.join("My Font.ttf"));
        std::fs::write(&font, b"changed").unwrap();
        install_font_in(&font, &dir).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"font", "an installed copy is kept");
        let _ = std::fs::remove_dir_all(&d);
    }
}
