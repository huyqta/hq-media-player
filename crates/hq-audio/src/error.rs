//! Errors of the audio crate.

/// Why audio could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file could not be opened, read or written.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// The container or codec is not one the player decodes.
    #[error("unsupported format: {0}")]
    Unsupported(String),
    /// The content is damaged beyond recovery.
    #[error("damaged file: {0}")]
    Corrupt(String),
    /// The output device is missing or refused the stream.
    #[error("audio output: {0}")]
    Device(String),
    /// The sample rate conversion could not be set up or run.
    #[error("cannot resample: {0}")]
    Resample(String),
}
