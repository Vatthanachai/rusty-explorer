//! rf-win's `rotate`: "Rotate left / right" on pictures, without losing anything of them.
//!
//! * JPEG and TIFF: only the orientation in the file changes (the EXIF tag), which picture programs and our thumbnails follow. The
//!   tag is written in its place; a file without one gets it.
//! * PNG, BMP and a GIF of one frame: the pixels are turned and written in the same format, to a new file that takes the old one's
//!   place once it is complete. A PNG keeps its colour profile, texts and EXIF.
//!
//! WebP, HEIC and icons are not offered: they could only be written again with a loss or in another kind.
//!
//! Reads and writes files: call off the interface thread.

use std::fs::{File, OpenOptions};
use std::io::{Cursor, Read, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::Path;

use anyhow::{Context, bail, ensure};
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat};

use crate::tr::tr;

/// Nothing bigger is held in memory: the file, or its pixels.
const MAX_BYTES: u64 = 512 << 20;

pub fn can_rotate(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(e.as_str(), "jpg" | "jpeg" | "jfif" | "jpe" | "png" | "bmp" | "tif" | "tiff" | "gif")
}

/// The next EXIF orientation after a turn by 90 degrees (as in rf-win).
fn next_orientation(cur: u16, clockwise: bool) -> u16 {
    // 1 → 6 → 3 → 8 → 1 (plain); 2 → 7 → 4 → 5 → 2 (mirrored)
    const CW: [(u16, u16); 8] = [(1, 6), (6, 3), (3, 8), (8, 1), (2, 7), (7, 4), (4, 5), (5, 2)];
    let cur = if (1..=8).contains(&cur) { cur } else { 1 };
    CW.iter().find_map(|&(a, b)| if clockwise { (a == cur).then_some(b) } else { (b == cur).then_some(a) }).unwrap_or(1)
}

/// Rotates one picture by 90 degrees (clockwise or counter-clockwise).
pub fn rotate(path: &Path, clockwise: bool) -> anyhow::Result<()> {
    ensure!(can_rotate(path), tr("This file type can't be rotated"));
    // (a link stays one: the picture it leads to is turned)
    let path = std::fs::canonicalize(path)?;
    ensure!(std::fs::metadata(&path)?.is_file(), "not a file");
    // (writing is asked for now: a file that may not be written must not be replaced either)
    let file = OpenOptions::new().read(true).write(true).open(&path)?;
    let mut old = Vec::new();
    (&file).take(MAX_BYTES + 1).read_to_end(&mut old)?;
    ensure!(old.len() as u64 <= MAX_BYTES, "too big to hold in memory");
    let new = crate::panic_net::catch_unwind(std::panic::AssertUnwindSafe(|| turned(&old, clockwise))).unwrap_or_else(|_| bail!("the picture can't be read"))?;
    // A tag changed in its place: those bytes are written and nothing else about the file changes.
    if new.len() == old.len() {
        let differ = |(a, b): (&u8, &u8)| a != b;
        let (first, last) = (old.iter().zip(&new).position(differ), old.iter().zip(&new).rposition(differ));
        match (first, last) {
            (Some(a), Some(b)) if b - a < 4 => return Ok(file.write_all_at(&new[a..=b], a as u64)?),
            (None, _) => return Ok(()),
            _ => {}
        }
    }
    replace(&path, &file, &new)
}

