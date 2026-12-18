//! A pure Rust player for previews: opening and decoding with FilmCraft's decoders, audio output, video drawing.

mod audio_out;
mod clock;
mod convert;
mod player;
// (Windows' own: the PNG codec through WIC, drawing through Direct3D 11 and sound through WASAPI. Without them, on Linux
// (docs/linux-plan.th.md), the rest decodes and keeps time; video drawing and sound output come with that platform's own.)
#[cfg(windows)]
mod png;
#[cfg(windows)]
mod present;
mod source;
mod stream;

pub use audio_out::{AudioSink, NullSink};
#[cfg(windows)]
pub use audio_out::wasapi_sink;
pub use clock::Clock;
pub use convert::to_bgra;
pub use player::{Player, PlayerState};
#[cfg(windows)]
pub use present::{Presenter, render_offscreen};
pub use source::{Frame, Media, Planes, can_open, open};
pub use stream::{HttpReader, head as stream_head, open_stream};
