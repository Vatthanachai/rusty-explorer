//! rf-linux: the Linux platform layer, rf-win's counterpart (docs/linux-plan.th.md, step 2).
//!
//! rf-app takes this crate under rf-win's name on Linux (`rf_win = { package = "rf-linux" }`), so that its thousands of calls to
//! `rf_win::...` stay as they are: every module and name here is the one rf-win has. The modules of rf-win that never touch
//! Windows are not copied: they are rf-win's own files, compiled into this crate as well (`#[path]`), so a fix to one is a fix to
//! both. What only Windows has and rf-app asks for in many places is a small module that answers "there is none" (`glass`,
//! `preview_host`, `tray`). Like rf-win, every function here may block (disk, network): never call them on the UI thread.

#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/accent.rs"]
pub mod accent;
#[cfg(target_os = "linux")]
pub mod activation;
#[cfg(target_os = "linux")]
pub mod app_icon;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/apppkg.rs"]
pub mod apppkg;
#[cfg(target_os = "linux")]
pub mod apps;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/appvolume.rs"]
pub mod appvolume;
#[cfg(target_os = "linux")]
pub mod appvolume_sys;
#[cfg(target_os = "linux")]
pub mod bench;
#[cfg(target_os = "linux")]
pub mod cert;
#[cfg(target_os = "linux")]
pub mod clipboard;
#[cfg(target_os = "linux")]
pub mod collate;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/compat.rs"]
pub mod compat;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/complete.rs"]
pub mod complete;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/convert.rs"]
pub mod convert;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/convert_audio.rs"]
pub mod convert_audio;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/convert_documents.rs"]
pub mod convert_documents;
#[cfg(target_os = "linux")]
pub mod convert_video;
#[cfg(target_os = "linux")]
pub mod copy_os;
#[cfg(target_os = "linux")]
pub mod credentials;
#[cfg(target_os = "linux")]
pub mod ctxmenu;
#[cfg(target_os = "linux")]
pub mod datefmt;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/dc_thumb.rs"]
pub mod dc_thumb;
#[path = "../../rf-win/src/design.rs"]
pub mod design;
#[cfg(target_os = "linux")]
pub mod desktop;
#[cfg(target_os = "linux")]
pub mod dialogs;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/diskusage.rs"]
pub mod diskusage;
#[cfg(target_os = "linux")]
pub mod dll_search;
// (the modules marked so are only on Linux: their files call Windows or Linux, and this crate is built on Windows too, as a member of
// the workspace, without the `windows` crate)
#[cfg(target_os = "linux")]
pub mod dnd;
#[cfg(target_os = "linux")]
pub mod dock;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/docs/mod.rs"]
pub mod docs;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/drive_kinds.rs"]
pub mod drive_kinds;
#[cfg(target_os = "linux")]
pub mod drives;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/drop_rules.rs"]
pub mod drop_rules;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/duplicates.rs"]
pub mod duplicates;
#[cfg(target_os = "linux")]
pub mod editors;
#[path = "../../rf-win/src/elf.rs"]
pub mod elf;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/embedded_thumb.rs"]
pub mod embedded_thumb;
#[cfg(target_os = "linux")]
pub mod encoding;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/engine_guard.rs"]
pub mod engine_guard;
#[cfg(target_os = "linux")]
pub mod everything;
#[cfg(target_os = "linux")]
pub mod explorer_catch;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/fastcopy.rs"]
pub mod fastcopy;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/fastdelete.rs"]
pub mod fastdelete;
#[cfg(target_os = "linux")]
pub mod fastrecycle;
#[cfg(target_os = "linux")]
pub mod fileactions;
#[cfg(target_os = "linux")]
pub mod fileinfo;
#[cfg(target_os = "linux")]
pub mod fileops;
#[cfg(target_os = "linux")]
pub mod folder_custom;
#[cfg(test)]
mod fuzz;
#[cfg(target_os = "linux")]
mod gvfs_meta;
#[cfg(target_os = "linux")]
pub mod folder_procs;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/foldersize.rs"]
pub mod foldersize;
#[cfg(target_os = "linux")]
pub mod font_probe;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/ftp.rs"]
pub mod ftp;
#[cfg(target_os = "linux")]
mod ftp_os;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/git.rs"]
pub mod git;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/git_program.rs"]
pub mod git_program;
pub mod glass;
#[path = "../../rf-win/src/hash.rs"]
pub mod hash;
#[cfg(target_os = "linux")]
pub mod holders;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/handover.rs"]
pub mod handover;
#[cfg(target_os = "linux")]
mod handover_os;
#[cfg(target_os = "linux")]
pub mod hotkey;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/indexer.rs"]
pub mod indexer;
#[cfg(target_os = "linux")]
pub mod inproc_thumbs;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/internet_shortcut.rs"]
pub mod internet_shortcut;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/journal.rs"]
pub mod journal;
#[cfg(target_os = "linux")]
pub mod jumplist;
#[cfg(target_os = "linux")]
pub mod keys;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/known.rs"]
pub mod known;
#[cfg(target_os = "linux")]
pub mod libraries;
#[cfg(target_os = "linux")]
pub mod listing;
pub mod localized;
#[cfg(target_os = "linux")]
pub mod lockers;
#[cfg(target_os = "linux")]
pub mod look;
#[cfg(target_os = "linux")]
pub mod memory;
#[cfg(target_os = "linux")]
pub mod menu_theme;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/mft.rs"]
pub mod mft;
pub mod mounts;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/nameindex.rs"]
pub mod nameindex;
#[cfg(target_os = "linux")]
pub mod neighbours;
#[cfg(target_os = "linux")]
pub mod network;
#[cfg(target_os = "linux")]
pub mod openrules;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/organize.rs"]
pub mod organize;
#[cfg(target_os = "linux")]
pub mod os_ext;
#[cfg(target_os = "linux")]
pub mod osver;
#[cfg(target_os = "linux")]
pub mod overlays;
#[cfg(target_os = "linux")]
pub mod package;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/pane_picture.rs"]
pub mod pane_picture;
#[path = "../../rf-win/src/panic_net.rs"]
pub mod panic_net;
#[cfg(target_os = "linux")]
pub mod pe;
#[cfg(target_os = "linux")]
pub mod picker_uia;
#[cfg(target_os = "linux")]
pub mod pkgverbs;
#[cfg(target_os = "linux")]
pub mod portable;
#[cfg(target_os = "linux")]
pub mod press_activate;
#[cfg(target_os = "linux")]
pub mod props;
pub mod preview_host;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/propcols.rs"]
pub mod propcols;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/psd_thumb.rs"]
pub mod psd_thumb;
#[cfg(target_os = "linux")]
pub mod recent_files;
#[cfg(target_os = "linux")]
pub mod recycle;
#[cfg(target_os = "linux")]
pub mod recycle_settings;
#[cfg(target_os = "linux")]
pub mod removal;
#[cfg(target_os = "linux")]
pub mod rotate;
#[cfg(target_os = "linux")]
pub mod runcmd;
#[cfg(target_os = "linux")]
pub mod runfind;
#[cfg(target_os = "linux")]
pub mod scrollbars;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/search.rs"]
pub mod search;
#[cfg(target_os = "linux")]
pub mod security;
#[cfg(target_os = "linux")]
pub mod sendto;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/settingscat.rs"]
pub mod settingscat;
#[cfg(target_os = "linux")]
pub mod share;
#[cfg(target_os = "linux")]
pub mod shell;
#[cfg(target_os = "linux")]
pub mod shellfolder;
#[cfg(target_os = "linux")]
pub mod shortcut;
#[cfg(target_os = "linux")]
pub mod signature;
#[cfg(target_os = "linux")]
pub mod single_instance;
#[cfg(target_os = "linux")]
pub mod smb;
#[cfg(target_os = "linux")]
pub mod sound;
pub mod sta;
#[cfg(target_os = "linux")]
pub mod statepipe;
#[cfg(target_os = "linux")]
pub mod switcher;
#[cfg(target_os = "linux")]
pub mod syncroots;
#[cfg(target_os = "linux")]
pub mod sysparams;
#[cfg(target_os = "linux")]
pub mod taskbar_progress;
#[cfg(target_os = "linux")]
pub mod tasklist;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/thumb_disk.rs"]
pub mod thumb_disk;
#[cfg(target_os = "linux")]
pub mod thumb_os;
#[cfg(target_os = "linux")]
pub mod thumbnailers;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/thumbs.rs"]
pub mod thumbs;
#[cfg(target_os = "linux")]
pub mod toast_post;
#[path = "../../rf-win/src/tr.rs"]
pub mod tr;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/transfer.rs"]
pub mod transfer;
pub mod tray;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/tree_watch.rs"]
pub mod tree_watch;
#[cfg(target_os = "linux")]
pub mod ui_watch;
#[cfg(target_os = "linux")]
pub mod usn;
pub mod vfiles;
#[cfg(target_os = "linux")]
pub mod volume;
#[cfg(target_os = "linux")]
#[path = "../../rf-win/src/watch.rs"]
pub mod watch;
pub mod window;
#[cfg(target_os = "linux")]
pub mod wsearch;

