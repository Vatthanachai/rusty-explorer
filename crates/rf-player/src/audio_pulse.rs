//! Sound on Linux: the desktop's sound server through its own small library, `libpulse-simple.so.0`. PulseAudio brings it, PipeWire
//! answers it, and the desktops themselves need it (GNOME Shell does), so it is there wherever there is a sound server. It is loaded
//! when a preview wants sound and is not linked: a computer without it still starts the app and plays the picture.
//!
//! The library's calls wait for the server, so a thread of its own makes them ([`run`]). The server says how long what it was given
//! still takes to be heard; the clock the picture follows is counted from that, not from what was handed over, which is up to a tenth
//! of a second ahead of the ear.

use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::audio_out::AudioSink;

/// What the server is given (it converts to what the speakers take).
const RATE: u32 = 48_000;
const CHANNELS: usize = 2;
/// One hand-over: 10 ms.
const CHUNK: usize = RATE as usize / 100;
/// What waits here for the thread: 100 ms.
const QUEUE: usize = RATE as usize / 10;
/// What the server is asked to hold: 80 ms. Less stutters on a busy computer, more makes the volume answer late.
const HELD: usize = RATE as usize * 8 / 100;
/// The clock is moved to the server's word at once when they are this far apart (30 ms), and little by little when nearer: the word
/// wavers by some milliseconds, and the picture would shake with it.
const JUMP: f64 = RATE as f64 * 0.03;

/// Where the thread hands the sound over.
trait Out {
    /// Hands `s` over, waiting for room. False: the server is gone.
    fn write(&mut self, s: &[f32]) -> bool;
    /// How many frames of what was handed over are not heard yet.
    fn unheard(&mut self) -> Option<f64>;
    /// Drops what is not heard yet.
    fn flush(&mut self);
}

/// No sound server: nothing is heard, and time passes as if it were.
struct Silent {
    /// When the last of what was handed over would have been heard.
    end: Instant,
}

impl Out for Silent {
    fn write(&mut self, s: &[f32]) -> bool {
        let now = Instant::now();
        self.end = self.end.max(now) + Duration::from_secs_f64((s.len() / CHANNELS) as f64 / RATE as f64);
        let held = Duration::from_secs_f64(HELD as f64 / RATE as f64);
        std::thread::sleep(self.end.duration_since(now).saturating_sub(held));
        true
    }
    fn unheard(&mut self) -> Option<f64> {
        Some(self.end.saturating_duration_since(Instant::now()).as_secs_f64() * RATE as f64)
    }
    fn flush(&mut self) {
        self.end = Instant::now();
    }
}

struct State {
    /// Taken from the player, not handed over yet.
    queue: VecDeque<f32>,
    /// Handed over and maybe not heard yet; its last frame is number `handed`.
    sent: VecDeque<f32>,
    handed: u64,
    /// What is heard at `since` (it may lie before `floor`: the server has not begun yet). `None`: the clock stands.
    since: Option<(f64, Instant)>,
    /// The clock never goes back below this.
    floor: u64,
    volume: f32,
    paused: bool,
    /// The server is to drop what it holds before anything else.
    cut: bool,
    stop: bool,
}

impl State {
    fn heard(&self) -> u64 {
        let at = self.since.map_or(0.0, |(at, t)| at + t.elapsed().as_secs_f64() * RATE as f64);
        (at.max(0.0) as u64).min(self.handed).max(self.floor)
    }

    /// The clock stands where it is, and the server is told to drop what is not heard yet. Gives that back.
    fn halt(&mut self) -> Vec<f32> {
        let heard = self.heard();
        let rest = ((self.handed - heard) as usize * CHANNELS).min(self.sent.len());
        let unheard = self.sent.split_off(self.sent.len() - rest).into();
        self.sent.clear();
        (self.handed, self.floor, self.since) = (heard, heard, None);
        self.cut = true;
        unheard
    }

