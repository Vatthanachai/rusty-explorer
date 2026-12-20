//! rf-linux: the Linux platform layer, rf-win's counterpart (docs/linux-plan.th.md, step 2).
//!
//! rf-app takes this crate under rf-win's name on Linux (`rf_win = { package = "rf-linux" }`), so that its thousands of calls to
//! `rf_win::...` stay as they are: every module and name here is the one rf-win has. The modules of rf-win that never touch
//! Windows are not copied: they are rf-win's own files, compiled into this crate as well (`#[path]`), so a fix to one is a fix to
//! both. What only Windows has and rf-app asks for in many places is a small module that answers "there is none" (`glass`,
//! `preview_host`, `tray`). Like rf-win, every function here may block (disk, network): never call them on the UI thread.

#[path = "../../rf-win/src/design.rs"]
pub mod design;
// (only on Linux: one of its files has a call into Windows, which is left out there and has no `windows` crate here)
#[cfg(target_os = "linux")]
pub mod dock;
#[path = "../../rf-win/src/elf.rs"]
pub mod elf;
pub mod glass;
#[path = "../../rf-win/src/hash.rs"]
pub mod hash;
#[path = "../../rf-win/src/panic_net.rs"]
pub mod panic_net;
pub mod preview_host;
#[path = "../../rf-win/src/tr.rs"]
pub mod tr;
pub mod tray;