/// `new` in the place of the file at `path`, open as `old`, once all of it is on the disk.
fn replace(path: &Path, old: &File, new: &[u8]) -> anyhow::Result<()> {
    let mut name = path.file_name().context("no name")?.to_os_string();
    name.push(".rf-rotate.tmp");
    let tmp = path.with_file_name(name);
    let mut f = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    let done = (|| {
        f.write_all(new)?;
        crate::copy_os::copy_attributes(old, &f);
        f.set_permissions(old.metadata()?.permissions())?;
        f.sync_data()?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = done {
        let _ = std::fs::remove_file(&tmp);
        bail!(tr("Couldn't change the picture: {error}").replace("{error}", &e.to_string()));
    }
    Ok(())
}

/// The file `old` with its picture turned. By what it is, not by its name.
fn turned(old: &[u8], clockwise: bool) -> anyhow::Result<Vec<u8>> {
    turned_within(old, clockwise, MAX_BYTES)
}

/// [`turned`], refusing a picture that would take more than `most` bytes in memory.
fn turned_within(old: &[u8], clockwise: bool, most: u64) -> anyhow::Result<Vec<u8>> {
    match image::guess_format(old)? {
        ImageFormat::Jpeg => jpeg(old, clockwise),
        ImageFormat::Tiff => {
            let mut new = old.to_vec();
            ensure!(set_orientation(&mut new, |o| next_orientation(o, clockwise))? == 0, tr("Multi-frame (animated) pictures can't be rotated"));
            Ok(new)
        }
        ImageFormat::Png => png(old, clockwise, most),
        ImageFormat::Gif => {
            let mut dec = fits(image::codecs::gif::GifDecoder::new(Cursor::new(old))?, most)?;
            // (a frame has a size of its own, which may be far more than the picture's)
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(most);
            dec.set_limits(limits)?;
            let mut frames = dec.into_frames();
            let first = frames.next().context("no picture")??;
            ensure!(frames.next().is_none(), tr("Multi-frame (animated) pictures can't be rotated"));
            let mut out = Vec::new();
            let img = turn(DynamicImage::ImageRgba8(first.into_buffer()), clockwise).into_rgba8();
            image::codecs::gif::GifEncoder::new(&mut out).encode_frame(image::Frame::new(img))?;
            Ok(out)
        }
        ImageFormat::Bmp => {
            let img = DynamicImage::from_decoder(fits(image::codecs::bmp::BmpDecoder::new(Cursor::new(old))?, most)?)?;
            let mut out = Cursor::new(Vec::new());
            turn(img, clockwise).write_to(&mut out, ImageFormat::Bmp)?;
            Ok(out.into_inner())
        }
        _ => bail!(tr("This file type can't be rotated")),
    }
}

fn turn(img: DynamicImage, clockwise: bool) -> DynamicImage {
    if clockwise { img.rotate90() } else { img.rotate270() }
}

fn fits<D: ImageDecoder>(d: D, most: u64) -> anyhow::Result<D> {
    ensure!(d.total_bytes() <= most, "too big to hold in memory");
    Ok(d)
}

fn jpeg(old: &[u8], clockwise: bool) -> anyhow::Result<Vec<u8>> {
    const EXIF: &[u8] = b"Exif\0\0";
    // the segments before the picture's data: FF, what it is, its length (which counts itself), its content
    let mut at = 2;
    let mut new_goes = 2;
    while let Some(&[0xFF, kind]) = old.get(at..at + 2) {
        if kind == 0xFF {
            at += 1; // (filling)
            continue;
        }
        // the data begins, or a kind that has no length
        if matches!(kind, 0xDA | 0xD9 | 0x01 | 0xD0..=0xD8) {
            break;
        }
        let len = old.get(at + 2..at + 4).map_or(0, |l| usize::from(l[0]) << 8 | usize::from(l[1]));
        let end = at + 2 + len;
        ensure!(len >= 2 && end <= old.len(), "a damaged JPEG");
        let body = &old[at + 4..end];
        if kind == 0xE1 && body.starts_with(EXIF) {
            let mut tiff = body[EXIF.len()..].to_vec();
            set_orientation(&mut tiff, |o| next_orientation(o, clockwise))?;
            return Ok([&old[..at], &exif_segment(EXIF, &tiff)?, &old[end..]].concat());
        }
        // (JFIF wants to be the first)
        if kind == 0xE0 && at == new_goes {
            new_goes = end;
        }
        at = end;
    }
    let mut tiff = b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec();
    set_orientation(&mut tiff, |o| next_orientation(o, clockwise))?;
    Ok([&old[..new_goes], &exif_segment(EXIF, &tiff)?, &old[new_goes..]].concat())
}

fn exif_segment(name: &[u8], tiff: &[u8]) -> anyhow::Result<Vec<u8>> {
    let len = u16::try_from(2 + name.len() + tiff.len()).context("no room in the picture's EXIF")?;
    Ok([&[0xFF, 0xE1], &len.to_be_bytes()[..], name, tiff].concat())
}

/// Changes the orientation in a TIFF structure (a TIFF file, or a picture's EXIF): in its place, or, when it has none, in a copy of
/// its first directory at the end, so that nothing that is there moves. Answers where the next directory is (0: there is none).
fn set_orientation(tiff: &mut Vec<u8>, to: impl FnOnce(u16) -> u16) -> anyhow::Result<u32> {
    const ORIENTATION: u16 = 0x0112;
    const SHORT: u16 = 3;
    let little = match tiff.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => bail!("the picture's EXIF can't be read"),
    };
    let u16_of = |b: &[u8]| if little { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) };
    let u32_of = |b: &[u8]| if little { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) };
    let of_u16 = |v: u16| if little { v.to_le_bytes() } else { v.to_be_bytes() };
    let of_u32 = |v: u32| if little { v.to_le_bytes() } else { v.to_be_bytes() };
    let broken = "the picture's EXIF can't be read";
    let dir = u32_of(tiff.get(4..8).context(broken)?) as usize;
    let count = u16_of(tiff.get(dir..dir.saturating_add(2)).context(broken)?);
    let entries = dir + 2..dir + 2 + usize::from(count) * 12;
    let next = u32_of(tiff.get(entries.end..entries.end + 4).context(broken)?);
    if let Some(e) = entries.clone().step_by(12).find(|&e| u16_of(&tiff[e..]) == ORIENTATION) {
        ensure!(u16_of(&tiff[e + 2..]) == SHORT && u32_of(&tiff[e + 4..]) == 1, broken);
        let v = of_u16(to(u16_of(&tiff[e + 8..])));
        tiff[e + 8..e + 10].copy_from_slice(&v);
        return Ok(next);
    }
    // (the entries are in the order of their numbers)
    let split = entries.clone().step_by(12).find(|&e| u16_of(&tiff[e..]) > ORIENTATION).unwrap_or(entries.end);
    let mut copy = of_u16(count.checked_add(1).context(broken)?).to_vec();
    copy.extend_from_slice(&tiff[entries.start..split]);
    for part in [&of_u16(ORIENTATION)[..], &of_u16(SHORT), &of_u32(1), &of_u16(to(1)), &[0, 0]] {
        copy.extend_from_slice(part);
    }
    copy.extend_from_slice(&tiff[split..entries.end + 4]);
    if tiff.len() % 2 == 1 {
        tiff.push(0);
    }
    let at = of_u32(u32::try_from(tiff.len()).context(broken)?);
    tiff[4..8].copy_from_slice(&at);
    tiff.extend(copy);
    Ok(next)
}

