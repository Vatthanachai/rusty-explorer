//! A pure Rust player for previews: opening and decoding with FilmCraft's decoders, audio output, video drawing.

mod audio_out;
#[cfg(target_os = "linux")]
mod audio_pulse;
mod clock;
mod convert;
mod player;
// (Windows' own: the PNG codec through WIC, drawing through Direct3D 11 and sound through WASAPI. On Linux
// (docs/linux-plan.th.md) sound goes to the desktop's sound server, and the app draws the decoded frames itself.)
#[cfg(windows)]
mod png;
#[cfg(windows)]
mod present;
mod source;
mod stream;

pub use audio_out::{AudioSink, NullSink};
#[cfg(windows)]
pub use audio_out::wasapi_sink;
#[cfg(target_os = "linux")]
pub use audio_pulse::pulse_sink;
pub use clock::Clock;
pub use convert::to_bgra;
pub use player::{Player, PlayerState};
#[cfg(windows)]
pub use present::{Presenter, render_offscreen};
pub use source::{Frame, Media, Planes, can_open, open};
pub use stream::{HttpReader, head as stream_head, open_stream};
