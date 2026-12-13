//! The passwords of FTP addresses, kept out of `settings.toml`. A pinned FTP folder, a tab or a saved session keeps its whole address
//! (issue 1800), and `ftp://user:password@host/x` put the password in a plain-text file that any program or backup reading the profile
//! could take. Now a save writes `ftp://user@host/x` and keeps the password in Windows' Credential Manager (`rf_win::credentials`),
//! under `rusty-explorer ftp://user@host[:port]`; a load puts it back into every address of that user and server. In memory the
//! addresses are as before, so connecting is unchanged.
//!
//! A password Credential Manager does not take stays in the file, as before: a folder is never cut off from its server by this. An
//! older file's passwords move over at its first save. The same user on the same server has one password: the last one saved.
//! Works on the table a save writes and a load reads, so every setting that holds an address is covered, today's and later ones.

use std::collections::HashMap;

/// An `ftp://` address with a password, taken apart.
#[derive(Debug, PartialEq, Eq)]
pub struct WithPassword {
    /// The address without the password.
    pub without: String,
    /// What the password is kept under: `ftp://user@host[:port]`, the server in lower case.
    pub key: String,
    pub user: String,
    pub password: String,
}

/// `addr` as (`ftp://`, the user and server part, what follows it), when it is an FTP address. The server part ends where the path
/// does, at a "/" or a "\" (`rf_win::ftp::FtpUrl::parse` takes both).
fn parts(addr: &str) -> Option<(&str, &str, &str)> {
    let head = addr.get(..6).filter(|h| h.eq_ignore_ascii_case("ftp://"))?;
    let rest = &addr[6..];
    let end = rest.find(['/', '\\']).unwrap_or(rest.len());
    Some((head, &rest[..end], &rest[end..]))
}

fn key(user: &str, server: &str) -> String {
    format!("ftp://{user}@{}", server.to_ascii_lowercase())
}

/// `addr` taken apart when it is an FTP address with a user and a password (split the way `FtpUrl::parse` does: the user and password
/// end at the last "@", the user at the first ":"). Pure.
pub fn split(addr: &str) -> Option<WithPassword> {
    let (head, authority, tail) = parts(addr)?;
    let at = authority.rfind('@')?;
    let (user, password) = authority[..at].split_once(':')?;
    let server = &authority[at + 1..];
    if user.is_empty() || password.is_empty() || server.is_empty() {
        return None;
    }
    Some(WithPassword { without: format!("{head}{user}@{server}{tail}"), key: key(user, server), user: user.to_string(), password: password.to_string() })
}

/// The key of the password `addr` is missing: an FTP address with a user and no password. Pure.
fn missing(addr: &str) -> Option<String> {
    let (_, authority, _) = parts(addr)?;
    let at = authority.rfind('@')?;
    let (user, server) = (&authority[..at], &authority[at + 1..]);
    (!user.is_empty() && !user.contains(':') && !server.is_empty()).then(|| key(user, server))
}

/// `addr` (one [`missing`] a password) with `password` put back after its user. Pure.
fn with_password(addr: &str, password: &str) -> String {
    let Some((head, authority, tail)) = parts(addr) else { return addr.to_string() };
    // (the last "@" ends the user: a user name may have one of its own)
    let at = authority.rfind('@').unwrap_or(0);
    format!("{head}{}:{password}{}{tail}", &authority[..at], &authority[at..])
}

fn each_string(v: &mut toml::Value, f: &mut dyn FnMut(&mut String)) {
    match v {
        toml::Value::String(s) => f(s),
        toml::Value::Array(a) => a.iter_mut().for_each(|x| each_string(x, f)),
        toml::Value::Table(t) => t.iter_mut().for_each(|(_, x)| each_string(x, f)),
        _ => {}
    }
}

fn each_string_of(t: &mut toml::Table, f: &mut dyn FnMut(&mut String)) {
    t.iter_mut().for_each(|(_, v)| each_string(v, f));
}

/// Every address with a password in `t` loses it when `keep` took the password; one `keep` refused is left as it is. Pure apart
/// from `keep`.
pub fn keep_out(t: &mut toml::Table, keep: &mut dyn FnMut(&WithPassword) -> bool) {
    each_string_of(t, &mut |s| {
        if let Some(w) = split(s)
            && keep(&w)
        {
            *s = w.without;
        }
    });
}

/// Every address in `t` missing its password gets the one `find` has for its key. Whether any did. Pure apart from `find`.
pub fn bring_back(t: &mut toml::Table, find: &mut dyn FnMut(&str) -> Option<String>) -> bool {
    let mut any = false;
    each_string_of(t, &mut |s| {
        if let Some(pw) = missing(s).and_then(|k| find(&k)) {
            *s = with_password(s, &pw);
            any = true;
        }
    });
    any
}

/// The name in Credential Manager. A test copy with a settings folder of its own (`RUSTY_EXPLORER_CONFIG_DIR`) has names of its own
/// too: it never reads or replaces the passwords of the user's real copy.
fn target(key: &str) -> String {
    match std::env::var_os("RUSTY_EXPLORER_CONFIG_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => format!("rusty-explorer [{}] {key}", dir.to_string_lossy()),
        None => format!("rusty-explorer {key}"),
    }
}

