//! rf-win's `package` on Linux: there is no Microsoft Store here, so the app is never "packaged" in that sense, but an AppImage has
//! the same problem the Store edition has. Its program runs from a folder that is mounted for this run only
//! (`/tmp/.mount_rustyXXXXXX/usr/bin/rusty-explorer`, gone when the app quits, another name next time), so a path written for later
//! (the start at sign-in, the file other programs read to start the app) must be the AppImage file itself.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// None: no copy on Linux comes from a Store package.
pub fn full_name() -> Option<String> {
    None
}

/// No Store to ask on Linux: rf-app only asks when [`is_packaged`], which is never.
pub fn store_update_available() -> anyhow::Result<bool> {
    anyhow::bail!("there is no Store on Linux")
}

/// The path other programs and the desktop are given to start the app: the AppImage file when `exe` runs from inside one, else `exe`.
pub fn launch_path(exe: &Path) -> PathBuf {
    launch_path_in(exe, std::env::var_os("APPIMAGE"), std::env::var_os("APPDIR"), &|p| p.is_file())
}

/// [`launch_path`] with the AppImage runtime's two variables given: `APPIMAGE` (the file) and `APPDIR` (where it is mounted).
///
/// `APPIMAGE` alone is not enough: a child process inherits it, so an app started from another AppImage's terminal (an editor
/// packed as an AppImage) sees that one's file. It is only ours when `exe` is inside `APPDIR`.
fn launch_path_in(exe: &Path, appimage: Option<OsString>, appdir: Option<OsString>, is_file: &dyn Fn(&Path) -> bool) -> PathBuf {
    if let (Some(image), Some(dir)) = (appimage.map(PathBuf::from), appdir.map(PathBuf::from))
        && image.is_absolute()
        && dir.is_absolute()
        && exe.starts_with(&dir)
        && is_file(&image)
    {
        return image;
    }
    exe.to_path_buf()
}

/// Never on Linux, like [`full_name`].
pub fn is_packaged() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::launch_path_in;
    use std::path::{Path, PathBuf};

    const EXE: &str = "/tmp/.mount_rustyAb12/usr/bin/rusty-explorer";

    fn path(image: Option<&str>, dir: Option<&str>, is_file: bool) -> PathBuf {
        launch_path_in(Path::new(EXE), image.map(Into::into), dir.map(Into::into), &|_| is_file)
    }

    #[test]
    fn an_appimage_is_started_by_its_file() {
        assert_eq!(path(Some("/home/a/Apps/Rusty Explorer.AppImage"), Some("/tmp/.mount_rustyAb12"), true), Path::new("/home/a/Apps/Rusty Explorer.AppImage"));
    }

    #[test]
    fn anything_else_is_started_by_its_program() {
        let exe = Path::new(EXE);
        assert_eq!(path(None, None, true), exe, "not an AppImage");
        assert_eq!(path(Some("/home/a/Editor.AppImage"), Some("/tmp/.mount_editorZz"), true), exe, "inherited from another AppImage");
        assert_eq!(path(Some("/home/a/Editor.AppImage"), None, true), exe, "APPIMAGE without APPDIR");
        assert_eq!(path(Some("/home/a/gone.AppImage"), Some("/tmp/.mount_rustyAb12"), false), exe, "the file was moved away");
        assert_eq!(path(Some("Rusty.AppImage"), Some("/tmp/.mount_rustyAb12"), true), exe, "a relative path");
        assert_eq!(path(Some(""), Some(""), true), exe, "empty variables");
        // (a mount folder whose name only begins the same is not ours)
        assert_eq!(path(Some("/home/a/R.AppImage"), Some("/tmp/.mount_rusty"), true), exe);
    }

    #[test]
    fn nothing_is_packaged() {
        assert_eq!(super::full_name(), None);
        assert!(!super::is_packaged());
        assert!(super::store_update_available().is_err());
    }
}
