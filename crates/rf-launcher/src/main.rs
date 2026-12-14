//! rustyfiles-launcher: put at the root of the install folder and of the portable zip as `rusty-explorer.exe`, in place of Velopack's
//! execution stub. Defender (Trojan:Win32/Wacatac !ml, issues 1200 and 1507) and other engines flag that stub: it is Velopack's
//! prebuilt binary with the app's icon and version written into it while packing, a new unsigned file every release. This one is
//! built from our source and says what it is.
//!
//! It does exactly what Velopack's stub does: start `Update.exe start -- <the arguments it was given>` next to itself, which starts
//! the current version (`current\rusty-explorer.exe`), finishing a pending update first. Shortcuts, the Run entry and the folder
//! association point at `current\rusty-explorer.exe` itself; this only serves whoever starts the root file (the portable zip, the folder).
//!
//! The release workflow swaps it in through `vpk pack --signTemplate` (scripts/vpk-sign.ps1): every file Velopack would sign passes
//! through that script, and what the script leaves there is what goes into the packages.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::os::windows::process::CommandExt;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    // DLLs asked for by name come from the program's folder and System32, not the current folder or PATH (hardening plan, item 5;
    // the same call as rf_win::dll_search::limit, which this tiny program does not link)
    // SAFETY: a process-wide setting with no pointers; it can only make later loads by name look in fewer folders.
    let _ = unsafe { windows::Win32::System::LibraryLoader::SetDefaultDllDirectories(windows::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) };
    let Ok(me) = std::env::current_exe() else { return ExitCode::FAILURE };
    let update = me.with_file_name("Update.exe");
    if !update.exists() {
        return ExitCode::FAILURE;
    }
    // (no console window for Update.exe: it is a console program)
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match Command::new(&update).arg("start").arg("--").args(std::env::args_os().skip(1)).creation_flags(CREATE_NO_WINDOW).spawn() {
        Ok(child) => {
            // the app's window may come to the front: it was the user who started this
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(child.id()) };
            ExitCode::SUCCESS
        }
        Err(_) => ExitCode::FAILURE,
    }
}
