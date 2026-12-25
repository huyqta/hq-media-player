//! What is kept on disk about the user's music. For now that is the cache of
//! waveforms; scanning and the database arrive with a later milestone. Every
//! function touches the disk, so none may be called from the UI thread.

mod waveform_cache;

pub use waveform_cache::{Error, WaveformCache};
