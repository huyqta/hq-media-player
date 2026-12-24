//! Where rendered audio goes: the sound card, or a fake that tests pull from.

mod device;
mod fake;

pub use device::CpalOutput;
pub use fake::{FakeHandle, FakeOutput};

use std::sync::Arc;

use crate::Error;
use crate::renderer::Renderer;
use crate::shared::StreamState;

/// A destination for audio. Used only from the engine thread.
pub trait AudioOutput {
    /// Looks up the current default device and returns its sample rate.
    ///
    /// # Errors
    /// Fails when there is no usable output device.
    fn sample_rate(&mut self) -> Result<u32, Error>;

    /// Starts a stream that calls `renderer` at the rate last returned by
    /// [`AudioOutput::sample_rate`]. Dropping the result stops the stream.
    ///
    /// # Errors
    /// Fails when the device refuses the stream.
    fn start(
        &mut self,
        renderer: Renderer,
        state: Arc<StreamState>,
    ) -> Result<Box<dyn OutputStream>, Error>;
}

/// A running stream; dropping it releases the device.
pub trait OutputStream {}
