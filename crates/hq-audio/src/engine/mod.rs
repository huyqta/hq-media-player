//! The playback engine: a thread that decodes into a ring buffer and controls
//! the audio callback. [`AudioEngine`] is the handle other threads use.

mod core;
mod link;

pub use self::core::EngineCore;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, unbounded};
use hq_core::{EngineCommand, EngineError, EngineEvent, PlaybackEngine};

use crate::Error;
use crate::output::AudioOutput;
use crate::shared::AnalysisTap;

/// How long the thread sleeps between rounds while audio is running. The ring
/// holds far more than this.
const BUSY_WAIT: Duration = Duration::from_millis(8);
/// The same while nothing moves, to let the processor rest.
const IDLE_WAIT: Duration = Duration::from_millis(200);

/// Called after events so that the user interface wakes up.
pub type Wake = Box<dyn Fn() + Send>;

/// What the engine shares with its users.
#[derive(Clone, Default)]
pub struct EngineShared {
    /// Position in the audible track, in microseconds.
    position: Arc<AtomicU64>,
    /// The audio being played, for visualisation.
    pub tap: Arc<AnalysisTap>,
}

impl EngineShared {
    /// Position within the audible track.
    #[must_use]
    pub fn position(&self) -> Duration {
        Duration::from_micros(self.position.load(Ordering::Relaxed))
    }

    pub(crate) fn set_position(&self, position: Duration) {
        let micros = u64::try_from(position.as_micros()).unwrap_or(u64::MAX);
        self.position.store(micros, Ordering::Relaxed);
    }
}

/// Handle to the engine thread. Dropping it stops the thread.
pub struct AudioEngine {
    commands: Option<Sender<EngineCommand>>,
    events: Receiver<EngineEvent>,
    shared: EngineShared,
    thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    /// Starts the engine thread. `output` runs on that thread because streams of
    /// some platforms may not move between threads.
    ///
    /// # Errors
    /// Fails when the thread cannot be created.
    pub fn spawn<O, F>(output: F, wake: Wake) -> Result<Self, Error>
    where
        O: AudioOutput + 'static,
        F: FnOnce() -> O + Send + 'static,
    {
        let (commands, command_receiver) = unbounded::<EngineCommand>();
        let (event_sender, events) = unbounded();
        let shared = EngineShared::default();
        let engine_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("audio-engine".into())
            .spawn(move || {
                let output = Box::new(output());
                let mut core = EngineCore::new(output, event_sender, engine_shared, wake);
                loop {
                    let wait = if core.is_busy() { BUSY_WAIT } else { IDLE_WAIT };
                    match command_receiver.recv_timeout(wait) {
                        Ok(command) => {
                            core.handle(command);
                            command_receiver.try_iter().for_each(|c| core.handle(c));
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                    }
                    core.tick();
                }
            })?;
        Ok(Self {
            commands: Some(commands),
            events,
            shared,
            thread: Some(thread),
        })
    }

    /// Position and analysis data shared with the engine thread.
    #[must_use]
    pub fn shared(&self) -> &EngineShared {
        &self.shared
    }
}

impl PlaybackEngine for AudioEngine {
    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
        self.commands
            .as_ref()
            .and_then(|sender| sender.send(command).ok())
            .ok_or(EngineError::Stopped)
    }

    fn try_recv(&self) -> Option<EngineEvent> {
        self.events.try_recv().ok()
    }

    fn position(&self) -> Duration {
        self.shared.position()
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        // Closing the channel ends the loop.
        self.commands = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the audio engine thread panicked");
        }
    }
}
