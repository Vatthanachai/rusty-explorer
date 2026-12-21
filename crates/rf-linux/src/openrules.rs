//! rf-win's `openrules`: opening a file the way the user set it up, with their own program for its type when there is one
//! (`rf_core::openrules`), else with the desktop's default (`shell::open`, `xdg-open`). The rules are the same table as on Windows;
//! the program is started with the file as one argument of its own, never through a command line (a path may hold any character).
//! The opening happens on whatever thread asks (never the interface's: a program is listened to for a moment).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use rf_core::openrules::{self, OpenRule};

static RULES: RwLock<Option<Arc<Vec<OpenRule>>>> = RwLock::new(None);

/// The user's lists, as the settings have them now.
pub fn set(rules: Vec<OpenRule>) {
    if let Ok(mut r) = RULES.write() {
        *r = Some(Arc::new(rules));
    }
}

/// The lists the process follows.
pub fn rules() -> Arc<Vec<OpenRule>> {
    RULES.read().ok().and_then(|r| r.clone()).unwrap_or_default()
}

/// The user's programs for this file ("Open with"), in their order; empty when its type has no list.
pub fn programs_for(path: &Path) -> Vec<String> {
    match openrules::ext_of(path) {
        Some(ext) => openrules::programs_for(&rules(), &ext).to_vec(),
        None => Vec::new(),
    }
}

/// How a file was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    /// The desktop's default for the type.
    Default,
    /// The user's program for the type.
    With(String),
    /// The user's program could not be started (moved, removed): the desktop's default opened the file instead.
    Fallback { program: String, error: String },
}

/// What a double click on this file opens it with: the user's program, or `None` for the desktop's default. A folder is never a
/// rule's (a folder can be called "notes.js").
pub fn default_for(path: &Path, rules: &[OpenRule], is_dir: impl Fn(&Path) -> bool) -> Option<String> {
    let ext = openrules::ext_of(path)?;
    let program = openrules::default_program(rules, &ext)?;
    (!is_dir(path)).then(|| program.to_string())
}

/// Opens a file as a double click does: with the user's program for its type when there is one, else with the desktop's default. A
/// program that cannot be started does not leave the file unopened: the default is used and the answer says so.
pub fn open(path: &Path) -> anyhow::Result<Opened> {
    let Some(program) = default_for(path, &rules(), |p| p.is_dir()) else {
        crate::shell::open(path)?;
        return Ok(Opened::Default);
    };
    match open_in(&program, path) {
        Ok(()) => Ok(Opened::With(program)),
        Err(e) => {
            log::warn!("open rules: {program:?} could not be started for {path:?}: {e:#}");
            crate::shell::open(path)?;
            Ok(Opened::Fallback { program, error: format!("{e:#}") })
        }
    }
}

/// [`open`]. (On Windows a packaged app is told the folder's order for its Previous and Next; the desktop has no such request.)
pub fn open_in_order(path: &Path, _key: rf_core::sort::SortKey, _ascending: bool) -> anyhow::Result<Opened> {
    open(path)
}

/// Opens files of one folder at once, one by one: `xdg-open` takes one file, and the desktop's programs that keep one copy running
/// gather the files themselves. Blocks: call off the interface's thread.
pub fn open_many(files: Vec<PathBuf>) {
    for f in files {
        if let Err(e) = open(&f) {
            log::warn!("open {f:?}: {e:#}");
        }
    }
}

/// How long a program the user chose is listened to for a failure to start (one still running after this has the file).
const ANSWER: Duration = Duration::from_millis(600);

/// Starts `program` with the file as its argument, in the file's folder (what "Open with" does for a program the user chose). The
/// program is a path, or a name looked for in `PATH`'s absolute folders.
pub fn open_in(program: &str, file: &Path) -> anyhow::Result<()> {
    let exe = crate::shell::find_program(std::ffi::OsStr::new(program)).ok_or_else(|| anyhow::anyhow!("{program}: not found"))?;
    let mut c = Command::new(exe);
    // (never an argument that reads as an option)
    let arg = if file.as_os_str().as_encoded_bytes().starts_with(b"-") { Path::new(".").join(file) } else { file.to_path_buf() };
    c.arg(arg);
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        c.current_dir(dir);
    }
    crate::shell::start(c, ANSWER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(exts: &[&str], programs: &[&str], double_click: bool) -> OpenRule {
        OpenRule { exts: exts.iter().map(|s| s.to_string()).collect(), programs: programs.iter().map(|s| s.to_string()).collect(), double_click }
    }

    #[test]
    fn a_double_click_takes_the_users_program_only_for_a_file_of_a_listed_type() {
        let rules = [rule(&["log"], &["/usr/bin/kate", "gedit"], true), rule(&["sh"], &["/usr/bin/kate"], false)];
        let file = |_: &Path| false;
        assert_eq!(default_for(Path::new("/home/u/App.LOG"), &rules, file), Some("/usr/bin/kate".into()));
        assert_eq!(default_for(Path::new("/home/u/notes.txt"), &rules, file), None);
        assert_eq!(default_for(Path::new("/home/u/run.sh"), &rules, file), None, "the list leaves the double click to the desktop");
        assert_eq!(default_for(Path::new("/home/u/backup.log"), &rules, |_| true), None, "a folder stays a folder");
    }

    #[test]
    fn a_program_that_is_not_there_is_an_error() {
        assert!(open_in("/nonexistent/no-such-program", Path::new("/tmp/a.txt")).is_err());
        assert!(open_in("no-such-program-rf", Path::new("/tmp/a.txt")).is_err());
        assert!(open_in("", Path::new("/tmp/a.txt")).is_err());
    }

    /// The program gets the file as one argument, spaces, quotes and a leading dash included, and runs in the file's folder.
    #[test]
    fn the_file_reaches_the_program_as_it_is() {
        let d = std::env::temp_dir().join(format!("rf-openrules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let script = d.join("prog.sh");
        std::fs::write(&script, "#!/bin/sh\nprintf '%s|%s|%s' \"$#\" \"$1\" \"$(pwd)\" > got.txt\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let file = d.join("-a \"b\" $c.txt");
        std::fs::write(&file, b"x").unwrap();
        // (a test of another thread that starts a program at the moment the script was written holds the script open for writing in
        // its child until that child execs: the exec here then fails with ETXTBSY, os error 26, for a moment)
        let mut tries = 0;
        while let Err(e) = open_in(&script.to_string_lossy(), &file) {
            tries += 1;
            assert!(tries < 100 && format!("{e:#}").contains("os error 26"), "{e:#}");
            std::thread::sleep(Duration::from_millis(20));
        }
        let got = d.join("got.txt");
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !got.exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = std::fs::read_to_string(&got).unwrap();
        assert_eq!(text, format!("1|{}|{}", file.display(), d.display()));
        let _ = std::fs::remove_dir_all(&d);
    }
}
