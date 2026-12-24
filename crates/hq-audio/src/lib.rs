//! Audio engine: decoding and resampling to the output format, and offline
//! rendering. Everything here may block and must stay off the UI thread.

pub mod decode;
pub mod error;
pub mod render;
pub mod resample;
pub mod stream;
pub mod wav;

pub use error::Error;
pub use stream::TrackStream;