fn png(old: &[u8], clockwise: bool, most: u64) -> anyhow::Result<Vec<u8>> {
    // after IHDR (8 bytes of signature, 25 of its own), where everything that may be kept may stand
    const HEAD: usize = 8 + 25;
    let mut dec = fits(image::codecs::png::PngDecoder::new(Cursor::new(old))?, most)?;
    ensure!(!dec.is_apng()?, tr("Multi-frame (animated) pictures can't be rotated"));
    // (an orientation in its EXIF is worked into the pixels, and the EXIF says upright below)
    let was = dec.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(dec)?;
    img.apply_orientation(was);
    let mut plain = Vec::new();
    // (the quick way, which `write_to` takes, makes a drawing several times bigger)
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    turn(img, clockwise).write_with_encoder(PngEncoder::new_with_quality(&mut plain, CompressionType::Default, FilterType::Adaptive))?;
    ensure!(plain.len() > HEAD, "no picture written");
    let mut out = plain[..HEAD].to_vec();
    let mut at = 8;
    while let Some(head) = old.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some(body) = old.get(at + 8..(at + 8).saturating_add(len)) else { break };
        let kind = &head[4..8];
        let mut body = body.to_vec();
        let keep = match kind {
            b"iCCP" | b"sRGB" | b"gAMA" | b"cHRM" | b"cICP" | b"mDCV" | b"cLLI" | b"tEXt" | b"zTXt" | b"iTXt" => true,
            b"pHYs" if len == 9 => {
                body[..8].rotate_left(4); // (dots across and down)
                true
            }
            b"eXIf" => set_orientation(&mut body, |_| 1).is_ok(),
            _ => false,
        };
        if keep {
            let mut crc = crc32fast::Hasher::new();
            crc.update(kind);
            crc.update(&body);
            for part in [&(body.len() as u32).to_be_bytes()[..], kind, &body, &crc.finalize().to_be_bytes()] {
                out.extend_from_slice(part);
            }
        }
        at += 12 + len;
    }
    out.extend_from_slice(&plain[HEAD..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rf-rotate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// 24 x 16: red on the left half, blue on the right.
    fn picture() -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(24, 16, |x, _| image::Rgb(if x < 12 { [255, 0, 0] } else { [0, 0, 255] })))
    }

    fn file(format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        picture().write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    /// The picture as our own viewer shows it.
    fn shown(p: &Path) -> image::RgbImage {
        let mut dec = image::ImageReader::open(p).unwrap().with_guessed_format().unwrap().into_decoder().unwrap();
        let turn = dec.orientation().unwrap();
        let mut img = DynamicImage::from_decoder(dec).unwrap();
        img.apply_orientation(turn);
        img.into_rgb8()
    }

    #[test]
    fn every_kind_turns_and_comes_back() {
        let dir = temp("kinds");
        for (name, format) in [("a.jpg", ImageFormat::Jpeg), ("a.tif", ImageFormat::Tiff), ("a.png", ImageFormat::Png), ("a.gif", ImageFormat::Gif), ("a.bmp", ImageFormat::Bmp)] {
            let p = dir.join(name);
            std::fs::write(&p, file(format)).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o640)).unwrap();
            let before = shown(&p);
            let is = |x: u32, y: u32, c: usize| shown(&p).get_pixel(x, y)[c] > 200;
            rotate(&p, true).unwrap();
            assert_eq!(shown(&p).dimensions(), (16, 24), "{name}");
            assert!(is(8, 2, 0) && is(8, 21, 2), "{name}: the left side is at the top");
            rotate(&p, false).unwrap();
            assert_eq!(shown(&p), before, "{name}: nothing lost");
            rotate(&p, false).unwrap();
            assert!(is(8, 2, 2) && is(8, 21, 0), "{name}: the right side is at the top");
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o640, "{name}");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 5, "no other file left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_jpegs_picture_data_and_exif_stay() {
        let plain = file(ImageFormat::Jpeg);
        let once = jpeg(&plain, true).unwrap();
        // (what is added is one segment, and everything else is as it was)
        assert_eq!(once.len(), plain.len() + 4 + 6 + 32);
        assert!(once.ends_with(&plain[20..]), "after JFIF nothing changed");
        let twice = jpeg(&once, true).unwrap();
        assert_eq!(once.iter().zip(&twice).filter(|(a, b)| a != b).count(), 1, "the tag in its place");
        // an EXIF of another program with no orientation, big-endian: a make (0x010F), a copyright (0x8298) and a next, empty directory
        let tiff = b"MM\0*\0\0\0\x08\0\x02\x01\x0F\0\x02\0\0\0\x03AB\0\0\x82\x98\0\x02\0\0\0\x03CD\0\0\0\0\0\x26\0\0\0\0\0\0".to_vec();
        let mut new = tiff.clone();
        assert_eq!(set_orientation(&mut new, |o| next_orientation(o, true)).unwrap(), 0x26);
        assert_eq!((&new[..4], &new[8..tiff.len()]), (&tiff[..4], &tiff[8..]), "nothing moved");
        let ex = exif::Reader::new().read_raw(new).unwrap();
        let text = |t| ex.get_field(t, exif::In::PRIMARY).unwrap().display_value().to_string();
        assert_eq!((text(exif::Tag::Make), text(exif::Tag::Copyright)), ("\"AB\"".into(), "\"CD\"".into()));
        assert_eq!(ex.get_field(exif::Tag::Orientation, exif::In::PRIMARY).unwrap().value.get_uint(0), Some(6));
    }

    #[test]
    fn a_png_keeps_what_it_says_beside_the_pixels() {
        let plain = file(ImageFormat::Png);
        let chunk = |kind: &[u8; 4], body: &[u8]| {
            let mut crc = crc32fast::Hasher::new();
            crc.update(kind);
            crc.update(body);
            [&(body.len() as u32).to_be_bytes()[..], kind, body, &crc.finalize().to_be_bytes()].concat()
        };
        let mut turned_exif = b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec();
        set_orientation(&mut turned_exif, |_| 3).unwrap();
        let old = [&plain[..33], &chunk(b"gAMA", &[0, 0, 177, 143]), &chunk(b"pHYs", &[0, 0, 0, 1, 0, 0, 0, 2, 1]), &chunk(b"tEXt", b"Title\0x"), &chunk(b"eXIf", &turned_exif), &plain[33..]].concat();
        let new = png(&old, true, MAX_BYTES).unwrap();
        let has = |part: &[u8]| new.windows(part.len()).any(|w| w == part);
        assert!(has(&chunk(b"gAMA", &[0, 0, 177, 143])) && has(&chunk(b"tEXt", b"Title\0x")));
        assert!(has(&chunk(b"pHYs", &[0, 0, 0, 2, 0, 0, 0, 1, 1])), "the dots of the two sides changed places");
        let dir = temp("png");
        let p = dir.join("a.png");
        std::fs::write(&p, &new).unwrap();
        // upside down by its EXIF, so blue was on the left: now it is at the top
        assert_eq!(shown(&p).dimensions(), (16, 24));
        assert_eq!(shown(&p).get_pixel(8, 2).0, [0, 0, 255]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_cant_be_turned_stays_as_it_is() {
        let dir = temp("bad");
        let two_frames = {
            let mut out = Vec::new();
            let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
            enc.encode_frames([image::Frame::new(picture().into_rgba8()), image::Frame::new(picture().rotate180().into_rgba8())]).unwrap();
            drop(enc);
            out
        };
        let jpg = file(ImageFormat::Jpeg);
        let tif = file(ImageFormat::Tiff);
        for (name, bytes) in [("a.gif", &two_frames[..]), ("b.jpg", b"\xFF\xD8\xFF\xE1\xFF\xFFExif"), ("c.png", b"no picture"), ("d.tif", &tif[..7]), ("e.jpg", b""), ("f.png", b"\x89PNG\r\n\x1a\n")] {
            let p = dir.join(name);
            std::fs::write(&p, bytes).unwrap();
            assert!(rotate(&p, true).is_err(), "{name}");
            assert_eq!(std::fs::read(&p).unwrap(), bytes, "{name}");
        }
        assert!(rotate(&dir.join("a.webp"), true).is_err() && rotate(&dir.join("none.jpg"), true).is_err());
        // cut or changed anywhere, a file is refused or turned, and no reader runs past its end
        for old in [&jpg, &tif] {
            for i in 0..old.len().min(400) {
                let _ = turned(&old[..i], true);
                let mut other = old.clone();
                other[i] = 0xFF;
                let _ = turned(&other, true);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_link_leads_to_the_picture_that_is_turned() {
        let dir = temp("link");
        std::fs::write(dir.join("a.bmp"), file(ImageFormat::Bmp)).unwrap();
        std::os::unix::fs::symlink("a.bmp", dir.join("l.bmp")).unwrap();
        rotate(&dir.join("l.bmp"), true).unwrap();
        assert!(std::fs::symlink_metadata(dir.join("l.bmp")).unwrap().is_symlink());
        assert_eq!(shown(&dir.join("a.bmp")).dimensions(), (16, 24));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_small_gif_that_says_it_is_huge_is_refused() {
        let mut gif = file(ImageFormat::Gif);
        let frame = gif.iter().position(|&b| b == b',').unwrap();
        let mut whole = gif.clone();
        whole[6..10].fill(0xFF);
        assert!(turned(&whole, true).unwrap_err().to_string().contains("too big"));
        // the picture small, its frame huge
        gif[frame + 5..frame + 9].fill(0xFF);
        assert!(turned(&gif, true).is_err());
    }

    /// Turning a picture happens in the app itself, where a panic would end it.
    #[test]
    fn fuzz_a_changed_picture_is_turned_or_refused() {
        for format in [ImageFormat::Jpeg, ImageFormat::Tiff, ImageFormat::Png, ImageFormat::Gif, ImageFormat::Bmp] {
            let plain = file(format);
            // (with an orientation: turned once)
            let once = turned(&plain, true).unwrap();
            crate::fuzz::changed(&[&plain, &once], 600, |b| {
                // (a big one would only be slow)
                if let Ok(new) = turned_within(b, true, 4 << 20) {
                    assert!(image::guess_format(&new).is_ok(), "no picture any more");
                }
            });
        }
    }
}
