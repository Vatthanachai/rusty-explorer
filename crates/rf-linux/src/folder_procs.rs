//! rf-win's `folder_procs`: the programs that run from a folder, found and ended before the folder is removed (an add-on's folder).
//! On Linux the running programs are `/proc`'s: each process's `exe` link names its program; only this user's are looked at.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Whether `exe` lies inside `dir` (`dir` with or without a trailing separator). Linux names are compared as they are. Pure.
pub fn lies_in(exe: &Path, dir: &Path) -> bool {
    let dir = dir.as_os_str().as_encoded_bytes();
    let dir = &dir[..dir.len() - dir.iter().rev().take_while(|&&b| b == b'/').count()];
    let exe = exe.as_os_str().as_encoded_bytes();
    !dir.is_empty() && exe.len() > dir.len() + 1 && exe.starts_with(dir) && exe[dir.len()] == b'/'
}

/// The running processes of this user whose program file lies in `dir`: (process id, program).
pub fn running_in(dir: &Path) -> Vec<(u32, PathBuf)> {
    let me = rustix::process::getuid().as_raw();
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else { return out };
    for e in rd.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        if !e.metadata().is_ok_and(|m| m.uid() == me) {
            continue;
        }
        // (a program replaced since it started reads "… (deleted)": still the one that runs from there)
        let Ok(exe) = std::fs::read_link(e.path().join("exe")) else { continue };
        let exe = exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")).map(PathBuf::from).unwrap_or(exe);
        if lies_in(&exe, dir) {
            out.push((pid, exe));
        }
    }
    out
}

/// Ends every process whose program lies in `dir` (asked to end, then made to) and waits up to `wait` for them to be gone. Returns
/// how many were ended.
pub fn end_in(dir: &Path, wait: std::time::Duration) -> usize {
    use rustix::process::{Pid, Signal, kill_process};
    let found = running_in(dir);
    let mut ended = 0;
    for (pid, exe) in &found {
        let Some(p) = i32::try_from(*pid).ok().and_then(Pid::from_raw) else { continue };
        if kill_process(p, Signal::TERM).is_ok() {
            ended += 1;
            log::info!("ended {} ({pid}) before its folder is removed", exe.display());
        }
    }
    let until = std::time::Instant::now() + wait;
    let alive = |pid: u32| alive(pid);
    while found.iter().any(|(p, _)| alive(*p)) && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // (one that did not listen is made to)
    for (pid, _) in found.iter().filter(|(p, _)| alive(*p)) {
        if let Some(p) = i32::try_from(*pid).ok().and_then(Pid::from_raw) {
            let _ = kill_process(p, Signal::KILL);
        }
    }
    ended
}

/// Whether the process still runs: one that has ended but whose parent has not collected it yet (a zombie, state `Z` in its `stat`)
/// does not.
fn alive(pid: u32) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
    // (the state follows the name in brackets, which may itself hold any character)
    stat.rsplit_once(')').and_then(|(_, rest)| rest.trim_start().chars().next()).is_some_and(|s| s != 'Z' && s != 'X')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_lies_in_its_folder_and_not_in_a_folder_of_a_longer_name() {
        let dir = Path::new("/home/me/.config/rusty-explorer/addons/hyperdownload");
        assert!(lies_in(Path::new("/home/me/.config/rusty-explorer/addons/hyperdownload/hd"), dir));
        assert!(lies_in(Path::new("/home/me/.config/rusty-explorer/addons/hyperdownload/bin/x"), Path::new("/home/me/.config/rusty-explorer/addons/hyperdownload/")));
        assert!(!lies_in(Path::new("/home/me/.config/rusty-explorer/addons/hyperdownload2/x"), dir));
        assert!(!lies_in(Path::new("/home/me/.config/rusty-explorer/addons/hyperdownload"), dir));
        assert!(!lies_in(Path::new("/home/me/.config/rusty-explorer/addons/HyperDownload/x"), dir), "case matters on Linux");
        assert!(!lies_in(Path::new("/x"), Path::new("")));
    }

    /// A program copied into a folder and started from there is found, and ended.
    #[test]
    fn a_program_running_from_a_folder_is_found_and_ended() {
        let d = std::env::temp_dir().join(format!("rf-folder-procs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let Some(sleep) = crate::shell::find_program(std::ffi::OsStr::new("sleep")) else { return };
        let copy = d.join("sleeper");
        std::fs::copy(&sleep, &copy).unwrap();
        // (a test of another thread that starts a program while the copy is written holds it open for writing until that program
        // runs: starting it here is refused as "busy" for a moment, as in `openrules`)
        let mut tries = 0;
        let mut child = loop {
            match std::process::Command::new(&copy).arg("30").spawn() {
                Ok(child) => break child,
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 100 => tries += 1,
                Err(e) => panic!("{e}"),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while running_in(&d).is_empty() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let found = running_in(&d);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, child.id());
        assert_eq!(end_in(&d, std::time::Duration::from_secs(3)), 1);
        assert!(!child.wait().unwrap().success());
        let _ = std::fs::remove_dir_all(&d);
    }
}
