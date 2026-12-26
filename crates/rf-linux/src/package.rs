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

/// The AppImage file this copy runs from, when it does and may be replaced by a newer one: the user can write in its folder.
pub fn replaceable_appimage() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let image = Some(launch_path(&exe)).filter(|p| *p != exe)?;
    // (a link stays a link: the file it leads to is the one replaced)
    let image = std::fs::canonicalize(image).ok()?;
    rustix::fs::access(image.parent()?, rustix::fs::Access::WRITE_OK | rustix::fs::Access::EXEC_OK).ok()?;
    Some(image)
}

/// Puts a new program file, written by `fill`, in the place of `image`: it is made beside it under a name of its own, set to run, and
/// takes the place in one step. Whatever goes wrong before that step (`fill` answering with an error too) leaves `image` as it was.
pub fn replace_program(image: &Path, fill: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mode = std::fs::metadata(image)?.permissions().mode() & 0o777;
    let mut beside = image.as_os_str().to_os_string();
    beside.push(format!(".new-{}", std::process::id()));
    let beside = PathBuf::from(beside);
    // (`create_new`: a file or a link somebody put there is not written through)
    let mut to = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&beside)?;
    let done = fill(&mut to)
        .and_then(|()| to.set_permissions(std::fs::Permissions::from_mode(mode | 0o500)))
        .and_then(|()| to.sync_all())
        .and_then(|()| std::fs::rename(&beside, image));
    if done.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    done
}

/// Before a restart: what this process was handed open (the AppImage runtime's pipe) is not handed on to the programs it starts from
/// here. The runtime keeps the old AppImage mounted, and its replaced file on the disk, for as long as anyone holds that pipe.
pub fn keep_open_files_here() {
    let Ok(open) = std::fs::read_dir("/proc/self/fd") else { return };
    let numbers: Vec<i32> = open.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).filter(|n| *n > 2).collect();
    for n in numbers {
        // SAFETY: only a flag of the descriptor is set, nothing is closed; one that is gone by now answers with an error
        let fd = unsafe { std::os::fd::BorrowedFd::borrow_raw(n) };
        let _ = rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::CLOEXEC);
    }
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

    #[test]
    fn a_new_program_takes_the_old_ones_place_or_nothing_changes() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("rf-replace-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let image = d.join("Rusty ภาพ.AppImage");
        std::fs::write(&image, "old").unwrap();
        std::fs::set_permissions(&image, std::fs::Permissions::from_mode(0o755)).unwrap();
        let refused = super::replace_program(&image, |to| {
            to.write_all(b"half")?;
            Err(std::io::Error::other("changed"))
        });
        assert_eq!(refused.unwrap_err().to_string(), "changed");
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "old");
        super::replace_program(&image, |to| to.write_all(b"new")).unwrap();
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "new");
        assert_eq!(std::fs::metadata(&image).unwrap().permissions().mode() & 0o777, 0o755);
        // a name that is taken is not written through
        let beside = d.join(format!("Rusty ภาพ.AppImage.new-{}", std::process::id()));
        std::os::unix::fs::symlink(d.join("elsewhere"), &beside).unwrap();
        assert!(super::replace_program(&image, |to| to.write_all(b"x")).is_err());
        assert!(!d.join("elsewhere").exists());
        std::fs::remove_file(&beside).unwrap();
        assert!(super::replace_program(&d.join("gone"), |_| Ok(())).is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "nothing is left beside it");
        std::fs::remove_dir_all(&d).unwrap();
    }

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