/// What this process has already given Credential Manager: saves come often (every tab change) and need not write it again.
static KEPT: parking_lot::Mutex<Option<HashMap<String, String>>> = parking_lot::Mutex::new(None);

/// Before a save: the passwords out of `t`, into Credential Manager.
pub fn keep_out_of_file(t: &mut toml::Table) {
    let mut kept = KEPT.lock();
    let kept = kept.get_or_insert_with(HashMap::new);
    keep_out(t, &mut |w| {
        if kept.get(&w.key) == Some(&w.password) {
            return true;
        }
        let ok = rf_win::credentials::store(&target(&w.key), &w.user, &w.password);
        if ok {
            kept.insert(w.key.clone(), w.password.clone());
        } else {
            log::warn!("settings: Credential Manager did not take the password of {}; it stays in the settings file", w.key);
        }
        ok
    });
}

/// After a load: the passwords back into `t` from Credential Manager. Whether any came back.
pub fn bring_back_from_vault(t: &mut toml::Table) -> bool {
    let mut found: HashMap<String, Option<String>> = HashMap::new();
    let any = bring_back(t, &mut |k| found.entry(k.to_string()).or_insert_with(|| rf_win::credentials::read(&target(k))).clone());
    // (what is in the vault already need not be written there again by the next save)
    let mut kept = KEPT.lock();
    let kept = kept.get_or_insert_with(HashMap::new);
    for (k, pw) in found {
        if let Some(pw) = pw {
            kept.insert(k, pw);
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_taken_apart_the_way_the_ftp_connection_reads_it() {
        let w = split("ftp://user:pw@Example.com:2121/pub/dir").unwrap();
        assert_eq!(w, WithPassword { without: "ftp://user@Example.com:2121/pub/dir".into(), key: "ftp://user@example.com:2121".into(), user: "user".into(), password: "pw".into() });
        // a password with ":" and "@" in it: the user ends at the first ":", the password at the last "@"
        let w = split(r"FTP://me:a:b@c@host\pub").unwrap();
        assert_eq!((w.without.as_str(), w.user.as_str(), w.password.as_str(), w.key.as_str()), (r"FTP://me@host\pub", "me", "a:b@c", "ftp://me@host"));
        let u = rf_win::ftp::FtpUrl::parse(r"FTP://me:a:b@c@host\pub").unwrap();
        assert_eq!((u.user.as_deref(), u.pass.as_deref(), u.host.as_str()), (Some("me"), Some("a:b@c"), "host"), "the same as the connection");
        assert_eq!(split("ftp://host/x"), None, "no user");
        assert_eq!(split("ftp://user@host/x"), None, "no password");
        assert_eq!(split("ftp://user:@host/x"), None, "an empty password");
        assert_eq!(split("https://user:pw@host/x"), None, "only FTP");
        assert_eq!(split(r"C:\a:b@c"), None);
        assert_eq!(split("ftp://host/user:pw@x"), None, "an @ in the path is no user");
    }

    #[test]
    fn a_password_goes_back_where_it_was() {
        for addr in ["ftp://user:pw@host:21/a/b", r"ftp://u:p:q@h\x", "ftp://u:p@h", "ftp://me@work.example:pw@host/x"] {
            let w = split(addr).unwrap();
            assert_eq!(missing(&w.without).as_deref(), Some(w.key.as_str()));
            assert_eq!(with_password(&w.without, &w.password), addr);
        }
        assert_eq!(missing("ftp://host/x"), None, "anonymous: nothing is missing");
        assert_eq!(missing("ftp://u:p@host/x"), None);
    }

    fn table(text: &str) -> toml::Table {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn a_save_writes_no_password_and_a_load_brings_it_back() {
        let file = r#"
pinned = ["ftp://user:secret@ftp.example.com/pub", 'C:\Users\x']
session_tabs = ["ftp://user:secret@FTP.example.com/pub/sub", "ftp://anon.example.com/"]
[[saved_sessions]]
name = "work: user@x"
tabs = ["ftp://other:pw2@ftp.example.com:2121/"]
"#;
        let mut vault: HashMap<String, String> = HashMap::new();
        let mut t = table(file);
        keep_out(&mut t, &mut |w| {
            vault.insert(w.key.clone(), w.password.clone());
            true
        });
        let text = toml::to_string(&t).unwrap();
        assert!(!text.contains("secret") && !text.contains("pw2"), "{text}");
        assert!(text.contains("ftp://user@ftp.example.com/pub") && text.contains("ftp://other@ftp.example.com:2121/"), "{text}");
        assert_eq!(vault.len(), 2, "one per user and server: {vault:?}");
        assert!(bring_back(&mut t, &mut |k| vault.get(k).cloned()));
        assert_eq!(t, table(file), "everything as it was");
    }

    #[test]
    fn a_password_the_vault_refuses_stays_in_the_file() {
        let file = "pinned = [\"ftp://user:secret@host/pub\"]\n";
        let mut t = table(file);
        keep_out(&mut t, &mut |_| false);
        assert_eq!(t, table(file));
    }

    #[test]
    fn a_password_the_vault_does_not_have_leaves_the_address_as_it_is() {
        let file = "pinned = [\"ftp://user@host/pub\", \"ftp://host/\"]\n";
        let mut t = table(file);
        assert!(!bring_back(&mut t, &mut |_| None));
        assert_eq!(t, table(file));
    }
}
