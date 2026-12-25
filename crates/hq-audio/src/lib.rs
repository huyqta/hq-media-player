//! Audio engine: decoding and resampling to the output format, the engine
//! thread, the audio callback and offline rendering. Apart from the handles,
//! everything here may block and must stay off the UI thread.

pub mod decode;
pub mod engine;
pub mod error;
pub mod output;
pub mod render;
pub mod renderer;
pub mod resample;
pub mod shared;
pub mod stream;
pub mod wav;
pub mod waveform;

pub use engine::{AudioEngine, EngineCore, EngineShared};
pub use error::Error;
pub use stream::TrackStream;
