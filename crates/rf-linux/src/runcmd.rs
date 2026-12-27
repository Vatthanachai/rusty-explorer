//! rf-win's `runcmd`: looking for and starting the program of a command typed into the address field (GitHub issue 14), the way a
//! desktop's run box does it on Linux.
//!
//! The rules that decide whether the text is a command at all are in `rf_core::addrcmd`. A program typed with a folder part
//! (`/opt/x/run`, `bin/tool`) is taken from there only (a relative one from the folder that is open); a bare name is looked for in
//! the folders of `PATH`, never in the folder that is open (a file planted in a downloaded folder must not start by typing a
//! well-known name). A program is a file that may be run (an execute bit). The arguments are split as the desktops' run boxes split
//! them (GLib's `g_shell_parse_argv`): spaces, quotes and backslashes, with no shell in between.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rf_core::addrcmd::{self, CommandLine};

/// A program that was found, and the arguments to give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub exe: PathBuf,
    pub args: String,
}

/// Is `p` a file a program can be started from: a file (or a link to one) with an execute bit.
pub fn is_program_file(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The folders a bare program name is searched in: those of `PATH`, in order, the absolute ones only (an empty or relative entry
/// would be the folder the app was started in).
pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            if d.is_absolute() && !dirs.contains(&d) {
                dirs.push(d);
            }
        }
    }
    dirs
}

/// Looks for the program of the first reading of `readings` that names one. `work_dir` is the folder a relative program is
/// taken from.
pub fn find(readings: &[CommandLine], work_dir: &Path) -> Option<Found> {
    find_with(readings, work_dir, &search_dirs(), &|_| None, &is_program_file)
}

/// [`find`] with the world passed in (tests use folders they made themselves). `_app_paths` is Windows' registry of programs, which
/// Linux has not: kept so a caller is written once.
pub fn find_with(
    readings: &[CommandLine],
    work_dir: &Path,
    dirs: &[PathBuf],
    _app_paths: &dyn Fn(&str) -> Option<PathBuf>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<Found> {
    for r in readings {
        let program = addrcmd::expand_vars(r.program.trim(), &|n| std::env::var(n).ok());
        if program.is_empty() {
            continue;
        }
        // (a name is run as it is: Linux adds no extension)
        let hit = if program.contains('/') {
            Some(work_dir.join(&program)).filter(|p| is_file(p))
        } else {
            dirs.iter().map(|d| d.join(&program)).find(|p| is_file(p))
        };
        if let Some(exe) = hit {
            return Some(Found { exe, args: r.args.clone() });
        }
    }
    None
}

/// What starting a program came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    Yes,
    /// Windows' consent prompt declined; never on Linux.
    Declined,
    /// Never on Linux: the program is started, or it is not.
    Pending,
    /// The program could not be started (its arguments do not parse, it ended at once with an error): the message for the user.
    Failed(String),
}

/// How long [`start`] listens for a program that ends at once with an error.
const START_WAIT: Duration = Duration::from_millis(600);

/// Starts `found` with its arguments as typed and `work_dir` as the working directory. Call it from a worker thread (it listens up
/// to [`START_WAIT`]).
pub fn start(found: &Found, work_dir: &Path) -> Started {
    let args = match split_args(&found.args) {
        Ok(a) => a,
        Err(e) => return Started::Failed(e.to_string()),
    };
    let mut c = std::process::Command::new(&found.exe);
    c.args(args).current_dir(work_dir);
    match crate::shell::start(c, START_WAIT) {
        Ok(()) => Started::Yes,
        Err(e) => Started::Failed(e.to_string()),
    }
}

