//! Where the programs look for a DLL that is asked for by its name alone (item 5 of the hardening plan).
//!
//! Windows' default order has the current folder and every folder on PATH in it, after System32. A DLL that Windows does not have
//! (an optional one a library tries, one of a feature that is not installed) is then taken from wherever the program was started,
//! such as a downloads folder with a planted DLL of that name, or from any folder on PATH. [`limit`] leaves the program's own folder
//! and System32.

/// DLLs asked for by name come from the program's folder and System32 only, not from the current folder or PATH. Call it first thing
/// in `main`. Not in rf-dialog: that DLL runs inside other programs, and their search order is theirs to set.
pub fn limit() -> bool {
    use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, SetDefaultDllDirectories};
    // SAFETY: a process-wide setting with no pointers; it can only make later loads by name look in fewer folders.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }.is_ok()
}
