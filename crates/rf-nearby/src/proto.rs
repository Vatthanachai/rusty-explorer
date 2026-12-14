//! The wire protocol (also written down in docs/nearby-protocol.md). One QUIC connection per transfer or pairing. The connecting side
//! opens one bidirectional "control" stream and speaks first; messages on it are frames: a 4-byte big-endian length and that many
//! bytes of JSON. File bytes go on unidirectional streams, one per file, each starting with a `FileHeader` frame.

use serde::{Deserialize, Serialize};

pub const PROTOCOL: u32 = 1;
/// The largest frame accepted (an offer of a great many files is the biggest one).
const MAX_FRAME: usize = 64 << 20;
/// How much of a frame is read (and set aside) at a time.
const READ_STEP: usize = 64 << 10;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Hello {
    pub proto: u32,
    /// The sender's device id; checked against the certificate it proved.
    pub id: String,
    pub name: String,
    pub os: String,
    pub purpose: Purpose,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Purpose {
    Send { items: Vec<Item> },
    Pair,
    /// A speed test: no file, no question; see `transfer::speed_serve`.
    Speed,
}

/// One entry of an offer: a file, a folder that must exist even when empty, or a symbolic link. `path` is relative, with `/` between
/// its parts, in Unicode NFC (macOS hands out NFD; Windows and Linux expect NFC).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Item {
    pub path: String,
    pub size: u64,
    #[serde(default)]
    pub dir: bool,
    /// Unix permission bits (an app bundle's executables need theirs); none from Windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<u32>,
    /// Last change, milliseconds since 1970-01-01 UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtime: Option<i64>,
    /// A symbolic link: its target, as it is (relative inside a bundle). No bytes are sent for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl Item {
    /// A regular file: the only kind whose bytes travel.
    pub fn is_file(&self) -> bool {
        !self.dir && self.link.is_none()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Answer {
    pub accept: bool,
    #[serde(default)]
    pub reason: Option<String>,
    /// For each item of the offer, how many bytes the receiver already has (a transfer that broke off goes on from there).
    #[serde(default)]
    pub resume: Vec<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileHeader {
    pub index: u32,
    pub offset: u64,
}

/// After the last file's stream: the BLAKE3 of every item (empty for folders), for the receiver to check before it keeps them.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Done {
    pub hashes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Outcome {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

/// A speed test: what the receiving side counted on one direction's stream, after the warm-up.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpeedReport {
    pub bytes: u64,
    pub micros: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PairConfirm {
    pub ok: bool,
}

pub async fn write_frame<T: Serialize>(send: &mut quinn::SendStream, value: &T) -> anyhow::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    send.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    send.write_all(&bytes).await?;
    Ok(())
}

pub async fn read_frame<T: for<'de> Deserialize<'de>>(recv: &mut quinn::RecvStream) -> anyhow::Result<T> {
    let mut len = [0u8; 4];
    recv.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    anyhow::ensure!(len <= MAX_FRAME, "a frame of {len} bytes is too large");
    // The memory grows with what actually arrives, not with what the peer announced: a peer that announced 64 MiB and sent nothing
    // made the whole 64 MiB be set aside before any trust was checked (a private security report).
    let mut buf = Vec::with_capacity(len.min(READ_STEP));
    while buf.len() < len {
        let want = (len - buf.len()).min(READ_STEP);
        match recv.read_chunk(want, true).await? {
            Some(chunk) => buf.extend_from_slice(&chunk.bytes),
            None => anyhow::bail!("the stream ended inside a frame"),
        }
    }
    Ok(serde_json::from_slice(&buf)?)
}

/// A relative path from a peer, as its parts; `None` for anything that could leave the destination folder: an absolute path, an empty
/// part, `.`, `..`, a control character. What a part may not be called on this platform is fixed afterwards ([`local_name`]).
pub fn safe_parts(path: &str) -> Option<Vec<&str>> {
    if path.is_empty() || path.starts_with('/') {
        return None;
    }
    let parts: Vec<&str> = path.split('/').collect();
    let bad = |p: &&str| p.is_empty() || *p == "." || *p == ".." || p.chars().any(char::is_control);
    if parts.iter().any(bad) { None } else { Some(parts) }
}

/// A name from a peer as this platform can store it. On Windows: `<>:"|?*\` become `_`, trailing dots and spaces go, and a reserved
/// device name (CON, NUL, COM1...) gets a leading `_`. Elsewhere a name is kept as it is (`/` and NUL can't occur: [`safe_parts`]).
pub fn local_name(part: &str) -> String {
    if cfg!(windows) {
        let mut s: String = part.chars().map(|c| if "<>:\"|?*\\".contains(c) { '_' } else { c }).collect();
        while s.ends_with('.') || s.ends_with(' ') {
            s.pop();
        }
        if s.is_empty() {
            s.push('_');
        }
        // The same names Windows takes for a device as rf-archive's `windows_safe`: also with spaces before the extension
        // (`NUL .txt`), the console's `CONIN$` / `CONOUT$`, and COM / LPT with a superscript digit, which Windows reads as the
        // digit (`COM¹` is COM1). A file a peer named so was written to the device instead (plan item 2, docs/hardening-plan.th.md).
        let base = s.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_uppercase();
        let port = base.strip_prefix("COM").or_else(|| base.strip_prefix("LPT"));
        let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || port.is_some_and(|n| (n.len() == 1 && n.as_bytes()[0].is_ascii_digit()) || matches!(n, "¹" | "²" | "³"));
        if reserved { format!("_{s}") } else { s }
    } else {
        part.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_that_could_leave_the_folder_are_refused() {
        assert_eq!(safe_parts("a/b.txt"), Some(vec!["a", "b.txt"]));
        for bad in ["", "/etc/passwd", "../x", "a/../../x", "a/./b", "a//b", "a\u{0}b"] {
            assert_eq!(safe_parts(bad), None, "{bad:?}");
        }
    }

    #[test]
    #[cfg(windows)]
    fn names_windows_cannot_store_are_fixed() {
        assert_eq!(local_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(local_name("back\\slash"), "back_slash");
        assert_eq!(local_name("trailing. . "), "trailing");
        assert_eq!(local_name("CON"), "_CON");
        assert_eq!(local_name("nul.txt"), "_nul.txt");
        assert_eq!(local_name("COM1.log"), "_COM1.log");
        assert_eq!(local_name("COMPUTER.txt"), "COMPUTER.txt");
        assert_eq!(local_name("..."), "_");
        // what Windows also takes for a device
        assert_eq!(local_name("COM¹"), "_COM¹");
        assert_eq!(local_name("lpt³.txt"), "_lpt³.txt");
        assert_eq!(local_name("NUL .txt"), "_NUL .txt");
        assert_eq!(local_name("conin$"), "_conin$");
        assert_eq!(local_name("CONOUT$.log"), "_CONOUT$.log");
        assert_eq!(local_name("COM⁴"), "COM⁴", "only ¹ ² ³ stand for digits");
        assert_eq!(local_name("COM12"), "COM12");
    }

    #[test]
    fn messages_keep_their_shape_on_the_wire() {
        let h = Hello { proto: 1, id: "x".into(), name: "n".into(), os: "windows".into(), purpose: Purpose::Send { items: vec![Item { path: "a".into(), size: 3, ..Default::default() }] } };
        let json = serde_json::to_string(&h).unwrap();
        assert!(json.contains("\"kind\":\"send\""), "{json}");
        assert_eq!(serde_json::from_str::<Hello>(&json).unwrap(), h);
    }

    /// Paths and messages come from the other device. A fuzz loop with a fixed seed (a failure repeats): a path `safe_parts` keeps,
    /// made into names with `local_name`, stays inside the destination, and on Windows is no device and needs no further fixing
    /// (plan item 2, docs/hardening-plan.th.md). Random frames never panic the JSON reading.
    #[test]
    fn fuzz_paths_from_a_peer_stay_in_the_destination() {
        const PIECES: &[&str] = &[
            "/", "\\", ".", "..", " ", ":", "\0", "\t", "\u{7f}", "a", "b.txt", "CON", "nul", "Aux", "PRN", "COM", "lpt", "1", "0", "¹",
            "³", "⁴", "CONIN$", "conout$", "$", "Ş", "<", ">", "|", "?", "*", "\"", "C:", "//", "./", "../",
        ];
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n as u64) as usize
        };
        let dest = std::path::Path::new(if cfg!(windows) { r"C:\dest" } else { "/dest" });
        let mut taken = 0;
        for _ in 0..60_000 {
            let path: String = (0..1 + next(10)).map(|_| PIECES[next(PIECES.len())]).collect();
            let Some(parts) = safe_parts(&path) else { continue };
            taken += 1;
            let mut to = dest.to_path_buf();
            for p in &parts {
                let name = local_name(p);
                assert_eq!(local_name(&name), name, "{path:?}: {name:?} would be fixed again");
                if cfg!(windows) {
                    assert!(!name.contains(['<', '>', ':', '"', '|', '?', '*', '\\']), "{path:?} -> {name:?}");
                    assert!(!name.ends_with(['.', ' ']), "{path:?} -> {name:?}");
                    // the device names Windows' own documentation lists ("Naming Files, Paths, and Namespaces"), written out here
                    // apart from `local_name`
                    let base = name.split('.').next().unwrap().trim_end_matches(' ').to_uppercase();
                    let devices = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].map(String::from).into_iter().chain(
                        ["COM", "LPT"].iter().flat_map(|p| ["1", "2", "3", "4", "5", "6", "7", "8", "9", "¹", "²", "³"].map(|d| format!("{p}{d}"))),
                    );
                    assert!(!devices.into_iter().any(|d| d == base), "{path:?} -> {name:?} is a device");
                }
                to.push(name);
            }
            assert!(to.starts_with(dest), "{path:?} -> {to:?}");
            for c in to.strip_prefix(dest).unwrap().components() {
                assert!(matches!(c, std::path::Component::Normal(_)), "{path:?} -> {to:?}: {c:?}");
            }
        }
        assert!(taken > 5_000, "taken {taken}");
        // frames: random JSON-ish bytes for every message kind
        let valid = serde_json::to_vec(&Hello { proto: 1, id: "x".into(), name: "n".into(), os: "windows".into(), purpose: Purpose::Send { items: vec![Item { path: "a".into(), size: 3, ..Default::default() }] } }).unwrap();
        for _ in 0..20_000 {
            let mut b = valid.clone();
            for _ in 0..1 + next(6) {
                let i = next(b.len());
                b[i] = next(256) as u8;
            }
            b.truncate(1 + next(b.len()));
            let _ = serde_json::from_slice::<Hello>(&b);
        }
    }
}
