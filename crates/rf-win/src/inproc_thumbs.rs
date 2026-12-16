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

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Shell::{ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, AssocQueryStringW};
use windows::core::PCWSTR;

/// `IThumbnailProvider`'s shell extension key.
const PROVIDER: &str = "{e357fccd-a995-4576-b01f-234630154e96}";
/// `IExtractImage`'s shell extension key.
const EXTRACT: &str = "{bb2e617c-0920-11d1-9a0b-00c04fc2d6c1}";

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

static KNOWN: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Default::default);

/// Whether the shell would make the thumbnail of `path` inside this process. A file without an extension is never (its type has no
/// handler of its own).
pub fn made_here(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| format!(".{}", e.to_ascii_lowercase())) else { return false };
    if ext.len() > 32 {
        return false;
    }
    if let Some(&known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&ext) {
        return known;
    }
    let here = runs_here(handler(&ext, PROVIDER).as_deref(), handler(&ext, EXTRACT).as_deref(), isolation_off);
    let mut map = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    // (bounded: a folder of files with made-up extensions must not grow it without end)
    if map.len() >= 4096 {
        map.clear();
    }
    map.insert(ext, here);
    here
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
        assert!(made_here(Path::new(r"C:\a\font.ttf")));
        assert!(made_here(Path::new(r"C:\a\aero.theme")));
        assert!(!made_here(Path::new(r"C:\a\notes.txt")));
        assert!(!made_here(Path::new(r"C:\a\no extension")));
        assert!(!made_here(Path::new(&format!(r"C:\a\x.{}", "e".repeat(40)))));
    }
}