    /// The server says that `unheard` frames are still to come.
    fn told(&mut self, unheard: f64) {
        let real = self.handed as f64 - unheard.max(0.0);
        self.floor = self.heard();
        let now = Instant::now();
        let at = match self.since {
            Some((at, t)) => {
                let at = at + (now - t).as_secs_f64() * RATE as f64;
                if (real - at).abs() > JUMP { real } else { at + (real - at) * 0.1 }
            }
            None => real,
        };
        self.since = Some((at, now));
        let keep = (self.handed - self.floor) as usize * CHANNELS;
        let old = self.sent.len().saturating_sub(keep);
        self.sent.drain(..old);
    }
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

struct Pulse(Arc<Shared>);

/// Sound through the desktop's sound server. Returns at once: the thread looks for the server, and without one (`warn` is told why)
/// the clock runs on in silence.
pub fn pulse_sink(warn: fn(&str)) -> Box<dyn AudioSink> {
    sink_to(move || match Server::open() {
        Ok(s) => Box::new(s),
        Err(e) => {
            warn(&e);
            Box::new(Silent { end: Instant::now() })
        }
    })
}

fn sink_to(open: impl FnOnce() -> Box<dyn Out> + Send + 'static) -> Box<dyn AudioSink> {
    let state = State {
        queue: VecDeque::new(),
        sent: VecDeque::new(),
        handed: 0,
        since: None,
        floor: 0,
        volume: 1.0,
        paused: false,
        cut: false,
        stop: false,
    };
    let shared = Arc::new(Shared { state: Mutex::new(state), wake: Condvar::new() });
    let s = shared.clone();
    std::thread::spawn(move || run(&s, open()));
    Box::new(Pulse(shared))
}

fn run(shared: &Shared, mut out: Box<dyn Out>) {
    let mut s = shared.lock();
    while !s.stop {
        if s.cut {
            s.cut = false;
            drop(s);
            out.flush();
            s = shared.lock();
            continue;
        }
        if s.paused || s.queue.is_empty() {
            s = shared.wake.wait(s).unwrap_or_else(|e| e.into_inner());
            continue;
        }
        if s.heard() == s.handed {
            // everything was heard: the clock stands until the server says when the next is
            (s.floor, s.since) = (s.handed, None);
        }
        let n = s.queue.len().min(CHUNK * CHANNELS);
        let chunk: Vec<f32> = s.queue.drain(..n).collect();
        s.sent.extend(&chunk);
        s.handed += (n / CHANNELS) as u64;
        let volume = s.volume;
        drop(s);
        let loud: Vec<f32> = chunk.iter().map(|x| x * volume).collect();
        if !out.write(&loud) {
            // the server ended: the picture goes on without sound
            out = Box::new(Silent { end: Instant::now() });
            out.write(&loud);
        }
        let unheard = out.unheard();
        s = shared.lock();
        // (stopped or moved meanwhile: the word is about sound that is no longer counted)
        if !s.cut && let Some(u) = unheard {
            s.told(u);
        }
    }
}

impl AudioSink for Pulse {
    fn sample_rate(&self) -> u32 {
        RATE
    }
    fn channels(&self) -> u16 {
        CHANNELS as u16
    }
    fn write(&mut self, interleaved: &[f32]) -> usize {
        let mut s = self.0.lock();
        let n = (interleaved.len() / CHANNELS).min(QUEUE.saturating_sub(s.queue.len() / CHANNELS));
        s.queue.extend(&interleaved[..n * CHANNELS]);
        self.0.wake.notify_one();
        n
    }
    fn played_frames(&self) -> u64 {
        self.0.lock().heard()
    }
    fn pause(&mut self, on: bool) {
        let mut s = self.0.lock();
        if on && !s.paused {
            // what the server had and nobody heard is played when it goes on
            for x in s.halt().into_iter().rev() {
                s.queue.push_front(x);
            }
        }
        s.paused = on;
        self.0.wake.notify_one();
    }
    fn set_volume(&mut self, v: f32) {
        self.0.lock().volume = v.clamp(0.0, 1.0);
    }
    fn flush(&mut self) {
        let mut s = self.0.lock();
        s.halt();
        s.queue.clear();
        self.0.wake.notify_one();
    }
}

impl Drop for Pulse {
    fn drop(&mut self) {
        // (not waited for: the thread may be in a call to the server)
        self.0.lock().stop = true;
        self.0.wake.notify_one();
    }
}

// (in the C library, which std already links)
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
}
const RTLD_NOW: c_int = 2;

/// `pa_sample_spec`
#[repr(C)]
struct Spec {
    format: c_int,
    rate: u32,
    channels: u8,
}

