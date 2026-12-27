//! rf-win's `convert_video`: a video turned into another video, a GIF, its sound or one of its frames. Windows does it with its Media
//! Foundation; here the `ffmpeg` program does, when it is installed (the app carries no codecs of its own). [`run`] is called by the
//! app's helper process, as on Windows, and fills a file the caller made.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, Once, OnceLock};

use anyhow::{Context, Result, bail, ensure};
use rf_convert::video::{self, VideoJob, VideoTarget};

/// How a conversion reports how far it is.
pub trait Reporter {
    /// How far the work is (0 to 1). `false` asks the work to stop.
    fn progress(&mut self, done: f64) -> bool;
    /// Something that did not stop the work but the user should know.
    fn note(&mut self, _what: &str) {}
}

/// The stop of a conversion the caller asked for.
#[derive(Debug)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("stopped")
    }
}

impl std::error::Error for Stopped {}

fn program(name: &str) -> Option<PathBuf> {
    crate::shell::find_program(name.as_ref())
}

/// Whether the programs that do the work are installed. Looks through `PATH`.
pub fn available() -> bool {
    program("ffmpeg").is_some() && program("ffprobe").is_some()
}

/// What this computer's ffmpeg can write. Distributions build it without some (Fedora's has no x264).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Codecs {
    h264: Option<&'static str>,
    hevc: Option<&'static str>,
    mp3: Option<&'static str>,
}

/// Reads `ffmpeg -encoders`: ` V....D libx264  the name…`. The encoders that need no graphics card, the best first. Pure.
fn codecs_in(text: &str) -> Codecs {
    let has = |name: &&'static str| text.lines().any(|l| l.split_whitespace().nth(1) == Some(*name));
    Codecs { h264: ["libx264", "libopenh264"].into_iter().find(has), hevc: ["libx265"].into_iter().find(has), mp3: ["libmp3lame", "libshine"].into_iter().find(has) }
}

fn codecs() -> Codecs {
    static ANSWER: OnceLock<Codecs> = OnceLock::new();
    if let Some(a) = ANSWER.get() {
        return *a;
    }
    let said = program("ffmpeg").and_then(|p| Command::new(p).args(["-hide_banner", "-encoders"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok());
    // (not kept when there is no ffmpeg: it may be installed while the app runs)
    said.map_or_else(Codecs::default, |o| *ANSWER.get_or_init(|| codecs_in(&String::from_utf8_lossy(&o.stdout))))
}

/// The encoders not every computer has. Asks ffmpeg: not on the interface thread.
pub fn encoders() -> rf_convert::Encoders {
    let c = codecs();
    rf_convert::Encoders { hevc: c.hevc.is_some(), mp3: c.mp3.is_some() }
}

/// [`encoders`] without waiting: none until the first call's thread has the answer, as on Windows.
pub fn encoders_cached() -> rf_convert::Encoders {
    static KNOWN: Mutex<Option<rf_convert::Encoders>> = Mutex::new(None);
    static ASKED: Once = Once::new();
    ASKED.call_once(|| {
        let _ = std::thread::Builder::new().name("rf-encoder-probe".into()).spawn(|| {
            let e = encoders();
            *KNOWN.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
        });
    });
    KNOWN.lock().unwrap_or_else(|p| p.into_inner()).unwrap_or_default()
}

/// What `ffprobe` says of a video.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Facts {
    /// The picture as it is shown: upright and with square pixels. `None` without a picture.
    size: Option<(u32, u32)>,
    fps: f64,
    /// 0 when not known.
    secs: f64,
    sound: bool,
}

/// What a source may be: the containers of the files the converter takes, on this computer's disk. A list that names other files or
/// addresses (HLS, a concat script) can be dressed up as a video, and is refused.
const ONLY: [&str; 4] = ["-protocol_whitelist", "file", "-format_whitelist", "mov,matroska,webm,avi,asf,mpeg,mpegts,mpegvideo,mxf,wtv"];

/// A path as ffmpeg takes it without looking for an option or a protocol in its name.
fn file(p: &Path) -> OsString {
    let mut s = OsString::from("file:");
    s.push(p);
    s
}

fn probe(source: &Path) -> Result<Facts> {
    let exe = program("ffprobe").context("ffprobe is not installed (it comes with ffmpeg)")?;
    let mut c = Command::new(exe);
    c.args(["-v", "error"]).args(ONLY).args(["-show_entries", "stream=codec_type,width,height,avg_frame_rate,r_frame_rate,sample_aspect_ratio:stream_disposition=attached_pic:stream_side_data=rotation:format=duration", "-of", "json"]);
    let out = c.arg(file(source)).stdin(Stdio::null()).output()?;
    ensure!(out.status.success(), "{}", last_line(&String::from_utf8_lossy(&out.stderr)));
    facts_in(&out.stdout)
}

fn facts_in(json: &[u8]) -> Result<Facts> {
    let v: serde_json::Value = serde_json::from_slice(json).context("ffprobe's answer cannot be read")?;
    let ratio = |v: &serde_json::Value, sep: char| {
        let (a, b) = v.as_str()?.split_once(sep)?;
        let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
        (a > 0. && b > 0.).then(|| a / b).filter(|r| r.is_finite() && *r > 0.)
    };
    let none = Vec::new();
    let streams = v["streams"].as_array().unwrap_or(&none);
    let picture = streams.iter().find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1);
    let side = |s: &serde_json::Value, key: &str| s[key].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| (1..=32_768).contains(n));
    let size = picture.and_then(|s| {
        let (w, h) = (side(s, "width")?, side(s, "height")?);
        // (a pixel wider than high makes the picture wider)
        let w = ratio(&s["sample_aspect_ratio"], ':').filter(|r| (1.0..4.0).contains(r)).map_or(w, |r| (w as f64 * r).round() as u32);
        let turned = s["side_data_list"].as_array().into_iter().flatten().filter_map(|d| d["rotation"].as_f64()).any(|r| (r.abs() % 180. - 90.).abs() < 1.);
        Some(if turned { (h, w) } else { (w, h) })
    });
    let fps = picture.and_then(|s| ratio(&s["avg_frame_rate"], '/').or_else(|| ratio(&s["r_frame_rate"], '/'))).unwrap_or(30.);
    let secs = v["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).filter(|d| d.is_finite() && *d > 0.).unwrap_or(0.);
    Ok(Facts { size, fps, secs, sound: streams.iter().any(|s| s["codec_type"] == "audio") })
}

