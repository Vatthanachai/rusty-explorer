//! What thumbnails need of Linux: where rf-win's `thumbs` asks the shell, this reads the file with our own decoders, and for a type
//! they do not know (a video, a PDF, a document) takes the thumbnail the desktop has already made, or has the desktop's program for
//! the type make one (`thumbnailers`).
//!
//! The desktop's thumbnails are files every Linux file manager shares (freedesktop.org's Thumbnail Managing Standard): PNGs named by
//! the MD5 of the file's address in `~/.cache/thumbnails`, with the file's time written inside. They are only read here: ours are kept
//! in our own cache (`thumb_disk`).
//!
//! There are no icons of types here: a request for one is an error, and the app draws its own symbol. Only a folder can have a picture
//! for its icon (`folder_custom`).

use std::io::{BufReader, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::thumbs::{Bgra, Kind};

/// How far below the rest the threads that make a list's thumbnails run. The kernel takes a thread's disk priority from it as well.
const BACKGROUND_NICE: i32 = 15;
/// Nothing bigger than this is held in memory for one picture: the file itself (where it is read whole) or its pixels.
const MAX_BYTES: u64 = 512 << 20;
/// A thumbnail of the desktop's has 1024 px at most: a file much bigger than such a PNG can be is none.
pub(crate) const MAX_CACHED: u64 = 16 << 20;
const MAX_CACHED_SIDE: u32 = 2048;

/// The calling thread gives way to the user's work from now on. (Linux keeps the nice value per thread, and 0 means the caller.)
pub fn be_background() {
    if let Err(e) = rustix::process::setpriority_process(None, BACKGROUND_NICE) {
        log::debug!("thumbnails: priority: {e}");
    }
}

/// The picture of a file that gave `thumbs::get_image` none so far.
pub fn image(path: &Path, size: u32, kind: Kind) -> anyhow::Result<Bgra> {
    if matches!(kind, Kind::Icon) {
        return folder_icon(path, size);
    }
    if crate::pane_picture::handles(path)
        && let Ok(b) = crate::pane_picture::decode(path, size)
    {
        return Ok(b);
    }
    if let Some(b) = desktop_thumbnail(path, size) {
        return Ok(b);
    }
    // (a common picture our decoder refused is broken or too big: no program is asked for it)
    if !crate::pane_picture::handles(path)
        && !other_picture(path)
        && let Some(mut img) = crate::thumbnailers::make(path, size).and_then(|png| decode_png(&png))
    {
        if crate::fileactions::is_font(path) {
            on_white(&mut img);
        }
        return Ok(crate::look::decode::bgra_within(img, size.max(1)));
    }
    // (KDE has no thumbnailer program for PDFs)
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        && !crate::thumbnailers::has("pdf")
        && let Some(b) = crate::thumbs::pdf_first_page(path, size)
    {
        return Ok(b);
    }
    anyhow::ensure!(other_picture(path) && std::fs::metadata(path)?.len() <= MAX_BYTES, "no picture of its own");
    crate::panic_net::catch_unwind(std::panic::AssertUnwindSafe(|| crate::look::decode::own_picture_thumbnail(path, size)))
        .ok()
        .flatten()
        .ok_or_else(|| anyhow::anyhow!("no picture of its own"))
}

/// The picture a folder was given for its icon.
fn folder_icon(dir: &Path, size: u32) -> anyhow::Result<Bgra> {
    let info = crate::folder_custom::folder_icon_info(dir).ok_or_else(|| anyhow::anyhow!("the app draws the icons itself"))?;
    let file = Path::new(&info.file);
    anyhow::ensure!(std::fs::metadata(file)?.len() <= MAX_BYTES, "too big for an icon");
    if crate::pane_picture::handles(file) {
        return picture(file, size);
    }
    crate::panic_net::catch_unwind(std::panic::AssertUnwindSafe(|| crate::look::decode::svg_thumbnail(file, size).or_else(|| crate::look::decode::own_picture_thumbnail(file, size))))
        .ok()
        .flatten()
        .ok_or_else(|| anyhow::anyhow!("no picture"))
}

/// White paper under a picture. A font's sample is black letters on nothing: on a dark theme they could not be seen.
fn on_white(img: &mut image::RgbaImage) {
    for p in img.pixels_mut() {
        let a = u32::from(p[3]);
        for c in &mut p.0[..3] {
            *c = ((u32::from(*c) * a + 255 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}

/// Picture types beside the common ones (`pane_picture::handles`) that our decoders read. By name: the decoder reads the whole file,
/// which a film must not be.
fn other_picture(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(&*ext, "ico" | "tga" | "qoi" | "exr" | "hdr" | "dds" | "pnm" | "pbm" | "pgm" | "ppm" | "pam") || crate::look::decode::is_raw(&ext)
}

/// A common picture, its long side at most `size`, turned upright; the first frame of an animated one. The file is read as it is
/// decoded, and a broken one that panics the decoder is an error.
pub fn picture(path: &Path, size: u32) -> anyhow::Result<Bgra> {
    // (a named pipe would never answer)
    anyhow::ensure!(std::fs::metadata(path)?.is_file(), "not a file");
    crate::panic_net::catch_unwind(std::panic::AssertUnwindSafe(|| first_frame(path, size))).unwrap_or_else(|_| Err(anyhow::anyhow!("the decoder panicked")))
}

fn first_frame(path: &Path, size: u32) -> anyhow::Result<Bgra> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    anyhow::ensure!(dec.total_bytes() <= MAX_BYTES, "too big to hold in memory");
    let turn = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let img = image::DynamicImage::from_decoder(dec)?.into_rgba8();
    let mut img = image::DynamicImage::ImageRgba8(shrink(img, size.max(1)));
    img.apply_orientation(turn);
    Ok(crate::look::decode::bgra_within(img.into_rgba8(), size.max(1)))
}

/// `img` with its long side at most `size`, its colours weighted by their alpha (a transparent pixel's black would darken the edges).
fn shrink(img: image::RgbaImage, size: u32) -> image::RgbaImage {
    use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images};
    let (w, h) = img.dimensions();
    let long = w.max(h);
    if long <= size {
        return img;
    }
    let side = |v: u32| ((u64::from(v) * u64::from(size) + u64::from(long) / 2) / u64::from(long)).max(1) as u32;
    let (nw, nh) = (side(w), side(h));
    let small = images::ImageRef::new(w, h, img.as_raw(), PixelType::U8x4).ok().and_then(|src| {
        let mut dst = images::Image::new(nw, nh, PixelType::U8x4);
        let how = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
        Resizer::new().resize(&src, &mut dst, &how).ok()?;
        image::RgbaImage::from_raw(nw, nh, dst.into_vec())
    });
    // (a refusal leaves the picture as it is: the caller fits it the slower way)
    small.unwrap_or(img)
}

/// The thumbnail the desktop keeps of the file, at most `size` on its long side; `None` when it has none, or one of an older version
/// of the file.
pub fn desktop_thumbnail(path: &Path, size: u32) -> Option<Bgra> {
    desktop_thumbnail_in(&dirs::cache_dir()?.join("thumbnails"), path, size)
}

fn desktop_thumbnail_in(cache: &Path, path: &Path, size: u32) -> Option<Bgra> {
    let name = cached_name(path)?;
    let changed = std::fs::metadata(path).ok().filter(|m| m.is_file())?.mtime();
    sizes_for(size).into_iter().find_map(|folder| {
        let img = read_cached(&cache.join(folder).join(&name), changed)?;
        Some(crate::look::decode::bgra_within(img, size.max(1)))
    })
}

/// The cache's folders in the order they are tried: the smallest one big enough, the bigger ones, then the biggest of the rest.
fn sizes_for(size: u32) -> Vec<&'static str> {
    const ALL: [(u32, &str); 4] = [(128, "normal"), (256, "large"), (512, "x-large"), (1024, "xx-large")];
    let enough = ALL.iter().filter(|(px, _)| *px >= size);
    enough.chain(ALL.iter().rev().filter(|(px, _)| *px < size)).map(|(_, f)| *f).collect()
}

/// The name of a file's thumbnail in the desktop's cache.
fn cached_name(path: &Path) -> Option<PathBuf> {
    use md5::{Digest, Md5};
    let hash = Md5::digest(file_uri(path)?.as_bytes());
    Some(PathBuf::from(hash.iter().map(|b| format!("{b:02x}")).collect::<String>() + ".png"))
}

/// The file's address as GLib writes it (`g_filename_to_uri`), which is what the desktops hash: another escaping of the same path
/// would be another name.
pub(crate) fn file_uri(path: &Path) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"!$&'()*+,-./:=@_~".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    Some(uri)
}

/// A thumbnail of the cache, when it was made of the file as it was at `changed` (seconds).
fn read_cached(file: &Path, changed: i64) -> Option<image::RgbaImage> {
    let f = std::fs::File::open(file).ok()?;
    if !f.metadata().ok().is_some_and(|m| m.is_file() && m.len() <= MAX_CACHED) {
        return None;
    }
    let mut bytes = Vec::new();
    BufReader::new(f).take(MAX_CACHED).read_to_end(&mut bytes).ok()?;
    // (some programs write the time with a fraction)
    let made_of: i64 = png_text(&bytes, "Thumb::MTime")?.split('.').next()?.trim().parse().ok()?;
    if made_of != changed {
        return None;
    }
    decode_png(&bytes)
}

/// A thumbnail another program wrote; `None` when it is broken or far bigger than one.
fn decode_png(bytes: &[u8]) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_CACHED_SIDE);
    limits.max_image_height = Some(MAX_CACHED_SIDE);
    reader.limits(limits);
    crate::panic_net::catch_unwind(std::panic::AssertUnwindSafe(|| reader.decode().ok())).ok().flatten().map(|i| i.into_rgba8())
}

