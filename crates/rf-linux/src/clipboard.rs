//! Files, text and pictures on the clipboard, in the formats Linux's file managers share: GNOME's `x-special/gnome-copied-files`
//! (a cut is told from a copy there), KDE's `application/x-kde-cutselection` beside the plain `text/uri-list`, and the paths as text
//! for an editor or a terminal.
//!
//! A Wayland program reaches the clipboard through its own window's connection only, and that is GPUI's. So the app hands the four
//! calls in ([`set_backend`], at its start) and this module never sees the display. The functions are rf-win's: those that read or
//! write belong on `sta::run`'s thread, the others answer from memory.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::copy_os::path_from;
use crate::fileops::Transfer;
use crate::sta::HWND;
use crate::thumb_os::file_uri;

const GNOME_FILES: &str = "x-special/gnome-copied-files";
const URI_LIST: &str = "text/uri-list";
const KDE_CUT: &str = "application/x-kde-cutselection";
const TEXTS: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
const PNG: &str = "image/png";
/// Pictures a paste can turn into a file besides PNG.
const PICTURES: [&str; 5] = ["image/jpeg", "image/webp", "image/bmp", "image/tiff", "image/gif"];

/// The display's clipboard by its formats (`gpui_linux::raw_clipboard`).
pub struct Backend {
    /// A number that changes with the content.
    pub sequence: fn() -> u32,
    pub formats: fn() -> Vec<String>,
    /// Waits for the program that copied.
    pub read: fn(&str) -> Option<Vec<u8>>,
    /// Waits for the interface thread; no formats at all empties the clipboard.
    pub write: fn(Vec<(String, Vec<u8>)>) -> anyhow::Result<()>,
}

static BACKEND: OnceLock<Backend> = OnceLock::new();

/// Hands in the display's clipboard (once; a second call is ignored). Without it the clipboard is empty and cannot be written.
pub fn set_backend(b: Backend) {
    let _ = BACKEND.set(b);
}

fn formats() -> Vec<String> {
    BACKEND.get().map(|b| (b.formats)()).unwrap_or_default()
}

fn read(format: &str) -> Option<Vec<u8>> {
    (BACKEND.get()?.read)(format)
}

fn write(formats: Vec<(String, Vec<u8>)>) -> anyhow::Result<()> {
    use anyhow::Context;
    let couldnt = || crate::tr::tr("couldn't open the clipboard");
    (BACKEND.get().with_context(couldnt)?.write)(formats).with_context(couldnt)
}

/// Empties the clipboard (so a paste can't pick up what was there before).
pub fn clear(_owner: HWND) -> anyhow::Result<()> {
    write(Vec::new())
}

/// Changes every time the clipboard's content changes.
pub fn sequence() -> u32 {
    BACKEND.get().map_or(0, |b| (b.sequence)())
}

/// Puts files on the clipboard for copy or cut.
pub fn set_files(_owner: HWND, paths: &[PathBuf], kind: Transfer) -> anyhow::Result<()> {
    write(files_as_formats(paths, kind)?)
}

/// The addresses of `paths`, which have to be full ones.
fn uris_of(paths: &[PathBuf]) -> anyhow::Result<Vec<String>> {
    let uris: Option<Vec<String>> = paths.iter().map(|p| file_uri(p)).collect();
    uris.filter(|u| !u.is_empty()).ok_or_else(|| anyhow::anyhow!("not a full path"))
}

fn uri_list(uris: &[String]) -> Vec<u8> {
    uris.iter().map(|u| format!("{u}\r\n")).collect::<String>().into_bytes()
}

/// `paths` as `text/uri-list`, what a drag carries.
pub(crate) fn files_as_list(paths: &[PathBuf]) -> anyhow::Result<Vec<u8>> {
    Ok(uri_list(&uris_of(paths)?))
}

fn files_as_formats(paths: &[PathBuf], kind: Transfer) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    let uris = uris_of(paths)?;
    let cut = matches!(kind, Transfer::Move);
    let text: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let mut out = vec![
        // (GNOME's has no line end after the last address: Files would read an empty one)
        (GNOME_FILES.to_string(), format!("{}\n{}", if cut { "cut" } else { "copy" }, uris.join("\n")).into_bytes()),
        (URI_LIST.to_string(), uri_list(&uris)),
        (KDE_CUT.to_string(), if cut { b"1".to_vec() } else { b"0".to_vec() }),
    ];
    out.extend(TEXTS.map(|t| (t.to_string(), text.join("\n").into_bytes())));
    Ok(out)
}

pub fn has_files() -> bool {
    files_in(&formats())
}

fn files_in(formats: &[String]) -> bool {
    formats.iter().any(|f| f == GNOME_FILES || f == URI_LIST)
}

/// Is there something Paste can bring into a folder?
pub fn can_paste() -> bool {
    let formats = formats();
    files_in(&formats) || content_in(&formats)
}

