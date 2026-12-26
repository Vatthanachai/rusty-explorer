//! The desktop's recent files: `recently-used.xbel` in the user's data folder, which the GTK and KDE programs write when they open or
//! save a file (freedesktop's Desktop Bookmark specification). Only read here: a program that opens a file for the app writes it.

use std::path::{Path, PathBuf};

/// A list longer than this is not read: GTK keeps a month of files, some hundred bytes each.
const MOST_BYTES: u64 = 16 << 20;

const FILE: &str = "recently-used.xbel";

/// The folder the list is in, which is watched, and not the file: each change is a new file put in the old
/// one's place, and the first one may be made while the app runs.
pub fn dir() -> Option<PathBuf> {
    dirs::data_dir().filter(|d| d.is_dir())
}

/// The newest files of the list: when each was used last (Unix ms) and its path. Whether they are still there is not looked at.
pub fn list(most: usize) -> Vec<(i64, PathBuf)> {
    dirs::data_dir().map(|d| read(&d.join(FILE), most)).unwrap_or_default()
}

fn read(file: &Path, most: usize) -> Vec<(i64, PathBuf)> {
    if !std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= MOST_BYTES) {
        return Vec::new();
    }
    std::fs::read_to_string(file).map(|t| parse(&t, most)).unwrap_or_default()
}

/// Newest first. What is no file of this computer, has no time or was marked private by its program is left out; a list that is no XML
/// is empty. Pure.
fn parse(text: &str, most: usize) -> Vec<(i64, PathBuf)> {
    let doc = match roxmltree::Document::parse(text) {
        Ok(d) => d,
        Err(e) => {
            log::warn!("recent files: the desktop's list cannot be read: {e}");
            return Vec::new();
        }
    };
    let mut out: Vec<(i64, PathBuf)> = doc
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("bookmark") && !n.descendants().any(|d| d.tag_name().name() == "private"))
        .filter_map(|n| {
            // (`visited` is not looked at: GTK moves `modified` each time a program uses the file)
            let at = n.attribute("modified")?.parse::<jiff::Timestamp>().ok()?.as_millisecond();
            Some((at, crate::clipboard::paths_of(n.attribute("href")?).pop()?))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    out.truncate(most);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks" xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info">"#;

    fn mark(href: &str, modified: &str, inside: &str) -> String {
        format!(
            r#"<bookmark href="{href}" added="2026-01-01T00:00:00Z" modified="{modified}" visited="2026-01-01T00:00:00Z"><info><metadata owner="http://freedesktop.org"><mime:mime-type type="text/plain"/>{inside}</metadata></info></bookmark>"#
        )
    }

    #[test]
    fn the_newest_files_of_this_computer() {
        let text = [
            HEAD.to_string(),
            mark("file:///home/a/old.txt", "2026-12-01T10:00:00Z", ""),
            mark("file:///home/a/%E0%B8%A0%E0%B8%B2%E0%B8%9E%20&amp;%201.png", "2026-12-25T08:30:00.250000Z", ""),
            mark("https://example.org/a", "2026-12-25T09:00:00Z", ""),
            mark("file:///home/a/secret.txt", "2026-12-25T09:00:00Z", "<bookmark:private/>"),
            mark("file:///home/a/bad-time.txt", "yesterday", ""),
            mark("file:///home/a/new.txt", "2026-12-24T10:00:00Z", ""),
            "</xbel>".to_string(),
        ]
        .concat();
        let got = parse(&text, 10);
        let names: Vec<&str> = got.iter().map(|(_, p)| p.to_str().unwrap()).collect();
        assert_eq!(names, ["/home/a/ภาพ & 1.png", "/home/a/new.txt", "/home/a/old.txt"]);
        assert_eq!(got[2].0, 1_796_119_200_000, "Unix time in ms");
        assert_eq!(parse(&text, 1).len(), 1);
    }

    /// A stack overflow would end the app.
    #[test]
    fn a_list_nested_very_deep_is_empty() {
        assert!(parse(&"<a>".repeat(MOST_BYTES as usize / 3), 5).is_empty());
        assert!(parse(&format!("<xbel>{}{}</xbel>", "<a>".repeat(200_000), "</a>".repeat(200_000)), 5).is_empty());
    }

    #[test]
    fn a_broken_list_is_empty() {
        for text in ["", "no xml", HEAD, "<xbel><bookmark/></xbel>", r#"<!DOCTYPE x [<!ENTITY a "b">]><xbel>&a;</xbel>"#] {
            assert!(parse(text, 10).is_empty(), "{text:?}");
        }
        assert!(read(Path::new("/nowhere/x.xbel"), 10).is_empty());
        assert!(read(Path::new("/dev/zero"), 10).is_empty(), "no plain file");
    }

    #[test]
    fn fuzz_a_changed_list() {
        let text = [HEAD, &mark("file:///home/a/%E0%B8%A0&amp;1.png", "2026-12-25T08:30:00.250000Z", ""), &mark("file:///b", "2026-12-24T10:00:00Z", "<bookmark:private/>"), "</xbel>"].concat();
        crate::fuzz::changed_text(&[&text], 3000, |t| assert!(parse(t, 5).iter().all(|(_, p)| p.is_absolute())));
    }
}