/// The text a PNG carries under `key` (a plain `tEXt` chunk: what every desktop writes the time in).
fn png_text(png: &[u8], key: &str) -> Option<String> {
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    loop {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let kind = rest.get(4..8)?;
        let data = rest.get(8..len.checked_add(8)?)?;
        if kind == b"tEXt"
            && let Some(text) = data.strip_prefix(key.as_bytes()).and_then(|d| d.strip_prefix(b"\0"))
        {
            return Some(String::from_utf8_lossy(text).into_owned());
        }
        // (the chunk's checksum comes after its data)
        rest = rest.get(len.checked_add(12)?..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-thumb-os-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A PNG of one colour with a `tEXt` chunk after its header, as a desktop's thumbnailer writes it.
    fn cached_png(side: u32, colour: [u8; 4], text: &[(&str, &str)]) -> Vec<u8> {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(side, side, image::Rgba(colour)).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut out = png[..33].to_vec();
        for (k, v) in text {
            let mut chunk = b"tEXt".to_vec();
            chunk.extend([k.as_bytes(), b"\0", v.as_bytes()].concat());
            out.extend(((chunk.len() - 4) as u32).to_be_bytes());
            out.extend(&chunk);
            out.extend(crc32fast::hash(&chunk).to_be_bytes());
        }
        out.extend(&png[33..]);
        out
    }

    #[test]
    fn a_files_name_in_the_desktops_cache() {
        // the example of the standard itself
        assert_eq!(cached_name(Path::new("/home/jens/photos/me.png")).unwrap(), Path::new("c6ee772d9e49320e97ec29a7eb5b1697.png"));
        assert_eq!(file_uri(Path::new("/a b/ü#?;[1]%.png")).unwrap(), "file:///a%20b/%C3%BC%23%3F%3B%5B1%5D%25.png");
        assert_eq!(file_uri(Path::new("relative.png")), None);
    }

    /// The address is the one GLib makes, whatever the name: asked of GLib's own tool where there is one.
    #[test]
    fn the_address_is_the_one_glib_makes() {
        let dir = temp("uri");
        let file = dir.join("a !\"#$%&'()*+,-.09:;<=>?@AZ[\\]^_`az{|}~ ü ไทย.txt");
        std::fs::write(&file, b"x").unwrap();
        let said = std::process::Command::new("gio").arg("info").arg(&file).env("LC_ALL", "C.UTF-8").output();
        let uri = said.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).lines().find_map(|l| l.strip_prefix("uri: ").map(str::to_string)));
        match uri {
            Some(uri) => assert_eq!(file_uri(&file).unwrap(), uri),
            None => println!("NOT RUN: no gio here"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_desktops_thumbnail_is_used_until_the_file_changes() {
        let dir = temp("cache");
        let (film, cache) = (dir.join("film.mp4"), dir.join("thumbnails"));
        std::fs::write(&film, b"not really").unwrap();
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_700_000_000_900);
        std::fs::OpenOptions::new().write(true).open(&film).unwrap().set_modified(time).unwrap();
        let put = |folder: &str, bytes: &[u8]| {
            std::fs::create_dir_all(cache.join(folder)).unwrap();
            std::fs::write(cache.join(folder).join(cached_name(&film).unwrap()), bytes).unwrap();
        };
        assert!(desktop_thumbnail_in(&cache, &film, 96).is_none(), "no cache at all");
        let red = [200, 10, 20, 255];
        put("large", &cached_png(256, red, &[("Software", "x"), ("Thumb::MTime", "1700000000")]));
        let b = desktop_thumbnail_in(&cache, &film, 96).expect("the desktop's");
        assert_eq!((b.width, b.height, &b.data[..4]), (96, 96, &[20, 10, 200, 255][..]));
        let b = desktop_thumbnail_in(&cache, &film, 512).expect("a smaller one is better than none");
        assert_eq!(b.width, 256, "and is not enlarged");
        // an older version of the file, no time, a cut file, text
        for bad in [cached_png(256, red, &[("Thumb::MTime", "1699999999")]), cached_png(256, red, &[]), cached_png(256, red, &[("Thumb::MTime", "1700000000")])[..90].to_vec(), b"text".to_vec()] {
            put("large", &bad);
            assert!(desktop_thumbnail_in(&cache, &film, 96).is_none());
        }
        // a picture far bigger than a thumbnail is none
        put("large", &cached_png(MAX_CACHED_SIDE + 1, red, &[("Thumb::MTime", "1700000000")]));
        assert!(desktop_thumbnail_in(&cache, &film, 96).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fonts_sample_lies_on_white_paper() {
        let mut img = image::RgbaImage::from_raw(4, 1, vec![0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 128, 9, 8, 7, 255]).unwrap();
        on_white(&mut img);
        assert_eq!(img.into_raw(), [255, 255, 255, 255, 0, 0, 0, 255, 127, 127, 127, 255, 9, 8, 7, 255]);
    }

    #[test]
    fn broken_png_text_is_no_text() {
        assert_eq!(png_text(b"", "k"), None);
        let mut huge = b"\x89PNG\r\n\x1a\n".to_vec();
        huge.extend([0xff, 0xff, 0xff, 0xff, b't', b'E', b'X', b't', b'k', 0]);
        assert_eq!(png_text(&huge, "k"), None, "a length past the end");
        assert_eq!(png_text(&cached_png(4, [0; 4], &[("key", "v")]), "k"), None, "another key that starts the same");
    }

    #[test]
    fn the_smallest_size_that_is_big_enough_comes_first() {
        assert_eq!(sizes_for(96), ["normal", "large", "x-large", "xx-large"]);
        assert_eq!(sizes_for(300), ["x-large", "xx-large", "large", "normal"]);
        assert_eq!(sizes_for(2000), ["xx-large", "x-large", "large", "normal"]);
    }

    /// An animation's thumbnail is its first frame, a transparent picture keeps its colours when made smaller, and what has no
    /// picture (a text, a folder, a pipe, an icon's request) is an error that comes at once.
    #[test]
    fn what_get_image_makes_of_files() {
        use crate::thumbs::get_image;
        let dir = temp("kinds");
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rf-win/tests/data/look");
        let b = get_image(&data.join("anim.gif"), 16, Kind::Thumbnail).unwrap();
        assert!(b.width.max(b.height) <= 16);
        for f in ["a.png", "a.jpg", "a.webp", "a.svg"] {
            let b = get_image(&data.join(f), 32, Kind::Thumbnail).unwrap_or_else(|e| panic!("{f}: {e}"));
            assert_eq!(b.width.max(b.height), 32, "{f}");
        }
        let half = dir.join("half.png");
        image::RgbaImage::from_fn(90, 90, |x, _| if x < 41 { image::Rgba([250, 200, 40, 255]) } else { image::Rgba([0, 0, 0, 0]) }).save(&half).unwrap();
        let b = get_image(&half, 20, Kind::Thumbnail).unwrap();
        for p in b.data.chunks_exact(4).filter(|p| p[3] > 20) {
            assert!(p[0].abs_diff(40) < 14 && p[1].abs_diff(200) < 14 && p[2].abs_diff(250) < 14, "{p:?}");
        }
        let qoi = dir.join("q.qoi");
        image::RgbaImage::from_pixel(64, 32, image::Rgba([1, 2, 3, 255])).save(&qoi).unwrap();
        assert_eq!(get_image(&qoi, 32, Kind::Thumbnail).unwrap().height, 16);
        let text = dir.join("a.jpg");
        std::fs::write(&text, b"text").unwrap();
        let pipe = dir.join("pipe.jpg");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        for kind in [Kind::Thumbnail, Kind::ThumbnailOnly] {
            for p in [&text, &pipe, &dir, &dir.join("none.png"), &dir.join("none.mp4")] {
                assert!(get_image(p, 32, kind).is_err(), "{}", p.display());
            }
        }
        assert!(get_image(&half, 32, Kind::Icon).is_err(), "icons are the app's own");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fuzz_a_changed_thumbnail_of_the_desktop() {
        let png = cached_png(64, [1, 2, 3, 255], &[("Thumb::URI", "file:///a"), ("Thumb::MTime", "1700000000")]);
        crate::fuzz::changed(&[&png], 3000, |b| {
            png_text(b, "Thumb::MTime");
            assert!(decode_png(b).is_none_or(|i| i.width() <= MAX_CACHED_SIDE && i.height() <= MAX_CACHED_SIDE));
        });
    }
}