#[cfg(target_os = "linux")]
pub use known::{KnownFolder, known_folders};
#[cfg(target_os = "linux")]
pub use drives::{Drive, DriveKind, list_drives};
#[cfg(target_os = "linux")]
pub use listing::{ListError, has_subfolder, list_dir, stat_entry};

/// Milliseconds since this process was created (start-up timing); 0 when the system does not say.
#[cfg(target_os = "linux")]
pub fn process_age_ms() -> u64 {
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    process_age(&read("/proc/self/stat"), &read("/proc/uptime")).unwrap_or(0)
}

/// [`process_age_ms`] from the two files' texts. The start is field 22 of `stat`, in hundredths of a second since the system's start
/// (the kernel reports it so on every PC); the second field is the program's name in brackets, which may hold spaces and brackets.
#[cfg(any(target_os = "linux", test))]
fn process_age(stat: &str, uptime: &str) -> Option<u64> {
    let started: u64 = stat.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()?;
    let up: f64 = uptime.split_whitespace().next()?.parse().ok()?;
    Some(((up * 1000.0) as u64).saturating_sub(started.saturating_mul(10)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_age_of_a_process_whose_name_has_brackets() {
        let stat = "42 (a ) b) S 1 42 42 0 -1 4194304 100 0 0 0 1 2 0 0 20 0 1 0 12345 1000 10 18446744073709551615";
        assert_eq!(super::process_age(stat, "130.50 99.00\n"), Some(7_050));
        assert_eq!(super::process_age("", ""), None);
        assert_eq!(super::process_age("42 (x) S 1", "1 1"), None);
        assert_eq!(super::process_age(stat, "1.0 1.0"), Some(0), "a clock behind the start is no huge age");
    }
}