/// The runs of ffmpeg to try for `job`, one after the other until one writes something: what comes before the source, and what comes
/// after it. Pure.
fn plans(job: &VideoJob, facts: &Facts, have: Codecs) -> Result<Vec<(Vec<String>, Vec<String>)>> {
    let o = &job.options;
    let words = |s: &str| s.split(' ').map(str::to_string).collect::<Vec<_>>();
    let size = || facts.size.context("the video has no pictures");
    if job.target.is_audio() {
        ensure!(facts.sound, "the video has no sound");
    }
    let sound = |bytes: u32| format!("-ac 2 -b:a {}", bytes as u64 * 8);
    let one = |after: String| Ok(vec![(Vec::new(), words(&after))]);
    match job.target {
        VideoTarget::Mp4H264 | VideoTarget::Mp4Hevc => {
            let hevc = job.target == VideoTarget::Mp4Hevc;
            let codec = if hevc { have.hevc } else { have.h264 }.with_context(|| format!("this computer's ffmpeg cannot write {}", if hevc { "HEVC" } else { "H.264" }))?;
            let (w, h) = size()?;
            let (w, h) = video::fit_short_side(w, h, o.short_side);
            let bits = video::video_bitrate(w, h, facts.fps, o.quality, hevc);
            // (`hvc1`: the mark Apple's players look for)
            let tag = if hevc { " -tag:v hvc1" } else { "" };
            one(format!(
                "-map 0:V:0 -map 0:a:0? -vf scale={w}:{h},setsar=1,format=yuv420p -c:v {codec} -b:v {bits}{tag} -c:a aac {} -movflags +faststart -f mp4",
                sound(video::aac_bytes_per_sec(o.quality))
            ))
        }
        VideoTarget::M4a => one(format!("-map 0:a:0 -c:a aac {} -movflags +faststart -f ipod", sound(video::aac_bytes_per_sec(o.quality)))),
        VideoTarget::Mp3 => {
            let codec = have.mp3.context("this computer's ffmpeg cannot write MP3")?;
            one(format!("-map 0:a:0 -c:a {codec} {} -f mp3", sound(video::mp3_bytes_per_sec(o.quality))))
        }
        VideoTarget::Wav => one("-map 0:a:0 -c:a pcm_s16le -f wav".into()),
        VideoTarget::Gif => {
            let (w, h) = size()?;
            let (w, h) = video::fit_long_side(w, h, o.gif_side);
            // (colours of its own for each picture: one table for them all would keep every picture in memory until the last)
            let fps = video::gif_fps(o.fps, facts.secs);
            one(format!("-map 0:V:0 -vf fps={fps:.4},scale={w}:{h}:flags=lanczos,split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse=new=1 -f gif"))
        }
        VideoTarget::FramePng | VideoTarget::FrameJpeg => {
            let (w, h) = size()?;
            let (w, h) = match o.short_side {
                Some(l) if l >= 2 && l < w.min(h) => video::fit_short_side(w, h, o.short_side),
                _ => (w, h),
            };
            let codec = if job.target == VideoTarget::FramePng {
                "png".to_string()
            } else {
                // (ffmpeg's scale goes from 2, the best, to 31)
                format!("mjpeg -pix_fmt yuvj420p -q:v {}", match o.quality.jpeg_quality() { 0..=79 => 6, 80..=94 => 3, _ => 2 })
            };
            let after = |stop: &str| words(&format!("-map 0:V:0 -vf scale={w}:{h},setsar=1{stop} -c:v {codec} -update 1 -f image2"));
            let at = if o.at_secs.is_finite() { o.at_secs.max(0.) } else { 0. };
            // (a time past the end gives the last picture, which is found by reading the last seconds: the whole of a short one)
            Ok(vec![(words(&format!("-ss {at:.3}")), after(" -frames:v 1")), (words("-sseof -3"), after("")), (Vec::new(), after(""))])
        }
    }
}

