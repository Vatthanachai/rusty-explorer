//! `dll_search::limit` (item 5 of the hardening plan), in a test program of its own: it changes the process's DLL search order and
//! its current folder for good, which other tests running beside it must not see.

use std::path::PathBuf;

use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::core::PCWSTR;

/// Loads `name` the way a library asks for a DLL by its name alone; true when it loaded.
fn loads(name: &str) -> bool {
    let w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    match unsafe { LoadLibraryW(PCWSTR(w.as_ptr())) } {
        Ok(m) => {
            let _ = unsafe { FreeLibrary(m) };
            true
        }
        Err(_) => false,
    }
}

#[test]
fn a_dll_in_the_current_folder_is_not_loaded_by_name() {
    // a real DLL under a name Windows does not have, in a folder of its own that becomes the current folder: the planted DLL of a
    // downloads folder the program was started from
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32");
    let dir = std::env::temp_dir().join(format!("rf-dll-search-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(system.join("version.dll"), dir.join("rf_cwd_probe.dll")).unwrap();
    let was = std::env::current_dir().unwrap();
    std::env::set_current_dir(&dir).unwrap();

    // Windows' default order: found in the current folder (else this test would prove nothing)
    assert!(loads("rf_cwd_probe.dll"), "the current folder is not searched even without the limit");
    assert!(rf_win::dll_search::limit());
    assert!(!loads("rf_cwd_probe.dll"), "a DLL in the current folder is still loaded by name");
    // Windows' own DLLs still load by name (some of them are not KnownDLLs: they are found in System32)
    for name in ["mpr.dll", "mfplat.dll", "powrprof.dll", "uxtheme.dll"] {
        assert!(loads(name), "{name} no longer loads");
    }

    std::env::set_current_dir(was).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