/// The arguments of a command line, split as GLib's `g_shell_parse_argv` does: blanks between arguments; inside single quotes
/// everything is as written; inside double quotes a backslash escapes only `"`, `\`, `$` and `` ` ``; elsewhere a backslash takes the
/// next character as it is. An open quote is an error.
fn split_args(s: &str) -> anyhow::Result<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut started = false;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            ' ' | '\t' | '\n' => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            '\'' => {
                started = true;
                loop {
                    match it.next() {
                        Some('\'') => break,
                        Some(c) => cur.push(c),
                        None => anyhow::bail!("a quote is not closed"),
                    }
                }
            }
            '"' => {
                started = true;
                loop {
                    match it.next() {
                        Some('"') => break,
                        Some('\\') => match it.next() {
                            Some(c @ ('"' | '\\' | '$' | '`')) => cur.push(c),
                            Some(c) => {
                                cur.push('\\');
                                cur.push(c);
                            }
                            None => anyhow::bail!("a quote is not closed"),
                        },
                        Some(c) => cur.push(c),
                        None => anyhow::bail!("a quote is not closed"),
                    }
                }
            }
            '\\' => {
                started = true;
                if let Some(c) = it.next() {
                    // (a backslash before a line break joins the lines)
                    if c != '\n' {
                        cur.push(c);
                    }
                }
            }
            c => {
                started = true;
                cur.push(c);
            }
        }
    }
    if started {
        out.push(cur);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cl(p: &str, a: &str) -> CommandLine {
        CommandLine { program: p.into(), args: a.into() }
    }

    /// A folder of this test's own, removed at the end.
    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir().join(format!("rf-runcmd-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Temp(p)
        }
        fn file(&self, rel: &str, mode: u32) -> PathBuf {
            use std::os::unix::fs::PermissionsExt;
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
            p
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_bare_name_is_searched_in_the_folders_and_never_in_the_open_one() {
        let t = Temp::new("bare");
        let (a, b) = (t.0.join("a"), t.0.join("b"));
        let in_b = t.file("b/tool", 0o755);
        t.file("a/tool", 0o644);
        let found = find_with(&[cl("tool", "-x y")], &t.0, &[a.clone(), b.clone()], &|_| None, &is_program_file);
        assert_eq!(found, Some(Found { exe: in_b, args: "-x y".into() }), "a file that may not be run is no program");
        t.file("planted", 0o755);
        assert_eq!(find_with(&[cl("planted", "")], &t.0, &[a, b], &|_| None, &is_program_file), None);
        std::fs::create_dir_all(t.0.join("c/dir")).unwrap();
        assert_eq!(find_with(&[cl("dir", "")], &t.0, &[t.0.join("c")], &|_| None, &is_program_file), None, "a folder is no program");
    }

    #[test]
    fn a_program_with_a_folder_part_is_taken_from_there() {
        let t = Temp::new("dirpart");
        let exe = t.file("My Tools/run it", 0o755);
        let abs = exe.to_string_lossy().into_owned();
        assert_eq!(find_with(&[cl(&abs, "-q")], Path::new("/nowhere"), &[], &|_| None, &is_program_file), Some(Found { exe: exe.clone(), args: "-q".into() }));
        assert_eq!(find_with(&[cl("My Tools/run it", "")], &t.0, &[], &|_| None, &is_program_file).map(|f| f.exe), Some(exe.clone()));
        assert_eq!(find_with(&[cl("My Tools/run it", "")], &t.0.join("My Tools"), &[], &|_| None, &is_program_file), None);
        // a path with spaces is quoted, as in a shell (an unquoted one is read at its spaces only for a Windows drive path)
        let readings = rf_core::addrcmd::split_command(&format!("\"{abs}\" status"));
        assert_eq!(find_with(&readings, &t.0, &[], &|_| None, &is_program_file), Some(Found { exe, args: "status".into() }));
    }

    #[test]
    fn arguments_are_split_as_the_run_boxes_split_them() {
        let s = |t: &str| split_args(t).unwrap();
        assert_eq!(s("  -a  b "), ["-a", "b"]);
        assert_eq!(s(r#"'a b' "c \"d\" \x" e\ f"#), ["a b", r#"c "d" \x"#, "e f"]);
        assert_eq!(s(r#"x''y "" ''"#), ["xy", "", ""]);
        assert_eq!(s("$HOME `id`"), ["$HOME", "`id`"], "no shell: nothing is expanded");
        assert!(split_args("'open").is_err() && split_args("\"open").is_err());
        assert!(s("").is_empty());
    }

    /// A program that ends at once with an error says so; one that runs is started.
    #[test]
    fn a_program_starts_with_its_arguments_in_the_folder() {
        let t = Temp::new("start");
        let Some(sh) = crate::shell::find_program(std::ffi::OsStr::new("sh")) else { return };
        let out = t.0.join("out");
        let found = Found { exe: sh.clone(), args: format!("-c 'pwd > \"$0\"' '{}'", out.display()) };
        assert_eq!(start(&found, &t.0), Started::Yes);
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !out.exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(std::fs::read_to_string(&out).unwrap().trim(), t.0.to_string_lossy());
        assert!(matches!(start(&Found { exe: sh, args: "-c 'exit 3'".into() }, &t.0), Started::Failed(_)));
    }

    #[test]
    fn fuzz_a_changed_command_line() {
        crate::fuzz::changed_text(&[r#"a 'b \ c' "d \" \x" e\ f"#], 5000, |t| drop(split_args(t)));
    }
}