/// Does `job`: reads `job.source`, writes `job.dest` (an existing, empty file made by the caller). On an error the caller removes the
/// file. [`Stopped`] (downcast it) is the end the reporter asked for.
pub fn run(job: &VideoJob, rep: &mut dyn Reporter) -> Result<()> {
    ensure!(job.source != job.dest, "a video cannot be converted onto itself");
    let exe = program("ffmpeg").context("ffmpeg is not installed")?;
    let facts = probe(&job.source)?;
    let mut last = Ok(());
    for (before, after) in plans(job, &facts, codecs())? {
        let mut c = Command::new(&exe);
        c.args(["-hide_banner", "-nostdin", "-nostats", "-loglevel", "error", "-progress", "pipe:1", "-y"]).args(ONLY).args(before);
        // (the metadata of a camera, the place it was filmed at among it, is not taken along, as on Windows)
        c.arg("-i").arg(file(&job.source)).args(after).args(["-map_metadata", "-1"]).arg(file(&job.dest));
        last = follow(c, facts.secs, rep);
        match &last {
            Err(e) if e.is::<Stopped>() => return last,
            Ok(()) if std::fs::metadata(&job.dest).is_ok_and(|m| m.len() > 0) => return Ok(()),
            _ => {}
        }
    }
    last?;
    bail!("ffmpeg wrote nothing")
}

/// Runs ffmpeg to its end and tells how far it is.
fn follow(mut c: Command, secs: f64, rep: &mut dyn Reporter) -> Result<()> {
    use std::os::unix::process::CommandExt;
    // A stop ends the helper this runs in, and ffmpeg has to go with it: it would write on into a file that is gone.
    // SAFETY: one system call and nothing else happens between fork and exec.
    unsafe {
        c.pre_exec(|| Ok(rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::KILL))?));
    }
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else { bail!("no pipes to ffmpeg") };
    // (read beside the progress, or a full pipe would hold ffmpeg; a broken file can say the same line without end)
    let errors = std::thread::spawn(move || {
        let mut tail = String::new();
        let mut lines = BufReader::new(err);
        let mut line = Vec::new();
        while let Ok(1..) = (&mut lines).take(4096).read_until(b'\n', &mut line) {
            if !line.trim_ascii().is_empty() {
                tail = String::from_utf8_lossy(&line).into_owned();
            }
            line.clear();
        }
        tail
    });
    let mut going = rep.progress(0.);
    for line in BufReader::new(out).lines() {
        let Ok(line) = line else { break };
        if let Some(done) = done_in(&line, secs) {
            going = rep.progress(done);
        }
        if !going {
            break;
        }
    }
    if !going {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Stopped.into());
    }
    let status = child.wait()?;
    let said = errors.join().unwrap_or_default();
    ensure!(status.success(), "ffmpeg: {}", if said.is_empty() { status.to_string() } else { last_line(&said) });
    rep.progress(1.);
    Ok(())
}

