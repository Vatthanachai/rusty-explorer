//! MP4, MOV and Matroska indexes on changed files, from the clips kept in the repository (the TS, PS
//! and AVI test beside this one makes its clips with ffmpeg, and is skipped where there is none).
//! The preview reads a video's index with `container::read` in a GPUI background task when
//! FilmCraft cannot open the file, and a panic there ends the whole program: an error is fine, a
//! panic is not.

use std::io::Cursor;
use std::path::PathBuf;

/// The same fixed-seed generator as the other fuzz tests of the workspace: a failure repeats exactly.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// One change: a few bytes flipped, a run set to 0xFF (a huge length), a cut, or a copied block.
fn mutate(rng: &mut Rng, src: &[u8]) -> Vec<u8> {
    let mut b = src.to_vec();
    match rng.below(4) {
        0 => {
            for _ in 0..1 + rng.below(8) {
                let i = rng.below(b.len());
                b[i] = rng.next() as u8;
            }
        }
        1 => {
            let i = rng.below(b.len());
            let n = (1 + rng.below(8)).min(b.len() - i);
            b[i..i + n].fill(0xFF);
        }
        2 => b.truncate(rng.below(b.len())),
        _ => {
            let from = rng.below(b.len());
            let n = rng.below(64).min(b.len() - from);
            let to = rng.below(b.len().saturating_sub(n).max(1));
            let block = b[from..from + n].to_vec();
            b[to..to + n].copy_from_slice(&block);
        }
    }
    b
}

#[test]
fn fuzz_a_changed_index_reads_without_a_panic() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let player = here.join("../rf-player/tests/data");
    let clips = [
        here.join("tests/data/h264_aac.mp4"),
        here.join("tests/data/hevc10.mp4"),
        here.join("tests/data/hevc10_rot.mov"),
        player.join("h264.mp4"),
        player.join("hevc.mkv"),
        player.join("prores.mov"),
    ];
    let mut panics = Vec::new();
    for (k, path) in clips.iter().enumerate() {
        let src = std::fs::read(path).unwrap();
        let mut rng = Rng(0x2545_F491_4F6C_DD1D ^ (k as u64 + 1));
        let read = std::sync::atomic::AtomicUsize::new(0);
        for case in 0..3000 {
            let bytes = mutate(&mut rng, &src);
            let r = std::panic::catch_unwind(|| {
                let mut c = Cursor::new(bytes.clone());
                if let Ok(movie) = rustdecoder::container::read(&mut c) {
                    read.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if let Some(t) = movie.video() {
                        let _ = rustdecoder::present::rotated_size(t.width, t.height, t.rotation);
                    }
                    let mut buf = Vec::new();
                    for t in &movie.tracks {
                        for i in (0..t.samples.len()).step_by(3) {
                            let _ = t.read_sample(&mut c, i, &mut buf);
                        }
                    }
                }
            });
            if let Err(e) = r {
                let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                panics.push(format!("{} case {case}: {msg}", path.file_name().unwrap().to_string_lossy()));
            }
        }
        // most changes leave the index readable: the samples behind it are read too
        let read = read.into_inner();
        assert!(read > 1000, "{}: only {read} of 3000 changed files read", path.display());
    }
    assert!(panics.is_empty(), "{} panics:\n{}", panics.len(), panics.join("\n"));
}

/// A sample whose size in the table says 4 GB, in a 25 KB clip: reading it is an error, and the buffer is not first
/// grown to the size the table claims (it was: 4 GB of zeros written, a second per frame).
#[test]
fn a_sample_bigger_than_the_file_is_not_allocated() {
    let mut b = std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rf-player/tests/data/prores.mov")).unwrap();
    // the last entry of the 'stsz' table (its sizes follow the version, the constant size and the count; the samples of a
    // chunk follow each other, so a changed size moves the ones after it)
    let stsz = b.windows(4).position(|w| w == b"stsz").unwrap();
    let count = u32::from_be_bytes(b[stsz + 12..stsz + 16].try_into().unwrap()) as usize;
    let last = stsz + 16 + 4 * (count - 1);
    b[last..last + 4].copy_from_slice(&[0xFF; 4]);
    let mut c = Cursor::new(b);
    let movie = rustdecoder::container::read(&mut c).unwrap();
    let t = movie.video().unwrap();
    assert_eq!(t.samples[count - 1].size, u32::MAX);
    let mut buf = Vec::new();
    assert!(t.read_sample(&mut c, count - 1, &mut buf).is_err());
    assert!(buf.capacity() <= 64 << 20, "{} bytes set aside", buf.capacity());
    // the others are still read whole
    t.read_sample(&mut c, 0, &mut buf).unwrap();
    assert_eq!(buf.len(), t.samples[0].size as usize);
}
