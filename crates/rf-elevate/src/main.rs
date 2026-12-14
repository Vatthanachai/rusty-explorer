//! `rustyfiles-elevated`: see the crate's comment. No window, no console: it is started by Windows' prompt (install, uninstall) or by
//! the scheduled task (serve).
#![windows_subsystem = "windows"]

fn main() {
    // DLLs asked for by name come from the program's folder and System32, not the current folder or PATH (hardening plan, item 5;
    // the same call as rf_win::dll_search::limit, which this tiny program does not link)
    // SAFETY: a process-wide setting with no pointers; it can only make later loads by name look in fewer folders.
    #[cfg(windows)]
    let _ = unsafe { windows::Win32::System::LibraryLoader::SetDefaultDllDirectories(windows::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match rf_elevate::parse_args(&args) {
        None => rf_elevate::exit::BAD_ARGS,
        #[cfg(windows)]
        Some(rf_elevate::Command::Install { sid }) => rf_elevate::win::install(&sid),
        #[cfg(windows)]
        Some(rf_elevate::Command::Uninstall { sid }) => rf_elevate::win::uninstall(&sid),
        #[cfg(windows)]
        Some(rf_elevate::Command::Serve) => rf_elevate::win::serve(),
        #[cfg(not(windows))]
        Some(_) => rf_elevate::exit::FAILED,
    };
    std::process::exit(code as i32);
}
