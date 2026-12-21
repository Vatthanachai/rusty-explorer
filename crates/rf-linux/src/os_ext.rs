//! What rf-app takes from `std::os::windows` on Windows, with the same names on Linux, so a place that reads a file's attributes and
//! times or starts a program without a console window is written once: `#[cfg(not(windows))] use rf_win::os_ext::MetadataExt;`
//! beside the Windows `use`.

use std::os::unix::fs::PermissionsExt as _;
use std::time::{SystemTime, UNIX_EPOCH};

use rf_core::attrs;

/// Windows' `std::os::windows::fs::MetadataExt`, from a Linux file's metadata.
pub trait MetadataExt {
    /// The Windows attributes the metadata gives: a folder, a link (as a reparse point), read-only when nobody may write it. Not
    /// hidden: a Linux file is hidden by its name (a leading dot), which the metadata does not have.
    fn file_attributes(&self) -> u32;
    fn file_size(&self) -> u64;
    /// The last change, in Windows' FILETIME (100 ns since 1601); 0 when not known.
    fn last_write_time(&self) -> u64;
    /// The creation (birth) time, as [`MetadataExt::last_write_time`]; 0 where the file system does not keep it.
    fn creation_time(&self) -> u64;
}

impl MetadataExt for std::fs::Metadata {
    fn file_attributes(&self) -> u32 {
        let mut a = if self.is_dir() { attrs::DIRECTORY } else { 0 };
        if self.file_type().is_symlink() {
            a |= attrs::REPARSE_POINT;
        }
        if self.permissions().mode() & 0o222 == 0 {
            a |= attrs::READONLY;
        }
        a
    }

    fn file_size(&self) -> u64 {
        self.len()
    }

    fn last_write_time(&self) -> u64 {
        filetime(self.modified())
    }

    fn creation_time(&self) -> u64 {
        filetime(self.created())
    }
}

/// 100 ns intervals between 1601-01-01 and 1970-01-01.
const EPOCH_1601: u64 = 116_444_736_000_000_000;

fn filetime(t: std::io::Result<SystemTime>) -> u64 {
    match t.map(|t| t.duration_since(UNIX_EPOCH)) {
        Ok(Ok(d)) => EPOCH_1601.saturating_add(d.as_secs().saturating_mul(10_000_000)).saturating_add(u64::from(d.subsec_nanos() / 100)),
        // (before 1970: what is before 1601 too is not known)
        Ok(Err(e)) => {
            let back = e.duration();
            EPOCH_1601.saturating_sub(back.as_secs().saturating_mul(10_000_000).saturating_add(u64::from(back.subsec_nanos() / 100)))
        }
        Err(_) => 0,
    }
}

/// Windows' `std::os::windows::process::CommandExt`: its creation flags keep a console window from opening, and a Linux program
/// opens none, so they are taken and dropped. `raw_arg` writes an argument into Windows' one command line unquoted; a Linux program
/// gets its arguments one by one, so it is a plain argument.
pub trait CommandExt {
    fn creation_flags(&mut self, flags: u32) -> &mut std::process::Command;
    fn raw_arg<S: AsRef<std::ffi::OsStr>>(&mut self, arg: S) -> &mut std::process::Command;
}

impl CommandExt for std::process::Command {
    fn creation_flags(&mut self, _flags: u32) -> &mut std::process::Command {
        self
    }

    fn raw_arg<S: AsRef<std::ffi::OsStr>>(&mut self, arg: S) -> &mut std::process::Command {
        self.arg(arg)
    }
}

/// This process's CPU priority below normal, as Windows' BELOW_NORMAL_PRIORITY_CLASS: five steps of `nice`, the step `nice` takes
/// by itself. Nothing happens when the system refuses.
pub fn lower_priority() {
    let _ = rustix::process::nice(5);
}

