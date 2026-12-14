//! Changed video and audio files: opening one, reading its first frame and a little of its sound
//! must give an error, never a panic. The preview opens a file in a GPUI background task, where a
//! panic ends the whole program (see the note at `panic` in the workspace's Cargo.toml).

use std::path::PathBuf;

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

/// The same fixed-seed generator as the other fuzz tests here: a failure repeats exactly.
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
fn fuzz_a_changed_media_file_opens_without_a_panic() {
    let dir = std::env::temp_dir().join(format!("rf-player-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut panics = Vec::new();
    for (k, name) in ["h264.mp4", "hevc.mkv", "png.mov", "prores.mov", "silent.mp3"].into_iter().enumerate() {
        let src = std::fs::read(data(name)).unwrap();
        let ext = name.rsplit('.').next().unwrap();
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (k as u64 + 1));
        for case in 0..300 {
            let bytes = mutate(&mut rng, &src);
            let path = dir.join(format!("case.{ext}"));
            std::fs::write(&path, &bytes).unwrap();
            let r = std::panic::catch_unwind(|| {
                if let Ok(m) = rf_player::open(&path) {
                    let _ = m.frame_at(0.5);
                    let _ = m.audio(0, 4800, 48000);
                }
            });
            if let Err(e) = r {
                let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                std::fs::write(dir.join(format!("panic-{name}-{case}")), &bytes).unwrap();
                panics.push(format!("{name} case {case}: {msg}"));
            }
        }
    }
    assert!(panics.is_empty(), "{} panics:\n{}", panics.len(), panics.join("\n"));
    let _ = std::fs::remove_dir_all(&dir);
}
