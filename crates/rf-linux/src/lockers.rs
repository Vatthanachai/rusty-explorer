//! rf-win's `lockers`: which programs hold files open, for the "file in use" prompt. On Linux an open file does not stop a delete
//! or a move, but a program still working on it is worth knowing about: `/proc`'s `fd` links say which files each process holds,
//! and its `cwd` which folder it works in. Only this user's processes are looked at (another's cannot be read anyway).

use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// At most this many files of a folder are asked about (rf-win's bound; here a folder is matched by its path, so it is not reached).
pub const MAX_FILES: usize = 2000;

/// A program that holds one of the files open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locker {
    pub pid: u32,
    /// The program's name (`comm`: "libreoffice", "vlc").
    pub name: String,
}

/// This user's processes, but this one: (process id, its folder under `/proc`).
fn processes() -> Vec<(u32, PathBuf)> {
    let me = rustix::process::getuid().as_raw();
    let own = std::process::id();
    let Ok(rd) = std::fs::read_dir("/proc") else { return Vec::new() };
    rd.flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.parse::<u32>().ok()?, e.path())))
        .filter(|(pid, p)| *pid != own && std::fs::metadata(p).is_ok_and(|m| m.uid() == me))
        .collect()
}

fn name_of(proc_dir: &Path) -> String {
    std::fs::read_to_string(proc_dir.join("comm")).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// Whether `held` is one of `paths`, or inside one of them that is a folder. Pure.
fn touches(held: &Path, paths: &[PathBuf]) -> bool {
    paths.iter().any(|p| held == p || held.starts_with(p))
}

/// The programs that hold `paths` (files, or anything inside folders) open, and those working in one of the folders. Blocking: off
/// the UI thread.
pub fn who_holds(paths: &[PathBuf]) -> anyhow::Result<Vec<Locker>> {
    // (as the processes name them: a link's own path is not what they hold)
    let paths: Vec<PathBuf> = paths.iter().map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())).collect();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (pid, dir) in processes() {
        let holds = std::fs::read_dir(dir.join("fd")).into_iter().flatten().flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|t| touches(&t, &paths)))
            || std::fs::read_link(dir.join("cwd")).is_ok_and(|c| touches(&c, &paths));
        if holds && seen.insert(pid) {
            out.push(Locker { pid, name: name_of(&dir) });
        }
    }
    Ok(out)
}

/// The programs working in one of `dirs` (their current folder is there).
pub fn working_in(dirs: &[PathBuf]) -> Vec<Locker> {
    let dirs: Vec<PathBuf> = dirs.iter().map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())).collect();
    processes()
        .into_iter()
        .filter(|(_, dir)| std::fs::read_link(dir.join("cwd")).is_ok_and(|c| touches(&c, &dirs)))
        .map(|(pid, dir)| Locker { pid, name: name_of(&dir) })
        .collect()
}

/// Whether the prompt may offer to close it: one of this user's processes that still runs.
pub fn can_close(l: &Locker) -> bool {
    running(l.pid)
}

/// Asks a program to end (it may save first). Returns how many were asked: 1 or 0.
pub fn ask_to_close(pid: u32) -> usize {
    use rustix::process::{Pid, Signal, kill_process};
    let Some(p) = i32::try_from(pid).ok().and_then(Pid::from_raw) else { return 0 };
    usize::from(kill_process(p, Signal::TERM).is_ok())
}

/// Ends a program without asking.
pub fn end(pid: u32) -> anyhow::Result<()> {
    use rustix::process::{Pid, Signal, kill_process};
    let p = i32::try_from(pid).ok().and_then(Pid::from_raw).ok_or_else(|| anyhow::anyhow!("no such process"))?;
    kill_process(p, Signal::KILL)?;
    Ok(())
}

pub fn running(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_path_is_the_file_or_inside_the_folder() {
        let paths = [PathBuf::from("/home/u/doc.odt"), PathBuf::from("/home/u/project")];
        assert!(touches(Path::new("/home/u/doc.odt"), &paths));
        assert!(touches(Path::new("/home/u/project/src/a.rs"), &paths));
        assert!(!touches(Path::new("/home/u/project2/a.rs"), &paths));
        assert!(!touches(Path::new("/home/u/doc.odt.bak"), &paths));
    }

    /// A program that holds a file open, and one that works in a folder, are both found; this process is never one of them.
    #[test]
    fn a_program_holding_a_file_is_found() {
        let d = std::env::temp_dir().join(format!("rf-lockers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("held.txt");
        std::fs::write(&f, b"x").unwrap();
        let _mine = std::fs::File::open(&f).unwrap();
        // (a program another test is starting is a copy of this process until it runs, for a moment)
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !who_holds(&[f.clone()]).unwrap().is_empty() {
            assert!(std::time::Instant::now() < until, "this process does not count");
        }
        let Some(sh) = crate::shell::find_program(std::ffi::OsStr::new("sh")) else { return };
        // (holds the file open on its standard input, and works in the folder)
        let mut child = std::process::Command::new(sh).args(["-c", "sleep 30"]).current_dir(&d).stdin(std::fs::File::open(&f).unwrap()).spawn().unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut found = Vec::new();
        while !found.iter().any(|l: &Locker| l.pid == child.id()) && std::time::Instant::now() < until {
            found = who_holds(&[f.clone()]).unwrap();
        }
        assert!(found.iter().any(|l| l.pid == child.id()), "{found:?}");
        assert!(working_in(&[d.clone()]).iter().any(|l| l.pid == child.id()));
        assert!(found.iter().any(|l| l.pid == child.id() && can_close(l)));
        assert_eq!(ask_to_close(child.id()), 1);
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&d);
    }
}
