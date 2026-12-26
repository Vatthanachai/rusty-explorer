//! rf-win's `security`: who may do what with a file or folder, for the Properties window's Security tab. A Linux file has an owner,
//! a group and a mode: the tab shows them as Windows' three kinds of entry would, the owner, the group and everyone else, each with
//! the rights its read, write and execute bits give (as Windows' masks, so the tab's rows are ticked the way rf-win's are). Access
//! control lists beyond the mode (`setfacl`) are not read yet. Read-only: nothing is written.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use anyhow::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// A user's or group's name ("alex", "users"), or "Everyone" for the rest.
    pub name: String,
    /// What it is by number ("uid:1000", "gid:100", "other").
    pub sid: String,
    /// The rights it is given, as a Windows access mask.
    pub allow: u32,
    /// Linux gives no denials.
    pub deny: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Security {
    pub owner: Option<String>,
    pub entries: Vec<Entry>,
    pub null_dacl: bool,
    pub protected: bool,
}

/// The account files are small; one far bigger is not read.
const MAX_ACCOUNTS: u64 = 4 << 20;

/// The name `/etc/passwd` or `/etc/group` gives an id (the third field). Directory services (LDAP) are not asked.
fn name_in(file: &str, id: u32) -> Option<String> {
    if std::fs::metadata(file).ok()?.len() > MAX_ACCOUNTS {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    name_in_text(&text, id)
}

fn name_in_text(text: &str, id: u32) -> Option<String> {
    text.lines().find_map(|l| {
        let mut f = l.split(':');
        let name = f.next()?;
        let _ = f.next()?;
        (f.next()?.trim().parse::<u32>().ok()? == id && !name.is_empty()).then(|| name.to_string())
    })
}

/// The Windows rights three mode bits (`rwx`, highest first) give.
fn mask_of(bits: u32) -> u32 {
    let mut m = 0;
    if bits & 4 != 0 {
        m |= FILE_GENERIC_READ;
    }
    if bits & 2 != 0 {
        m |= FILE_GENERIC_WRITE;
    }
    if bits & 1 != 0 {
        m |= FILE_GENERIC_EXECUTE;
    }
    m
}

pub fn read(path: &Path) -> Result<Security> {
    let m = std::fs::metadata(path)?;
    Ok(security_of(m.uid(), m.gid(), m.mode(), &|u| name_in("/etc/passwd", u), &|g| name_in("/etc/group", g)))
}

fn security_of(uid: u32, gid: u32, mode: u32, user: &dyn Fn(u32) -> Option<String>, group: &dyn Fn(u32) -> Option<String>) -> Security {
    let owner = user(uid).unwrap_or_else(|| uid.to_string());
    let group_name = group(gid).unwrap_or_else(|| gid.to_string());
    let entries = vec![
        Entry { name: owner.clone(), sid: format!("uid:{uid}"), allow: mask_of(mode >> 6 & 7), deny: 0 },
        Entry { name: group_name, sid: format!("gid:{gid}"), allow: mask_of(mode >> 3 & 7), deny: 0 },
        Entry { name: "Everyone".into(), sid: "other".into(), allow: mask_of(mode & 7), deny: 0 },
    ];
    Security { owner: Some(owner), entries, null_dacl: false, protected: false }
}

// What follows is rf-win's own (its rows and how a mask ticks them), so the tab reads the same on both.

/// The standard permission rows of Explorer's Security tab, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    Full,
    Modify,
    ReadExecute,
    /// Folders only.
    List,
    Read,
    Write,
    Special,
}

pub const RIGHTS: [Right; 7] = [Right::Full, Right::Modify, Right::ReadExecute, Right::List, Right::Read, Right::Write, Right::Special];

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const GENERIC_EXECUTE: u32 = 0x2000_0000;
const GENERIC_ALL: u32 = 0x1000_0000;
const FILE_GENERIC_READ: u32 = 0x0012_0089;
const FILE_GENERIC_WRITE: u32 = 0x0012_0116;
const FILE_GENERIC_EXECUTE: u32 = 0x0012_00A0;
const FILE_ALL_ACCESS: u32 = 0x001F_01FF;
const DELETE: u32 = 0x0001_0000;
const MODIFY: u32 = FILE_GENERIC_READ | FILE_GENERIC_WRITE | FILE_GENERIC_EXECUTE | DELETE;

