//! rf-win's `props`: a file's media details for the preview pane, the hover card and Properties. Windows asks its property system;
//! Linux has none every desktop shares, so they are read here from the file: a picture's header and EXIF (the `image` and
//! `kamadak-exif` crates rf-linux already has), a video's or an MP4 audio file's track tables (rustdecoder's container reader, which
//! reads indexes and decodes nothing). Music tags (MP3, FLAC) and documents' pages and authors are not read yet. The labels are
//! rf-win's (the English the app translates); the values are written the way Windows shows them where rf-app reads them back
//! ("Duration" as 00:01:23).

use std::path::Path;

/// Extensions read as pictures: what the `image` crate here opens, by name (its header says the rest).
const PICTURES: &[&str] = &["jpg", "jpeg", "jfif", "png", "gif", "webp", "bmp", "ico", "tif", "tiff", "tga", "qoi", "exr", "hdr", "dds", "pnm", "pbm", "pgm", "ppm"];

/// Returns non-empty properties as (label, value).
pub fn media_props(path: &Path) -> Vec<(&'static str, String)> {
    let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) else { return Vec::new() };
    if PICTURES.contains(&ext.as_str()) {
        return picture(path);
    }
    if rustdecoder::container::EXTENSIONS.contains(&ext.as_str()) || matches!(ext.as_str(), "m4a" | "m4b" | "mka") {
        return movie(path);
    }
    Vec::new()
}

fn picture(path: &Path) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    // (the header only: `into_decoder` reads no pixels)
    let header = image::ImageReader::open(path).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.into_decoder().ok());
    if let Some(d) = header {
        use image::ImageDecoder;
        let (w, h) = d.dimensions();
        out.push(("Dimensions", format!("{w} x {h}")));
        out.push(("Bit depth", d.color_type().bits_per_pixel().to_string()));
    }
    let Ok(file) = std::fs::File::open(path) else { return out };
    let Ok(exif) = exif::Reader::new().read_from_container(&mut std::io::BufReader::new(file)) else { return out };
    let text = |tag| {
        exif.get_field(tag, exif::In::PRIMARY)
            .map(|f| f.display_value().to_string().trim_matches(['"', ' ']).to_string())
            .filter(|v| !v.is_empty())
    };
    if let Some(v) = text(exif::Tag::Model) {
        out.push(("Camera", v));
    }
    if let Some(v) = text(exif::Tag::DateTimeOriginal) {
        out.push(("Date taken", v));
    }
    if let Some(v) = text(exif::Tag::Artist) {
        out.push(("Author", v));
    }
    if let Some(v) = text(exif::Tag::ImageDescription) {
        out.push(("Comments", v));
    }
    out
}

/// Seconds as Windows shows a length: hours, minutes and seconds, two digits each.
fn clock(secs: f64) -> String {
    let t = if secs.is_finite() && secs > 0.0 { secs.round() as u64 } else { 0 };
    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}

fn movie(path: &Path) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let Ok(mut f) = std::fs::File::open(path) else { return out };
    let Ok(m) = rustdecoder::container::read(&mut f) else { return out };
    let secs = m.duration_secs();
    if secs > 0.0 {
        out.push(("Duration", clock(secs)));
    }
    if let Some(v) = m.video() {
        if v.width > 0 && v.height > 0 {
            // (as shown: a picture turned a quarter is taller than wide)
            let (w, h) = if v.rotation % 180 == 90 { (v.height, v.width) } else { (v.width, v.height) };
            out.push(("Resolution", format!("{w} × {h}")));
        }
        let fps = v.frame_rate();
        if fps > 0.0 {
            out.push(("Frame rate", format!("{} frames/second", (fps * 100.0).round() / 100.0)));
        }
    }
    if let Some(a) = m.audio_tracks().first() {
        if a.sample_rate > 0 {
            out.push(("Sample rate #2", format!("{} kHz", a.sample_rate as f64 / 1000.0)));
        }
        if a.channels > 0 {
            out.push(("Channels #2", a.channels.to_string()));
        }
    }
    out
}

/// The descriptive fields a user may write (Explorer's Details tab: Description).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Editable {
    pub title: String,
    pub subject: String,
    pub tags: String,
    pub comment: String,
    pub authors: String,
}

/// Nothing is written into files' own tags on Linux yet: Properties shows no Description fields.
pub fn editable(_path: &Path) -> Option<Editable> {
    None
}

pub fn set_editable(_path: &Path, _old: &Editable, _new: &Editable) -> anyhow::Result<()> {
    anyhow::bail!("writing a file's description is not on Linux yet")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_reads_back_as_rf_app_reads_it() {
        assert_eq!(clock(83.4), "00:01:23");
        assert_eq!(clock(3725.0), "01:02:05");
        assert_eq!(clock(f64::NAN), "00:00:00");
        assert_eq!(clock(-4.0), "00:00:00");
    }

    #[test]
    fn a_picture_says_its_size_and_depth() {
        let d = std::env::temp_dir().join(format!("rf-props-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.png");
        image::RgbaImage::new(3, 2).save(&p).unwrap();
        let got = media_props(&p);
        assert!(got.contains(&("Dimensions", "3 x 2".to_string())), "{got:?}");
        assert!(got.contains(&("Bit depth", "32".to_string())), "{got:?}");
        // a broken picture and a type nobody reads: nothing, and no panic
        std::fs::write(d.join("bad.jpg"), b"not a jpeg").unwrap();
        assert!(media_props(&d.join("bad.jpg")).is_empty());
        std::fs::write(d.join("bad.mp4"), b"\0\0\0\x08free").unwrap();
        assert!(media_props(&d.join("bad.mp4")).is_empty());
        assert!(media_props(&d.join("notes.txt")).is_empty());
        assert!(media_props(&d.join("missing.png")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The repo's own test clips: a length, a size and the sound come out of the track tables; a clip turned a quarter is taller.
    #[test]
    fn a_clip_says_its_length_size_and_sound() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustdecoder/tests/data");
        let got = media_props(&data.join("h264_aac.mp4"));
        let get = |k: &str| got.iter().find(|(l, _)| *l == k).map(|(_, v)| v.clone());
        assert!(get("Duration").is_some_and(|d| d.len() == 8 && d.matches(':').count() == 2), "{got:?}");
        assert!(get("Resolution").is_some(), "{got:?}");
        assert!(get("Frame rate").is_some(), "{got:?}");
        assert!(get("Sample rate #2").is_some() && get("Channels #2").is_some(), "{got:?}");
        let turned = media_props(&data.join("hevc10_rot.mov"));
        let size = turned.iter().find(|(l, _)| *l == "Resolution").map(|(_, v)| v.clone()).expect("a size");
        let (w, h) = size.split_once(" × ").map(|(w, h)| (w.parse::<u32>().unwrap(), h.parse::<u32>().unwrap())).unwrap();
        assert!(h > w, "turned a quarter: {size}");
    }

    #[test]
    fn a_photo_with_exif_still_says_its_size() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rf-win/tests/data/look");
        let got = media_props(&data.join("rot6.jpg"));
        assert!(got.iter().any(|(l, _)| *l == "Dimensions"), "{got:?}");
    }

    #[test]
    fn nothing_is_editable_yet() {
        assert_eq!(editable(Path::new("/tmp/a.jpg")), None);
        assert!(set_editable(Path::new("/tmp/a.jpg"), &Editable::default(), &Editable::default()).is_err());
    }
}