/// How far a line of `-progress` says the work is (`out_time_us=1500000`). Of a video whose length is not known, something that only
/// grows: the app ends a helper that is silent for long. Pure.
fn done_in(line: &str, secs: f64) -> Option<f64> {
    let at = line.strip_prefix("out_time_us=")?.trim().parse::<i64>().ok()?.max(0) as f64 / 1e6;
    Some(if secs > 0. { (at / secs).min(0.99) } else { at / (at + 300.) })
}

/// The last thing ffmpeg said, without the address of the part that said it (`[mov @ 0x55d0] …`).
fn last_line(said: &str) -> String {
    let line = said.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("ffmpeg failed");
    let line = line.strip_prefix('[').and_then(|l| l.split_once("] ")).map_or(line, |(_, l)| l);
    line.chars().take(300).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rf_convert::video::VideoOptions;

    const ALL: Codecs = Codecs { h264: Some("libx264"), hevc: Some("libx265"), mp3: Some("libmp3lame") };

    fn job(target: VideoTarget) -> VideoJob {
        VideoJob { source: "/a.mp4".into(), dest: "/b".into(), target, options: VideoOptions::default() }
    }

    #[test]
    fn the_encoders_of_an_ffmpeg() {
        let text = "Encoders:\n V..... = Video\n ------\n V....D libx264rgb           x\n V....D libx264              libx264 H.264\n V..... libopenh264   y\n A....D libshine             z\n";
        assert_eq!(codecs_in(text), Codecs { h264: Some("libx264"), hevc: None, mp3: Some("libshine") });
        assert_eq!(codecs_in("nonsense"), Codecs::default());
    }

    #[test]
    fn what_ffprobe_says() {
        let json = r#"{"streams":[
            {"codec_type":"video","width":600,"height":600,"disposition":{"attached_pic":1}},
            {"codec_type":"audio","disposition":{"attached_pic":0}},
            {"codec_type":"video","width":1920,"height":1080,"sample_aspect_ratio":"1:1","avg_frame_rate":"30000/1001","disposition":{"attached_pic":0},"side_data_list":[{"rotation":-90}]}],
            "format":{"duration":"12.500000"}}"#;
        let f = facts_in(json.as_bytes()).unwrap();
        assert_eq!((f.size, f.secs, f.sound), (Some((1080, 1920)), 12.5, true));
        assert!((f.fps - 29.97).abs() < 0.01);
        let dvd = facts_in(br#"{"streams":[{"codec_type":"video","width":720,"height":480,"sample_aspect_ratio":"32:27","avg_frame_rate":"0/0"}]}"#).unwrap();
        assert_eq!((dvd.size, dvd.fps, dvd.secs, dvd.sound), (Some((853, 480)), 30., 0., false));
        for odd in [r#"{}"#, r#"{"streams":[{"codec_type":"video","width":-1,"height":"x"}],"format":{"duration":"N/A"}}"#, r#"{"streams":[{"codec_type":"video","width":4000000,"height":9}]}"#] {
            assert_eq!(facts_in(odd.as_bytes()).unwrap().size, None, "{odd}");
        }
        assert!(facts_in(b"").is_err());
    }

    #[test]
    fn what_each_target_asks_of_ffmpeg() {
        let facts = Facts { size: Some((1920, 1080)), fps: 30., secs: 10., sound: true };
        let line = |t| plans(&job(t), &facts, ALL).unwrap()[0].1.join(" ");
        assert!(line(VideoTarget::Mp4H264).contains("-c:v libx264 -b:v 4976640 -c:a aac -ac 2 -b:a 128000"));
        assert!(line(VideoTarget::Mp4Hevc).contains("-tag:v hvc1"));
        assert!(line(VideoTarget::Mp3).contains("libmp3lame"));
        assert!(line(VideoTarget::Gif).contains("fps=10.0000,scale=480:270"));
        assert_eq!(plans(&job(VideoTarget::FramePng), &facts, ALL).unwrap().len(), 3, "the asked time, then the last picture");
        for (t, f, c) in [
            (VideoTarget::Mp3, Facts { sound: false, ..facts }, ALL),
            (VideoTarget::Gif, Facts { size: None, ..facts }, ALL),
            (VideoTarget::Mp4H264, facts, Codecs::default()),
            (VideoTarget::Mp3, facts, Codecs::default()),
        ] {
            assert!(plans(&job(t), &f, c).is_err(), "{t:?}");
        }
    }

    #[test]
    fn how_far_it_is() {
        assert_eq!(done_in("out_time_us=5000000", 10.), Some(0.5));
        assert_eq!(done_in("out_time_us=50000000", 10.), Some(0.99));
        assert!(done_in("out_time_us=5000000", 0.) < done_in("out_time_us=6000000", 0.));
        for no in ["out_time_us=N/A", "frame=3", "progress=end", ""] {
            assert_eq!(done_in(no, 10.), None);
        }
        assert_eq!(last_line("a\n[mov @ 0x55] moov atom not found\n\n"), "moov atom not found");
    }

    /// With ffmpeg installed: a video made by it, turned into everything.
    #[test]
    fn a_video_becomes_each_target() {
        if !available() || codecs().h264.is_none() {
            return;
        }
        struct Quiet;
        impl Reporter for Quiet {
            fn progress(&mut self, _: f64) -> bool {
                true
            }
        }
        let d = std::env::temp_dir().join(format!("rf-video-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let source = d.join("-a: 100%d.mp4");
        let made = Command::new("ffmpeg")
            .args("-loglevel error -f lavfi -i testsrc2=size=320x240:rate=10:duration=2 -f lavfi -i sine=440:duration=2 -c:v".split(' '))
            .arg(codecs().h264.unwrap())
            .args(["-pix_fmt", "yuv420p"])
            .arg(file(&source))
            .status();
        assert!(made.unwrap().success());
        for target in VideoTarget::ALL {
            let dest = d.join(format!("100%d {target:?}.{}", target.ext()));
            std::fs::write(&dest, "").unwrap();
            let mut options = VideoOptions::default();
            options.at_secs = 60.;
            run(&VideoJob { source: source.clone(), dest: dest.clone(), target, options }, &mut Quiet).unwrap_or_else(|e| panic!("{target:?}: {e:#}"));
            assert!(std::fs::metadata(&dest).unwrap().len() > 100, "{target:?}");
        }
        // a list of other files, called a video
        std::fs::write(d.join("list.mp4"), "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n/etc/passwd\n#EXT-X-ENDLIST\n").unwrap();
        assert!(probe(&d.join("list.mp4")).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn fuzz_what_ffprobe_and_ffmpeg_say() {
        let said = r#"{"streams":[{"codec_type":"video","width":1440,"height":1080,"avg_frame_rate":"30000/1001","r_frame_rate":"30/1","sample_aspect_ratio":"4:3","disposition":{"attached_pic":0},"side_data_list":[{"rotation":-90}]},{"codec_type":"audio"}],"format":{"duration":"12.5"}}"#;
        crate::fuzz::changed_text(&[said], 5000, |t| {
            if let Ok(f) = facts_in(t.as_bytes()) {
                assert!(f.secs.is_finite() && f.secs >= 0. && f.fps > 0. && f.fps.is_finite(), "{f:?}");
                assert!(f.size.is_none_or(|(w, h)| w > 0 && h > 0), "{f:?}");
            }
        });
        crate::fuzz::changed_text(&["out_time_us=1500000", "[mov @ 0x55d0] ก damaged\n\n", " V....D libx264  H.264"], 3000, |t| {
            assert!(done_in(t, 2.).is_none_or(|d| (0. ..1.).contains(&d)) && done_in(t, 0.).is_none_or(|d| (0. ..=1.).contains(&d)));
            assert!(last_line(t).chars().count() <= 300);
            codecs_in(t);
        });
    }
}