/// Windows' `std::os::windows::ffi::{OsStrExt, OsStringExt}`, for the helper processes' requests, which carry a path as UTF-16.
/// A Linux name is bytes and need not be UTF-8: each byte that is not part of valid UTF-8 travels as a lone surrogate of its own
/// (U+DC80 + the byte, Python's "surrogateescape"), so any name comes back as it went.
pub mod ffi {
    use std::ffi::{OsStr, OsString};
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};

    pub trait OsStrExt {
        fn encode_wide(&self) -> std::vec::IntoIter<u16>;
    }

    impl OsStrExt for OsStr {
        fn encode_wide(&self) -> std::vec::IntoIter<u16> {
            let mut out = Vec::with_capacity(self.len());
            for chunk in self.as_bytes().utf8_chunks() {
                out.extend(chunk.valid().encode_utf16());
                out.extend(chunk.invalid().iter().map(|&b| 0xDC00 | u16::from(b)));
            }
            out.into_iter()
        }
    }

    pub trait OsStringExt {
        fn from_wide(wide: &[u16]) -> Self;
    }

    impl OsStringExt for OsString {
        fn from_wide(wide: &[u16]) -> Self {
            let mut out = Vec::with_capacity(wide.len());
            for c in char::decode_utf16(wide.iter().copied()) {
                match c {
                    Ok(c) => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
                    // (a byte that went as U+DC80..U+DCFF; any other lone surrogate stands for nothing a name can hold)
                    Err(e) if (0xDC80..=0xDCFF).contains(&e.unpaired_surrogate()) => out.push(e.unpaired_surrogate() as u8),
                    Err(_) => out.extend_from_slice("\u{FFFD}".as_bytes()),
                }
            }
            OsString::from_vec(out)
        }
    }
}

#[cfg(test)]
mod tests {
    /// A name that is not UTF-8 goes out as UTF-16 and comes back byte for byte; a UTF-8 one is plain UTF-16.
    #[test]
    fn any_name_makes_the_round_trip_through_utf16() {
        use super::ffi::{OsStrExt, OsStringExt};
        use std::os::unix::ffi::OsStrExt as _;
        let names: [&[u8]; 4] = [b"/home/u/a.txt", "/tmp/ไทย 😀".as_bytes(), b"/tmp/caf\xe9\xff.txt", b""];
        for n in names {
            let os = std::ffi::OsStr::from_bytes(n);
            let wide: Vec<u16> = os.encode_wide().collect();
            assert_eq!(std::ffi::OsString::from_wide(&wide).as_bytes(), n);
        }
        let wide: Vec<u16> = std::ffi::OsStr::new("ไทย").encode_wide().collect();
        assert_eq!(wide, "ไทย".encode_utf16().collect::<Vec<_>>());
        assert_eq!(std::ffi::OsString::from_wide(&[0xD800, 0x41]), "\u{FFFD}A", "a lone high surrogate is no byte");
    }

    use super::MetadataExt;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn times_are_counted_from_1601() {
        assert_eq!(super::filetime(Ok(UNIX_EPOCH)), super::EPOCH_1601);
        // 2000-01-01, the value rf-core's own test turns back into Unix milliseconds
        let y2k = UNIX_EPOCH + Duration::from_secs(946_684_800);
        assert_eq!(super::filetime(Ok(y2k)), 125_911_584_000_000_000);
        assert_eq!(rf_core::format::filetime_to_unix_ms(super::filetime(Ok(y2k))), 946_684_800_000);
        assert_eq!(super::filetime(Ok(UNIX_EPOCH - Duration::from_secs(1))), super::EPOCH_1601 - 10_000_000);
        assert_eq!(super::filetime(Ok(UNIX_EPOCH - Duration::from_secs(20_000_000_000))), 0, "before 1601");
        assert_eq!(super::filetime(Err(std::io::Error::other("no birth time"))), 0);
    }

    #[test]
    fn a_file_a_folder_and_a_link() {
        let d = std::env::temp_dir().join(format!("rf-linux-osext-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.txt");
        std::fs::write(&f, b"12345").unwrap();
        std::os::unix::fs::symlink(&f, d.join("link")).unwrap();
        let m = std::fs::metadata(&f).unwrap();
        assert_eq!((m.file_size(), m.file_attributes()), (5, 0));
        assert!(rf_core::format::filetime_to_unix_ms(m.last_write_time()) > 0);
        assert_eq!(std::fs::metadata(&d).unwrap().file_attributes(), rf_core::attrs::DIRECTORY);
        assert_eq!(std::fs::symlink_metadata(d.join("link")).unwrap().file_attributes(), rf_core::attrs::REPARSE_POINT);
        let mut ro = m.permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut ro, 0o444);
        std::fs::set_permissions(&f, ro).unwrap();
        assert_eq!(std::fs::metadata(&f).unwrap().file_attributes(), rf_core::attrs::READONLY);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_raw_argument_is_one_plain_argument() {
        use super::CommandExt;
        let mut c = std::process::Command::new("true");
        c.raw_arg("\"a b\"").creation_flags(0x0800_0000);
        assert_eq!(c.get_args().collect::<Vec<_>>(), ["\"a b\""]);
    }
}
