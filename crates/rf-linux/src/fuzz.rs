//! Changed input for the readers of what other programs, disks and servers write (docs/hardening-plan.th.md, item 2). The seed is
//! fixed, so a failure repeats exactly. `RF_FUZZ_TIMES=100` runs a hundred times as many cases by hand.

use std::time::{Duration, Instant};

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

/// What readers trip over: ends of ranges, odd escapes, letters of several bytes, separators where none belong.
const PIECES: [&[u8]; 24] = [
    b"\0", b"\n", b"\r\n", b" ", b"%", b"%2F", b"%00", b"%zz", b"\\", b"\\x", b"\"", b"'", b"/", b"..", b"=", b":", b"[", b"-1", b"4294967296",
    b"99999999999999999999", b"1e309", b"nan", "ก".as_bytes(), b"\xff\xfe",
];

fn change(rng: &mut Rng, b: &mut Vec<u8>) {
    let at = rng.below(b.len());
    let run = |rng: &mut Rng, most: usize| (1 + rng.below(most)).min(b.len() - at);
    match rng.below(7) {
        0 if !b.is_empty() => b[at] = rng.next() as u8,
        1 if !b.is_empty() => b[at] ^= 1 << rng.below(8),
        2 => {
            let n = run(rng, 8);
            b[at..at + n].fill(0xFF);
        }
        3 => b.truncate(at),
        4 => {
            let n = run(rng, 32);
            b.drain(at..at + n);
        }
        5 => {
            let n = run(rng, 64);
            let block = b[at..at + n].to_vec();
            let to = rng.below(b.len() + 1);
            b.splice(to..to, block);
        }
        _ => {
            let piece = PIECES[rng.below(PIECES.len())];
            b.splice(at..at, piece.iter().copied());
        }
    }
}

/// Gives `read` each sample as it is, then `cases` changed ones. It checks what it reads itself; a panic, or a second spent on one
/// input, fails the test with the input.
pub(crate) fn changed(samples: &[&[u8]], cases: usize, read: impl Fn(&[u8])) {
    let times = std::env::var("RF_FUZZ_TIMES").ok().and_then(|t| t.parse::<usize>().ok()).unwrap_or(1);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let try_one = |b: &[u8]| {
        let began = Instant::now();
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(b)));
        let shown = || format!("{:?}", String::from_utf8_lossy(&b[..b.len().min(2000)]));
        assert!(done.is_ok(), "panics on {}", shown());
        if began.elapsed() >= Duration::from_secs(1) {
            // (once more: the first time may have been the computer's doing)
            let again = Instant::now();
            read(b);
            assert!(again.elapsed() < Duration::from_secs(1), "{:?} for {}", again.elapsed(), shown());
        }
    };
    samples.iter().for_each(|s| try_one(s));
    for _ in 0..cases * times {
        let mut b = samples[rng.below(samples.len())].to_vec();
        for _ in 0..1 + rng.below(4) {
            change(&mut rng, &mut b);
        }
        try_one(&b);
    }
}

/// [`changed`] for a reader of text.
pub(crate) fn changed_text(samples: &[&str], cases: usize, read: impl Fn(&str)) {
    let samples: Vec<&[u8]> = samples.iter().map(|s| s.as_bytes()).collect();
    changed(&samples, cases, |b| read(&String::from_utf8_lossy(b)));
}
