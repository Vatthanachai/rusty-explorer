//! rf-win's `editors`: the code editors installed, for the "Open in editor" button (Settings > Developer tools). On Linux the
//! editors we know by name are looked for by their commands in `PATH`'s absolute folders, where their packages (deb, rpm, snap, the
//! distributions' own) put them. Everything here only reads.
//!
//! The look itself blocks (a few file checks): [`refresh`] and [`installed`] are for a thread that may wait, [`peek`] is for the
//! interface.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// An editor that is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    pub name: &'static str,
    pub exe: PathBuf,
}

/// An editor we know: the name we show and its commands, the usual one first. The commands are their packages' usual ones (Zed is
/// `zeditor` where the distribution's `zed` is another program), tried on no machine of ours.
const KNOWN: &[(&str, &[&str])] = &[
    ("VS Code", &["code"]),
    ("VS Code Insiders", &["code-insiders"]),
    ("Cursor", &["cursor"]),
    ("Windsurf", &["windsurf"]),
    ("Antigravity", &["antigravity"]),
    ("Kiro", &["kiro"]),
    ("VSCodium", &["codium"]),
    ("Trae", &["trae"]),
    ("Zed", &["zeditor", "zed"]),
];

/// A list is taken as it is for this long before it is looked for again (an editor installed while the app runs is found then).
const FRESH: Duration = Duration::from_secs(15);

/// The known editors `find` finds, in [`KNOWN`]'s order.
fn detect_with(find: impl Fn(&str) -> Option<PathBuf>) -> Vec<Editor> {
    KNOWN.iter().filter_map(|(name, commands)| commands.iter().find_map(|c| find(c)).map(|exe| Editor { name, exe })).collect()
}

fn detect() -> Vec<Editor> {
    detect_with(|c| crate::shell::find_program(std::ffi::OsStr::new(c)))
}

/// Windows' uninstall entries, which find a program installed anywhere. Linux has none to read: `None`.
pub fn registered_program(_name: &str, _exe: &str) -> Option<PathBuf> {
    None
}

struct State {
    list: Vec<Editor>,
    at: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State { list: Vec::new(), at: None });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The list as it was last found, and whether that was a moment ago. Never blocks.
pub fn peek() -> (Vec<Editor>, bool) {
    let s = state();
    (s.list.clone(), s.at.is_some_and(|t| t.elapsed() < FRESH))
}

/// Looks for the editors and keeps the list; says whether it is another list than before. Blocking.
pub fn refresh() -> bool {
    let list = detect();
    let mut s = state();
    let changed = s.list != list;
    *s = State { list, at: Some(Instant::now()) };
    changed
}

/// The installed editors, looked for now unless that was done a moment ago. Blocking.
pub fn installed() -> Vec<Editor> {
    let (list, fresh) = peek();
    if fresh {
        return list;
    }
    refresh();
    peek().0
}

/// The name of the editor a program is, when it is one of the installed ones (for a setting that holds a path). Linux paths are
/// compared as they are: case matters there.
pub fn name_of(list: &[Editor], exe: &Path) -> Option<&'static str> {
    list.iter().find(|e| e.exe == exe).map(|e| e.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_editors_are_found_by_their_commands_in_order() {
        let on = ["codium", "zed", "code"];
        let found = detect_with(|c| on.contains(&c).then(|| PathBuf::from(format!("/usr/bin/{c}"))));
        let names: Vec<&str> = found.iter().map(|e| e.name).collect();
        assert_eq!(names, ["VS Code", "VSCodium", "Zed"]);
        assert_eq!(name_of(&found, Path::new("/usr/bin/zed")), Some("Zed"));
        assert_eq!(name_of(&found, Path::new("/usr/bin/ZED")), None);
        // Zed's own command comes first when both are there
        let both = detect_with(|c| matches!(c, "zed" | "zeditor").then(|| PathBuf::from(format!("/usr/bin/{c}"))));
        assert_eq!(both[0].exe, PathBuf::from("/usr/bin/zeditor"));
        assert!(registered_program("QuickLook", "QuickLook.exe").is_none());
    }
}