/// `pa_buffer_attr`, in bytes; `u32::MAX` leaves a value to the server.
#[repr(C)]
struct Buffer {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

const PLAYBACK: c_int = 1;
/// `PA_SAMPLE_FLOAT32LE` and `BE`: this computer's own order.
const FLOAT32: c_int = if cfg!(target_endian = "little") { 5 } else { 6 };

type New = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    c_int,
    *const c_char,
    *const c_char,
    *const Spec,
    *const c_void,
    *const Buffer,
    *mut c_int,
) -> *mut c_void;
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
type Latency = unsafe extern "C" fn(*mut c_void, *mut c_int) -> u64;
type Flush = unsafe extern "C" fn(*mut c_void, *mut c_int) -> c_int;
type Free = unsafe extern "C" fn(*mut c_void);

/// A stream of the sound server (`pa_simple`); made, used and freed by one thread.
struct Server {
    stream: *mut c_void,
    write: Write,
    latency: Latency,
    flush: Flush,
    free: Free,
}

impl Server {
    fn open() -> Result<Server, String> {
        unsafe {
            // (never closed: the library keeps things of its own per thread)
            let lib = dlopen(c"libpulse-simple.so.0".as_ptr(), RTLD_NOW);
            if lib.is_null() {
                return Err("no sound: libpulse-simple.so.0 is not on this computer".into());
            }
            let find = |name: &CStr| {
                let f = dlsym(lib, name.as_ptr());
                if f.is_null() { Err(format!("no sound: libpulse-simple.so.0 has no {}", name.to_string_lossy())) } else { Ok(f) }
            };
            let new = std::mem::transmute::<*mut c_void, New>(find(c"pa_simple_new")?);
            let write = std::mem::transmute::<*mut c_void, Write>(find(c"pa_simple_write")?);
            let latency = std::mem::transmute::<*mut c_void, Latency>(find(c"pa_simple_get_latency")?);
            let flush = std::mem::transmute::<*mut c_void, Flush>(find(c"pa_simple_flush")?);
            let free = std::mem::transmute::<*mut c_void, Free>(find(c"pa_simple_free")?);
            let bytes = |frames: usize| (frames * CHANNELS * size_of::<f32>()) as u32;
            let spec = Spec { format: FLOAT32, rate: RATE, channels: CHANNELS as u8 };
            // (prebuf: it begins with the first 10 ms, so that the last piece of a file, shorter than the buffer, is played too)
            let buffer = Buffer { maxlength: u32::MAX, tlength: bytes(HELD), prebuf: bytes(CHUNK), minreq: u32::MAX, fragsize: u32::MAX };
            let mut error = 0;
            let null = std::ptr::null();
            let stream =
                new(null, c"Rusty Explorer".as_ptr(), PLAYBACK, null, c"Preview".as_ptr(), &spec, std::ptr::null(), &buffer, &mut error);
            if stream.is_null() {
                return Err(format!("no sound: the sound server does not answer (error {error})"));
            }
            Ok(Server { stream, write, latency, flush, free })
        }
    }
}

