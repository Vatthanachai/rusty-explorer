//! Which file types have their shell thumbnail made inside the process that asks for it.
//!
//! The shell makes most thumbnails in a surrogate process of its own (`dllhost.exe`, the thumbnail cache's COM surrogate): a picture,
//! PDF or video that crashes its handler ends that process, not ours. Two kinds of handler are loaded into the caller instead
//! (measured on Windows 11 26300, docs/look-helper-progress.th.md): an `IThumbnailProvider` whose class sets `DisableProcessIsolation`
//! (3MF, FreeCAD, Windows themes) and an old `IExtractImage` handler of a type that has no `IThumbnailProvider` (OpenOffice documents,
//! old Visio drawings, fonts). Those thumbnails are made in a helper process (`thumbs::set_shell_elsewhere`), so that a broken file
//! ends the helper and not the file manager (hardening plan, item 3).
//!
//! The answer comes from the registry, the same way the shell finds the handler (`AssocQueryStringW`), so it covers whatever the
//! user has installed; it is kept per extension for the run.
//!
//! Icons have no surrogate at all: a type's icon handler (`shellex\IconHandler`, `IExtractIcon`) is always loaded into the process
//! that asks for the icon, and reads the file to pick it (measured: Office's `msoxev.dll` for .rels, Visual Studio's
//! `VSFileHandler_64.dll` for .sln). The ones that are another program's are asked in a helper as well (`icon_by_others`); Windows'
//! own (shortcuts, Internet shortcuts, consoles) stay here, as in Explorer, where every .lnk and .url of a folder would otherwise wait
//! for a helper.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows::Win32::UI::Shell::{ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, AssocQueryStringW};
use windows::core::PCWSTR;

/// `IThumbnailProvider`'s shell extension key.
const PROVIDER: &str = "{e357fccd-a995-4576-b01f-234630154e96}";
/// `IExtractImage`'s shell extension key.
const EXTRACT: &str = "{bb2e617c-0920-11d1-9a0b-00c04fc2d6c1}";
/// The icon handler's shell extension key (a name, not an interface's id, unlike the two above).
const ICON: &str = "IconHandler";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The class the shell would use as the `iface` extension of files of `ext` (".odt"), if any.
fn handler(ext: &str, iface: &str) -> Option<String> {
    let (e, i) = (wide(ext), wide(iface));
    let mut buf = [0u16; 64];
    let mut len = buf.len() as u32;
    let r = unsafe { AssocQueryStringW(ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, PCWSTR(e.as_ptr()), PCWSTR(i.as_ptr()), Some(windows::core::PWSTR(buf.as_mut_ptr())), &mut len) };
    if r.is_err() {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n])).filter(|s| s.starts_with('{'))
}

/// Whether the class `clsid` asks to be loaded into its caller (`DisableProcessIsolation` set to anything but 0).
fn isolation_off(clsid: &str) -> bool {
    let key = wide(&format!("CLSID\\{clsid}"));
    let name = wide("DisableProcessIsolation");
    let mut v = 0u32;
    let mut len = 4u32;
    let r = unsafe { RegGetValueW(HKEY_CLASSES_ROOT, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut len)) };
    r.is_ok() && v != 0
}

/// The rule, apart from the registry: a provider wins over an `IExtractImage` handler (the shell takes the provider first); a provider
/// runs here only when its class turns isolation off; an `IExtractImage` handler always runs here.
fn runs_here(provider: Option<&str>, extract: Option<&str>, off: impl Fn(&str) -> bool) -> bool {
    match (provider, extract) {
        (Some(p), _) => off(p),
        (None, Some(_)) => true,
        (None, None) => false,
    }
}

/// The file the class `clsid` is loaded from (its `InprocServer32`, with `%SystemRoot%` and the like filled in), if registered.
fn dll_of(clsid: &str) -> Option<String> {
    let key = wide(&format!("CLSID\\{clsid}\\InprocServer32"));
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    // (RRF_RT_REG_SZ takes a REG_EXPAND_SZ too, and expands it)
    let r = unsafe { RegGetValueW(HKEY_CLASSES_ROOT, PCWSTR(key.as_ptr()), PCWSTR::null(), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)) };
    if r.is_err() {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.trim().is_empty())
}

