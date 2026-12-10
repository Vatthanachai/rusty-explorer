//! The playback clock: with sound, the number of samples that have left the speaker; without, the wall clock.

use std::time::Instant;

use crate::audio_out::AudioSink;

/// The clock's value at a moment (seconds).
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    secs: f64,
}

impl Clock {
    /// How long the audio output has played up to that moment.
    pub fn audio<S: AudioSink + ?Sized>(sink: &S) -> Clock {
        Clock { secs: sink.played_frames() as f64 / sink.sample_rate().max(1) as f64 }
    }

    /// The wall-clock time since `since`.
    pub fn wall(since: Instant) -> Clock {
        Clock { secs: since.elapsed().as_secs_f64() }
    }

    pub fn now(&self) -> f64 {
        self.secs
    }
}
