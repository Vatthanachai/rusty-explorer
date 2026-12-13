//! Secrets kept in the user's Windows Credential Manager: the passwords of FTP folders, which `settings.toml` used to hold as plain
//! text (a pinned FTP folder keeps its whole address, issue 1800; any program or backup that read the profile got the password).
//! Generic credentials, kept for this user on this PC (`CRED_PERSIST_LOCAL_MACHINE`: not carried to other PCs with a roaming profile),
//! which Windows encrypts with the user's logon. The secret is stored as its UTF-8 bytes; they show in "Credential Manager" > "Windows
//! Credentials" under their target name, where the user can also remove them.

use windows::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
use windows::core::{HSTRING, PWSTR};

/// The most a generic credential's secret can be (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
const MAX_SECRET: usize = 5 * 512;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Keeps `secret` under `target` (replacing what was there), with `user` as the name Credential Manager shows. `false` when Windows
/// refused it, or the secret is empty or too long: then the caller has to keep it some other way.
pub fn store(target: &str, user: &str, secret: &str) -> bool {
    let blob = secret.as_bytes();
    if blob.is_empty() || blob.len() > MAX_SECRET {
        return false;
    }
    let (mut target_w, mut user_w) = (wide(target), wide(user));
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target_w.as_mut_ptr()),
        UserName: PWSTR(user_w.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        // (only read by CredWriteW, whatever the pointer's type says)
        CredentialBlob: blob.as_ptr() as *mut u8,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: every pointer in `cred` points into a buffer that outlives the call
    unsafe { CredWriteW(&cred, 0) }.is_ok()
}

/// The secret kept under `target`, when there is one (and it is text).
pub fn read(target: &str) -> Option<String> {
    let mut p: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: on success `p` is a credential Windows allocated, freed below once its secret is copied out
    unsafe { CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut p) }.ok()?;
    if p.is_null() {
        return None;
    }
    let bytes = unsafe {
        let c = &*p;
        let bytes = if c.CredentialBlob.is_null() { Vec::new() } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec() };
        CredFree(p as *const _);
        bytes
    };
    String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
}

/// Removes what is kept under `target`. `false` when there was nothing (or Windows refused).
pub fn delete(target: &str) -> bool {
    unsafe { CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real Credential Manager of whoever runs the test: one entry of its own, removed again.
    #[test]
    fn a_secret_is_kept_read_back_replaced_and_removed() {
        let target = format!("rusty-explorer-test {} ftp://user@example.invalid", std::process::id());
        assert_eq!(read(&target), None);
        assert!(store(&target, "user", "pässwörd:@/x"));
        assert_eq!(read(&target).as_deref(), Some("pässwörd:@/x"), "any text, as it was given");
        assert!(store(&target, "user", "another"));
        assert_eq!(read(&target).as_deref(), Some("another"), "replaced, not added");
        assert!(delete(&target));
        assert_eq!(read(&target), None);
        assert!(!delete(&target));
    }

    #[test]
    fn an_empty_or_too_long_secret_is_not_kept() {
        let target = format!("rusty-explorer-test {} empty", std::process::id());
        assert!(!store(&target, "user", ""));
        assert!(!store(&target, "user", &"x".repeat(MAX_SECRET + 1)));
        assert_eq!(read(&target), None);
    }
}
