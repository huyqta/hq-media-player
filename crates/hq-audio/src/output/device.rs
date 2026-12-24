//! The sound card, through cpal.

use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};

use super::{AudioOutput, OutputStream};
use crate::Error;
use crate::renderer::Renderer;
use crate::shared::StreamState;

/// Stereo frames rendered before converting to the device format.
const SCRATCH_FRAMES: usize = 1024;

/// The default output device of the system.
#[derive(Default)]
pub struct CpalOutput {
    selected: Option<(cpal::Device, cpal::SupportedStreamConfig)>,
}

struct CpalStream {
    // Held only to keep the stream alive.
    _stream: cpal::Stream,
}

impl OutputStream for CpalStream {}

fn device_error(error: impl std::fmt::Display) -> Error {
    Error::Device(error.to_string())
}

impl AudioOutput for CpalOutput {
    fn sample_rate(&mut self) -> Result<u32, Error> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| Error::Device("no output device".into()))?;
        let config = device.default_output_config().map_err(device_error)?;
        let rate = config.sample_rate();
        self.selected = Some((device, config));
        Ok(rate)
    }

    fn start(
        &mut self,
        renderer: Renderer,
        state: Arc<StreamState>,
    ) -> Result<Box<dyn OutputStream>, Error> {
        let (device, supported) = self
            .selected
            .as_ref()
            .ok_or_else(|| Error::Device("no device selected".into()))?;
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(device, config, renderer, state),
            SampleFormat::F64 => build::<f64>(device, config, renderer, state),
            SampleFormat::I16 => build::<i16>(device, config, renderer, state),
            SampleFormat::I24 => build::<cpal::I24>(device, config, renderer, state),
            SampleFormat::I32 => build::<i32>(device, config, renderer, state),
            SampleFormat::U16 => build::<u16>(device, config, renderer, state),
            other => Err(Error::Device(format!("unsupported sample format {other}"))),
        }?;
        stream.play().map_err(device_error)?;
        Ok(Box::new(CpalStream { _stream: stream }))
    }
}

fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut renderer: Renderer,
    state: Arc<StreamState>,
) -> Result<cpal::Stream, Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels).max(1);
    let mut scratch = vec![0.0f32; SCRATCH_FRAMES * 2];
    let data = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        // Realtime region: `scratch` was allocated before the stream started.
        for part in out.chunks_mut(SCRATCH_FRAMES * channels) {
            let stereo = &mut scratch[..part.len() / channels * 2];
            renderer.render(stereo);
            write_frames(part, channels, stereo);
        }
    };
    let errors = move |error: cpal::Error| match error.kind() {
        ErrorKind::RealtimeDenied | ErrorKind::Xrun => {
            tracing::debug!(%error, "output stream notice");
        }
        // Includes a change of the default device. macOS would carry on through
        // the new one, such as the speakers after headphones were unplugged,
        // so pause and let the user decide.
        _ => {
            // A broken device repeats its error until the stream is dropped.
            if state.set_device_lost() {
                tracing::warn!(%error, "output device changed or failed");
            }
        }
    };
    device
        .build_output_stream(config, data, errors, None)
        .map_err(device_error)
}

/// Spreads stereo frames over the channels of the device: mono gets the average,
/// extra channels stay silent.
fn write_frames<T>(out: &mut [T], channels: usize, stereo: &[f32])
where
    T: SizedSample + FromSample<f32>,
{
    for (frame, source) in out.chunks_mut(channels).zip(stereo.as_chunks::<2>().0) {
        if let [mono] = frame {
            *mono = T::from_sample((source[0] + source[1]) * 0.5);
            continue;
        }
        for (index, sample) in frame.iter_mut().enumerate() {
            let value = source.get(index).copied().unwrap_or(0.0);
            *sample = T::from_sample(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_maps_onto_any_channel_count() {
        let stereo = [0.5, -0.25];
        let mut mono = [0.0f32];
        write_frames(&mut mono, 1, &stereo);
        assert_eq!(mono, [0.125]);
        let mut surround = [1.0f32; 4];
        write_frames(&mut surround, 4, &stereo);
        assert_eq!(surround, [0.5, -0.25, 0.0, 0.0]);
    }
}