impl Out for Server {
    fn write(&mut self, s: &[f32]) -> bool {
        unsafe { (self.write)(self.stream, s.as_ptr().cast(), size_of_val(s), std::ptr::null_mut()) >= 0 }
    }
    fn unheard(&mut self) -> Option<f64> {
        let mut error = 0;
        let us = unsafe { (self.latency)(self.stream, &mut error) };
        // (a word past two seconds is not one about this buffer)
        (error == 0 && us < 2_000_000).then(|| us as f64 * RATE as f64 / 1e6)
    }
    fn flush(&mut self) {
        unsafe { (self.flush)(self.stream, std::ptr::null_mut()) };
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        unsafe { (self.free)(self.stream) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hands over to nobody and keeps what it was given; what it is told to drop is taken off again.
    struct Tape {
        silent: Silent,
        heard: Arc<Mutex<Vec<f32>>>,
        fails: bool,
    }

    impl Out for Tape {
        fn write(&mut self, s: &[f32]) -> bool {
            if self.fails {
                return false;
            }
            self.heard.lock().unwrap().extend(s.iter().step_by(CHANNELS));
            self.silent.write(s)
        }
        fn unheard(&mut self) -> Option<f64> {
            self.silent.unheard()
        }
        fn flush(&mut self) {
            let rest = self.silent.unheard().unwrap() as usize;
            let mut h = self.heard.lock().unwrap();
            let keep = h.len().saturating_sub(rest);
            h.truncate(keep);
            self.silent.flush();
        }
    }

    fn tape(fails: bool) -> (Box<dyn AudioSink>, Arc<Mutex<Vec<f32>>>) {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let h = heard.clone();
        (sink_to(move || Box::new(Tape { silent: Silent { end: Instant::now() }, heard: h, fails })), heard)
    }

    /// Numbers its frames, so that a lost or a repeated one shows.
    fn play(sink: &mut dyn AudioSink, next: &mut usize, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            let block: Vec<f32> = (*next..*next + 480).flat_map(|i| [i as f32; CHANNELS]).collect();
            *next += sink.write(&block);
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    #[test]
    fn the_clock_runs_in_real_time_and_stands_while_paused() {
        let (mut s, _) = tape(false);
        let mut next = 0;
        play(&mut *s, &mut next, Duration::from_millis(100));
        let (a, t) = (s.played_frames(), Instant::now());
        play(&mut *s, &mut next, Duration::from_millis(500));
        let (ran, real) = ((s.played_frames() - a) as f64 / RATE as f64, t.elapsed().as_secs_f64());
        assert!((ran - real).abs() < 0.06, "{ran} s heard in {real} s");
        s.pause(true);
        let a = s.played_frames();
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(s.played_frames(), a);
    }

    #[test]
    fn a_pause_loses_and_repeats_next_to_nothing() {
        let (mut s, heard) = tape(false);
        let mut next = 0;
        for _ in 0..3 {
            play(&mut *s, &mut next, Duration::from_millis(150));
            s.pause(true);
            std::thread::sleep(Duration::from_millis(60));
            s.pause(false);
        }
        play(&mut *s, &mut next, Duration::from_millis(150));
        let heard = heard.lock().unwrap();
        assert!(heard.len() > RATE as usize / 3, "{}", heard.len());
        // (the steps are the pauses; 10 ms is one hand-over)
        for w in heard.windows(2).filter(|w| w[1] != w[0] + 1.0) {
            assert!((w[1] - w[0]).abs() < RATE as f32 * 0.03, "{} then {}", w[0], w[1]);
        }
    }

    #[test]
    fn a_jump_drops_what_waits_and_the_count_goes_on() {
        let (mut s, heard) = tape(false);
        let mut next = 0;
        play(&mut *s, &mut next, Duration::from_millis(200));
        let before = s.played_frames();
        s.flush();
        let at = s.played_frames();
        assert!(at >= before && at < before + RATE as u64 / 20, "{before} then {at}");
        let mut next = 1_000_000;
        play(&mut *s, &mut next, Duration::from_millis(200));
        assert!(s.played_frames() > at);
        assert!(heard.lock().unwrap().contains(&1_000_000.0));
    }

    #[test]
    fn the_last_piece_is_counted_to_its_end() {
        let (mut s, _) = tape(false);
        assert_eq!(s.write(&[0.0; 1000 * CHANNELS]), 1000);
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(s.played_frames(), 1000);
    }

    #[test]
    fn a_server_that_ends_leaves_the_clock_running() {
        let (mut s, _) = tape(true);
        play(&mut *s, &mut 0, Duration::from_millis(300));
        assert!(s.played_frames() > RATE as u64 / 8, "{}", s.played_frames());
    }

    /// Manual, needs a sound server: plays a click each second for ten seconds at a low volume, with a pause after the fifth, and
    /// prints the time (seconds since 1970) at which the clock says that each is heard, to be compared with a recording.
    /// `cargo test -p rf-player --lib audio_pulse -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn clicks_and_when_they_are_heard() {
        let mut s = pulse_sink(|e| panic!("{e}"));
        let (mut next, mut seen) = (0usize, 0u64);
        while seen < 10 {
            let block: Vec<f32> = (next..next + 480).flat_map(|i| [if i % 48_000 < 240 && i >= 48_000 { 0.5 } else { 0.0 }; CHANNELS]).collect();
            next += s.write(&block);
            if s.played_frames() >= (seen + 1) * 48_000 {
                seen += 1;
                println!("click {:.3}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64());
                if seen == 5 {
                    std::thread::sleep(Duration::from_millis(300));
                    s.pause(true);
                    std::thread::sleep(Duration::from_millis(700));
                    s.pause(false);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
