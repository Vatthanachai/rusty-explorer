//! rf-win's `folder_custom`: a folder's own icon, which Windows keeps in its `desktop.ini`. The Linux desktops keep theirs in their
//! own metadata (GNOME's `metadata::custom-icon`), which is not read yet: no folder has an icon of its own here, setting one is not
//! offered, and there is no icon picker.

use std::path::Path;

/// Parsed custom icon entry from a folder's `desktop.ini`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderIcon {
    pub file: String,
    pub index: i32,
    pub localized: bool,
}

pub fn folder_icon_info(_dir: &Path) -> Option<FolderIcon> {
    None
}

pub fn folder_icon(_dir: &Path) -> Option<(String, i32)> {
    None
}

pub fn set_folder_icon(_dir: &Path, _icon: Option<(&str, i32)>) -> anyhow::Result<()> {
    anyhow::bail!("a folder's own icon is not on Linux yet")
}

/// Expands `$NAME` and `${NAME}` from the process environment (unknown names stay as written), Linux's way of writing a variable.
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('$') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        let (name, used) = match after.strip_prefix('{') {
            Some(r) => match r.find('}') {
                Some(b) => (&r[..b], b + 2),
                None => ("", 0),
            },
            None => {
                let n = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(after.len());
                (&after[..n], n)
            }
        };
        match std::env::var(name) {
            Ok(v) if !name.is_empty() => {
                out.push_str(&v);
                rest = &after[used..];
            }
            _ => {
                out.push('$');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Windows' "Change Icon" dialog. None here: nothing is picked.
pub fn pick_icon(_owner: crate::sta::HWND, _file: &str, _index: i32) -> Option<(String, i32)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_expanded_and_the_rest_stays() {
        let home = std::env::var("HOME").unwrap_or_default();
        assert_eq!(expand_env("$HOME/icons/a.png"), format!("{home}/icons/a.png"));
        assert_eq!(expand_env("${HOME}x"), format!("{home}x"));
        assert_eq!(expand_env("$RF_NO_SUCH_VAR/a"), "$RF_NO_SUCH_VAR/a");
        assert_eq!(expand_env("a$"), "a$");
        assert_eq!(expand_env("${unclosed"), "${unclosed");
        assert!(folder_icon(Path::new("/")).is_none() && set_folder_icon(Path::new("/"), None).is_err());
    }
}
