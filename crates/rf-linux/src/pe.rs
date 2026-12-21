//! rf-win's `pe`: programs and libraries of Windows (EXE, DLL, SYS…), which a Linux disk can hold too. The architecture comes from the
//! PE header, as on Windows; the version resource's texts are read by Windows' own calls there, and are not read here.

use std::io::Read;
use std::path::Path;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct PeInfo {
    /// "x64", "x86", "ARM64"…
    pub arch: &'static str,
    pub version: Option<String>,
    pub product: Option<String>,
    pub company: Option<String>,
    pub description: Option<String>,
    pub product_version: Option<String>,
    pub copyright: Option<String>,
    pub original_filename: Option<String>,
    pub language: Option<String>,
    pub trademarks: Option<String>,
    pub internal_name: Option<String>,
}

fn machine_name(m: u16) -> &'static str {
    match m {
        0x8664 => "x64",
        0x014c => "x86",
        0xaa64 => "ARM64",
        0x01c4 => "ARM",
        0xa641 => "ARM64EC",
        0x0200 => "IA-64",
        _ => "?",
    }
}

/// The PE machine field, or None when the file isn't a PE image.
fn machine(head: &[u8]) -> Option<u16> {
    if head.len() < 0x40 || &head[..2] != b"MZ" {
        return None;
    }
    let off = u32::from_le_bytes(head[0x3c..0x40].try_into().ok()?) as usize;
    let sig = head.get(off..off.checked_add(6)?)?;
    if &sig[..4] != b"PE\0\0" {
        return None;
    }
    Some(u16::from_le_bytes([sig[4], sig[5]]))
}

/// The architecture of a PE file; None for any other file.
pub fn info(path: &Path) -> Option<PeInfo> {
    let mut head = vec![0u8; 4096];
    let n = std::fs::File::open(path).ok()?.read(&mut head).ok()?;
    Some(PeInfo { arch: machine_name(machine(&head[..n])?), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::machine;

    fn pe(at: u32, m: u16) -> Vec<u8> {
        let mut h = vec![0u8; 0x100];
        h[..2].copy_from_slice(b"MZ");
        h[0x3c..0x40].copy_from_slice(&at.to_le_bytes());
        let at = at as usize;
        if at + 6 <= h.len() {
            h[at..at + 4].copy_from_slice(b"PE\0\0");
            h[at + 4..at + 6].copy_from_slice(&m.to_le_bytes());
        }
        h
    }

    #[test]
    fn the_machine_of_a_pe_header() {
        assert_eq!(machine(&pe(0x80, 0x8664)), Some(0x8664));
        assert_eq!(super::machine_name(0xaa64), "ARM64");
        assert_eq!(machine(b"\x7fELF and more bytes than the sixty-four a header needs at the very least ......"), None);
        assert_eq!(machine(&pe(0xffff_fff0, 0x8664)), None, "a header offset past the file");
        assert_eq!(machine(&pe(u32::MAX, 0x8664)), None, "an offset that would overflow");
        assert_eq!(machine(b"MZ"), None);
    }
}