/// The Windows folder ("C:\\Windows").
fn windows_dir() -> String {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

/// The rule, apart from the registry: an icon handler is another program's unless its file is in the Windows folder `windir`. A bare
/// file name is looked for in System32 as Windows does; a handler whose file cannot be told (none registered, a relative path, a
/// way out with "..") counts as another program's, so that it is asked in the helper rather than here.
fn by_others(dll: Option<&str>, windir: &str) -> bool {
    let Some(dll) = dll.map(|d| d.trim().trim_matches('"')) else { return true };
    if windir.is_empty() || dll.contains("..") {
        return true;
    }
    let dll = if dll.contains(['\\', '/']) { dll.to_string() } else { format!("{windir}\\System32\\{dll}") };
    let (dll, dir) = (dll.to_lowercase().replace('/', "\\"), format!("{}\\", windir.to_lowercase().trim_end_matches('\\')));
    !dll.starts_with(&dir)
}

/// What is known per extension for the run: (extension, which question) -> answer.
static KNOWN: LazyLock<Mutex<HashMap<(String, u8), bool>>> = LazyLock::new(Default::default);

/// The answer to `ask` for `path`'s extension (".odt"), kept for the run. A file without an extension is always `false` (its type
/// has no handler of its own).
fn remembered(path: &Path, question: u8, ask: impl FnOnce(&str) -> bool) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| format!(".{}", e.to_ascii_lowercase())) else { return false };
    if ext.len() > 32 {
        return false;
    }
    let key = (ext, question);
    if let Some(&known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return known;
    }
    let answer = ask(&key.0);
    let mut map = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    // (bounded: a folder of files with made-up extensions must not grow it without end)
    if map.len() >= 4096 {
        map.clear();
    }
    map.insert(key, answer);
    answer
}

/// Whether the shell would make the thumbnail of `path` inside this process.
pub fn made_here(path: &Path) -> bool {
    remembered(path, 0, |ext| runs_here(handler(ext, PROVIDER).as_deref(), handler(ext, EXTRACT).as_deref(), isolation_off))
}

/// Whether the icon of `path` comes from an icon handler of another program than Windows, which the shell would load into this
/// process and hand the file to.
pub fn icon_by_others(path: &Path) -> bool {
    remembered(path, 1, |ext| handler(ext, ICON).is_some_and(|c| by_others(dll_of(&c).as_deref(), &windows_dir())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_wins_and_runs_here_only_with_isolation_off() {
        let off = |c: &str| c == "{off}";
        assert!(!runs_here(Some("{on}"), Some("{x}"), off), "a provider beside an old handler: the provider, in its surrogate");
        assert!(runs_here(Some("{off}"), None, off), "a provider that turns isolation off");
        assert!(runs_here(None, Some("{x}"), off), "an old handler alone");
        assert!(!runs_here(None, None, off), "no handler: the shell gives the icon");
    }

    /// What Windows itself registers (every Windows 10 and 11 has these): pictures through a provider in the surrogate, fonts
    /// through `fontext`'s old handler, Windows themes through a provider that turns isolation off, a text file through nothing.
    #[test]
    fn windows_own_types_are_told_apart() {
        assert!(!made_here(Path::new(r"C:\a\photo.JPG")));
        assert!(!made_here(Path::new(r"C:\a\clip.mp4")));
        // (.fon and not .ttf: a PC where no program is settled for .ttf has it as "Unknown", and the shell uses no handler for it then)
        assert!(made_here(Path::new(r"C:\a\font.fon")));
        assert!(made_here(Path::new(r"C:\a\aero.theme")));
        assert!(!made_here(Path::new(r"C:\a\notes.txt")));
        assert!(!made_here(Path::new(r"C:\a\no extension")));
        assert!(!made_here(Path::new(&format!(r"C:\a\x.{}", "e".repeat(40)))));
    }

    #[test]
    fn an_icon_handler_outside_the_windows_folder_is_another_programs() {
        let w = r"C:\Windows";
        assert!(!by_others(Some(r"C:\WINDOWS\system32\shell32.dll"), w));
        assert!(!by_others(Some(r"c:/windows/System32/ieframe.dll"), w));
        assert!(!by_others(Some("mmcshext.dll"), w), "a bare name is looked for in System32");
        assert!(!by_others(Some(r#""C:\Windows\System32\dfshim.dll""#), w));
        assert!(by_others(Some(r"C:\Program Files\Microsoft Office\root\msoxev.dll"), w));
        assert!(by_others(Some(r"C:\WindowsApps\x.dll"), w), "a folder that only starts like it");
        assert!(by_others(Some(r"C:\Windows\..\Tools\x.dll"), w));
        assert!(by_others(None, w), "a handler whose file cannot be told");
        assert!(by_others(Some(r"C:\Windows\x.dll"), ""), "no Windows folder known");
    }

    /// What Windows itself registers: shortcuts, Internet shortcuts and consoles have Windows' own icon handlers, which stay here; a
    /// text file has none. (Other programs' handlers, such as Visual Studio's for .sln, are on a PC only with the program.)
    #[test]
    fn windows_own_icon_handlers_stay_here() {
        assert!(!icon_by_others(Path::new(r"C:\a\x.lnk")));
        assert!(!icon_by_others(Path::new(r"C:\a\site.URL")));
        assert!(!icon_by_others(Path::new(r"C:\a\compmgmt.msc")));
        assert!(!icon_by_others(Path::new(r"C:\a\notes.txt")));
        assert!(!icon_by_others(Path::new(r"C:\a\no extension")));
    }
}