/// What a clipboard without files can still give a folder: a picture or text, which Paste writes as a new file.
pub enum Content {
    /// A picture that came as PNG: the file's own bytes.
    Png(Vec<u8>),
    /// A picture in another format, as `w * h * 4` RGBA bytes, top row first.
    Rgba { w: u32, h: u32, rgba: Vec<u8> },
    Text(String),
}

pub fn has_picture_or_text() -> bool {
    content_in(&formats())
}

fn content_in(formats: &[String]) -> bool {
    formats.iter().any(|f| TEXTS.contains(&f.as_str()) || f == PNG || PICTURES.contains(&f.as_str()))
}

/// Reads text, or else a picture, for a paste that has no files; text first, as rf-win does (and why). Blocking.
pub fn get_content(_owner: HWND) -> anyhow::Result<Option<Content>> {
    Ok(content_of(&formats(), &read))
}

fn content_of(formats: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Content> {
    // (addresses of files that are not on this computer, which `get_files` left out: a file made of their text is not what was meant)
    if files_in(formats) {
        return None;
    }
    let there = |f: &&str| formats.iter().any(|x| x == f);
    if let Some(bytes) = TEXTS.iter().find(|f| there(f)).and_then(|f| read(f)) {
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_end_matches('\0');
        if !text.trim().is_empty() {
            return Some(Content::Text(text.to_string()));
        }
    }
    if there(&PNG)
        && let Some(png) = read(PNG)
    {
        return Some(Content::Png(png));
    }
    let bytes = PICTURES.iter().find(|f| there(f)).and_then(|f| read(f))?;
    // (a broken picture that panics the decoder is none; the decoder's own limits bound its size)
    let img = crate::panic_net::catch_unwind(std::panic::AssertUnwindSafe(|| image::load_from_memory(&bytes).ok())).ok().flatten()?.into_rgba8();
    Some(Content::Rgba { w: img.width(), h: img.height(), rgba: img.into_raw() })
}

/// Reads files + intended operation (cut → Move) from the clipboard. Blocking.
pub fn get_files(_owner: HWND) -> anyhow::Result<Option<(Vec<PathBuf>, Transfer)>> {
    Ok(files_of(&formats(), &read))
}

fn files_of(formats: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<(Vec<PathBuf>, Transfer)> {
    let there = |f: &str| formats.iter().any(|x| x == f);
    let mut found = (Vec::new(), Transfer::Copy);
    if there(GNOME_FILES)
        && let Some(bytes) = read(GNOME_FILES)
    {
        let text = String::from_utf8_lossy(&bytes);
        // the first line is what is to be done with the rest
        let (verb, uris) = text.split_once('\n').unwrap_or((&text, ""));
        match verb.trim() {
            "cut" => found = (paths_of(uris), Transfer::Move),
            "copy" => found = (paths_of(uris), Transfer::Copy),
            _ => {}
        }
    }
    if found.0.is_empty() && there(URI_LIST) {
        let cut = there(KDE_CUT) && read(KDE_CUT).is_some_and(|b| b.first() == Some(&b'1'));
        found = (paths_of(&String::from_utf8_lossy(&read(URI_LIST)?)), if cut { Transfer::Move } else { Transfer::Copy });
    }
    (!found.0.is_empty()).then_some(found)
}

/// The files of this computer among the addresses, one a line (`#` starts a remark). Another program wrote them: what is no full
/// path is left out.
pub(crate) fn paths_of(uris: &str) -> Vec<PathBuf> {
    uris.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let rest = l.get(..7).filter(|s| s.eq_ignore_ascii_case("file://")).map(|_| &l[7..])?;
            let path = path_from(rest.strip_prefix("localhost").unwrap_or(rest));
            (path.is_absolute() && !path.as_os_str().as_encoded_bytes().contains(&0)).then_some(path)
        })
        .collect()
}