fn map_generic(mask: u32) -> u32 {
    let mut m = mask & !(GENERIC_READ | GENERIC_WRITE | GENERIC_EXECUTE | GENERIC_ALL);
    if mask & GENERIC_READ != 0 {
        m |= FILE_GENERIC_READ;
    }
    if mask & GENERIC_WRITE != 0 {
        m |= FILE_GENERIC_WRITE;
    }
    if mask & GENERIC_EXECUTE != 0 {
        m |= FILE_GENERIC_EXECUTE;
    }
    if mask & GENERIC_ALL != 0 {
        m |= FILE_ALL_ACCESS;
    }
    m
}

/// Which rows a mask ticks, the way Explorer decides it, in `RIGHTS` order.
pub fn ticks(mask: u32, is_dir: bool) -> Vec<Right> {
    let m = map_generic(mask);
    let has = |bits: u32| m & bits == bits;
    let mut out = Vec::new();
    let mut covered = 0u32;
    let mut add = |r: Right, bits: u32, out: &mut Vec<Right>| {
        out.push(r);
        covered |= bits;
    };
    if has(FILE_ALL_ACCESS) {
        add(Right::Full, FILE_ALL_ACCESS, &mut out);
    }
    if has(MODIFY) {
        add(Right::Modify, MODIFY, &mut out);
    }
    if has(FILE_GENERIC_READ | FILE_GENERIC_EXECUTE) {
        add(Right::ReadExecute, FILE_GENERIC_READ | FILE_GENERIC_EXECUTE, &mut out);
        if is_dir {
            out.push(Right::List);
        }
    }
    if has(FILE_GENERIC_READ) {
        add(Right::Read, FILE_GENERIC_READ, &mut out);
    }
    if has(FILE_GENERIC_WRITE) {
        add(Right::Write, FILE_GENERIC_WRITE, &mut out);
    }
    if m & !covered != 0 {
        out.push(Right::Special);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mode_becomes_the_owner_the_group_and_everyone() {
        let user = |u: u32| (u == 1000).then(|| "alex".to_string());
        let group = |_: u32| None;
        let s = security_of(1000, 100, 0o754, &user, &group);
        assert_eq!(s.owner.as_deref(), Some("alex"));
        let names: Vec<&str> = s.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["alex", "100", "Everyone"], "a group without a name shows its number");
        assert_eq!(ticks(s.entries[0].allow, false), [Right::ReadExecute, Right::Read, Right::Write]);
        assert_eq!(ticks(s.entries[1].allow, true), [Right::ReadExecute, Right::List, Right::Read]);
        assert_eq!(ticks(s.entries[2].allow, false), [Right::Read]);
        assert!(ticks(security_of(0, 0, 0o000, &user, &group).entries[2].allow, false).is_empty());
    }

    #[test]
    fn an_account_file_gives_names_and_survives_garbage() {
        let text = "root:x:0:0:root:/root:/bin/bash\nalex:x:1000:1000::/home/alex:/bin/sh\nbroken\n:x:5:5\nodd:x:nope:1\n";
        assert_eq!(name_in_text(text, 1000).as_deref(), Some("alex"));
        assert_eq!(name_in_text(text, 0).as_deref(), Some("root"));
        assert_eq!(name_in_text(text, 5), None, "an empty name is no name");
        assert_eq!(name_in_text(text, 7), None);
    }

    #[test]
    fn a_real_file_is_read() {
        let s = read(Path::new("/")).unwrap();
        assert_eq!(s.entries.len(), 3);
        assert!(read(Path::new("/nonexistent/rf-security")).is_err());
    }
}