/// Puts a picture on the clipboard, as PNG (what every Linux program takes). `rgba` is rf-win's bitmap form, not needed here.
pub fn set_image(_owner: HWND, w: u32, h: u32, rgba: &[u8], png: &[u8]) -> anyhow::Result<()> {
    anyhow::ensure!(rgba.len() as u64 == u64::from(w) * u64::from(h) * 4, "picture size");
    write(vec![(PNG.to_string(), png.to_vec())])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(all: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
        all.iter().map(|(f, b)| (f.to_string(), b.to_vec())).collect()
    }

    fn files(all: &[(String, Vec<u8>)]) -> Option<(Vec<PathBuf>, Transfer)> {
        let formats: Vec<String> = all.iter().map(|(f, _)| f.clone()).collect();
        files_of(&formats, &|f| all.iter().find(|(x, _)| x == f).map(|(_, b)| b.clone()))
    }

    fn content(all: &[(String, Vec<u8>)]) -> Option<Content> {
        let formats: Vec<String> = all.iter().map(|(f, _)| f.clone()).collect();
        content_of(&formats, &|f| all.iter().find(|(x, _)| x == f).map(|(_, b)| b.clone()))
    }

    #[test]
    fn files_come_back_as_they_were_put_whatever_their_names() {
        use std::os::unix::ffi::OsStringExt;
        let odd = PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/\xff not text".to_vec()));
        let paths = vec![PathBuf::from("/tmp/a b#1%20.txt"), PathBuf::from("/tmp/two\nlines"), PathBuf::from("/tmp/ไทย"), odd];
        for (kind, cut) in [(Transfer::Copy, false), (Transfer::Move, true)] {
            let all = files_as_formats(&paths, kind).unwrap();
            let (back, kind) = files(&all).unwrap();
            assert_eq!((back, matches!(kind, Transfer::Move)), (paths.clone(), cut));
            // a program that knows only KDE's way reads the same
            let kde: Vec<_> = all.into_iter().filter(|(f, _)| f != GNOME_FILES).collect();
            let (back, kind) = files(&kde).unwrap();
            assert_eq!((back, matches!(kind, Transfer::Move)), (paths.clone(), cut));
        }
        assert!(files_as_formats(&[], Transfer::Copy).is_err());
        assert!(files_as_formats(&["relative".into()], Transfer::Copy).is_err());
    }

    #[test]
    fn gnomes_format_is_written_as_files_writes_it() {
        let all = files_as_formats(&["/tmp/a b".into(), "/c".into()], Transfer::Move).unwrap();
        let of = |f: &str| String::from_utf8(all.iter().find(|(x, _)| x == f).unwrap().1.clone()).unwrap();
        assert_eq!(of(GNOME_FILES), "cut\nfile:///tmp/a%20b\nfile:///c");
        assert_eq!(of(URI_LIST), "file:///tmp/a%20b\r\nfile:///c\r\n");
        assert_eq!(of("text/plain"), "/tmp/a b\n/c");
    }

    #[test]
    fn only_files_of_this_computer_are_taken_from_another_program() {
        let uris = b"# a remark\r\nhttps://example.org/a\r\nfile://localhost/l\r\nFILE:///up\r\nfile://other/x\r\nfile:rel\r\nsmb://nas/a\r\nfile:///n%00ul\r\n\r\nfile:///ok\r\n";
        let (paths, kind) = files(&clip(&[(URI_LIST, uris)])).unwrap();
        assert_eq!(paths, ["/l", "/up", "/ok"].map(PathBuf::from));
        assert!(matches!(kind, Transfer::Copy));
        assert!(files(&clip(&[(GNOME_FILES, b"cut")])).is_none());
        assert!(files(&clip(&[(GNOME_FILES, b"burn\nfile:///a")])).is_none(), "an unknown verb is nothing to do");
        assert!(files(&clip(&[(GNOME_FILES, b"\xff\xfe\x00")])).is_none());
        // what is only on a server is no text to make a file of
        let remote = clip(&[(URI_LIST, b"smb://nas/a\r\n"), ("text/plain", b"smb://nas/a")]);
        assert!(files(&remote).is_none() && content(&remote).is_none());
    }

    #[test]
    fn text_comes_before_a_picture_and_a_broken_picture_is_none() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut bmp = Vec::new();
        image::RgbImage::from_pixel(3, 2, image::Rgb([1, 2, 3])).write_to(&mut std::io::Cursor::new(&mut bmp), image::ImageFormat::Bmp).unwrap();
        assert!(matches!(content(&clip(&[(PNG, &png), ("UTF8_STRING", b"cells")])), Some(Content::Text(t)) if t == "cells"));
        assert!(matches!(content(&clip(&[(PNG, &png), ("text/plain", b"  \n")])), Some(Content::Png(p)) if p == png));
        assert!(matches!(content(&clip(&[("image/bmp", &bmp)])), Some(Content::Rgba { w: 3, h: 2, rgba }) if rgba[..4] == [1, 2, 3, 255]));
        assert!(content(&clip(&[("image/bmp", &bmp[..20])])).is_none());
        assert!(content(&clip(&[("text/html", b"<b>")])).is_none());
    }

    /// Any program may own the clipboard.
    #[test]
    fn fuzz_what_another_program_copied() {
        let is = |formats: &[&str]| formats.iter().map(|f| f.to_string()).collect::<Vec<_>>();
        crate::fuzz::changed(&[&b"copy\nfile:///a%20b\nfile://localhost/%E0%B8%81"[..], b"cut\r\nFILE:///x\r\n# no\r\n"], 5000, |b| {
            for format in [GNOME_FILES, URI_LIST] {
                if let Some((files, _)) = files_of(&is(&[format]), &|_| Some(b.to_vec())) {
                    assert!(!files.is_empty() && files.iter().all(|p| p.is_absolute() && !p.as_os_str().as_encoded_bytes().contains(&0)));
                }
            }
            for text in TEXTS {
                content_of(&is(&[text]), &|_| Some(b.to_vec()));
            }
        });
    }
}
