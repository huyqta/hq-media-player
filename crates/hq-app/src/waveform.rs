//! The `waveform` thread: delivers the waveform of the newest requested track,
//! from the cache or by reading the file, and gives up on older ones at once.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui;
use hq_audio::waveform::analyze;
use hq_dsp::waveform::Peaks;
use hq_library::WaveformCache;

/// How often a half finished waveform is sent for drawing.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// A waveform, or as much of it as is known.
#[derive(Debug)]
pub struct Waveform {
    pub peaks: Peaks,
    /// Share of the track the peaks cover, from 0 to 1.
    pub covered: f32,
}

struct Request {
    path: PathBuf,
    generation: u64,
    cancel: Arc<AtomicBool>,
}

/// Handle to the thread. Dropping it lets the thread end.
pub struct WaveformWorker {
    requests: Sender<Request>,
    results: Receiver<(u64, Waveform)>,
    generation: u64,
    cancel: Arc<AtomicBool>,
}

impl WaveformWorker {
    /// Starts the thread. `context` is woken when there is something to draw;
    /// without `cache` every track is read again.
    pub fn new(context: egui::Context, cache: Option<WaveformCache>) -> Self {
        let (requests, incoming) = unbounded::<Request>();
        let (sender, results) = unbounded();
        let worker = move || {
            while let Ok(mut request) = incoming.recv() {
                // Only the newest of the waiting requests matters.
                while let Ok(newer) = incoming.try_recv() {
                    request = newer;
                }
                let generation = request.generation;
                run(&request, cache.as_ref(), |waveform| {
                    // Fails only while the application is closing.
                    if sender.send((generation, waveform)).is_ok() {
                        context.request_repaint();
                    }
                });
            }
        };
        if let Err(error) = thread::Builder::new().name("waveform".into()).spawn(worker) {
            tracing::warn!(%error, "waveforms are unavailable");
        }
        Self {
            requests,
            results,
            generation: 0,
            cancel: Arc::default(),
        }
    }

    /// Asks for the waveform of `path` and abandons the previous one.
    pub fn request(&mut self, path: PathBuf) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        self.generation += 1;
        let request = Request {
            path,
            generation: self.generation,
            cancel: Arc::clone(&self.cancel),
        };
        // Fails only if the thread is gone, which was reported.
        let _ = self.requests.send(request);
    }

    /// The newest result for the latest request, if one has arrived.
    pub fn latest(&self) -> Option<Waveform> {
        self.results
            .try_iter()
            .filter(|(generation, _)| *generation == self.generation)
            .map(|(_, waveform)| waveform)
            .last()
    }
}

impl Drop for WaveformWorker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn run(request: &Request, cache: Option<&WaveformCache>, mut send: impl FnMut(Waveform)) {
    let path: &Path = &request.path;
    if let Some(peaks) = cache.and_then(|cache| cache.load(path)) {
        send(Waveform {
            peaks,
            covered: 1.0,
        });
        return;
    }
    let mut sent = Instant::now();
    let result = analyze(path, &request.cancel, |builder, expected| {
        // Without a known length there is nothing to scale a part against.
        let Some(expected) = expected.filter(|&frames| frames > 0) else {
            return;
        };
        if sent.elapsed() < PROGRESS_EVERY {
            return;
        }
        sent = Instant::now();
        let peaks = builder.peaks();
        let frames = peaks.buckets.len() as u64 * u64::from(peaks.frames_per_bucket);
        let covered = (frames as f64 / expected as f64).min(1.0) as f32;
        send(Waveform { peaks, covered });
    });
    match result {
        Ok(Some(peaks)) => {
            if let Some(cache) = cache
                && let Err(error) = cache.store(path, &peaks)
            {
                tracing::warn!(%error, "cannot cache a waveform");
            }
            send(Waveform {
                peaks,
                covered: 1.0,
            });
        }
        Ok(None) => {}
        // Playing the track will report what is wrong with it.
        Err(error) => tracing::debug!(%error, "no waveform"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hq_audio::wav::WavWriter;

    const RATE: u32 = 48_000;

    fn write(path: &Path, seconds: usize, level: f32) {
        let mut writer = WavWriter::create(path, RATE).unwrap();
        writer
            .write(&vec![level; seconds * RATE as usize * 2])
            .unwrap();
        writer.finish().unwrap();
    }

    fn wait_for_whole(worker: &WaveformWorker) -> Waveform {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            assert!(Instant::now() < deadline, "no waveform");
            match worker.latest() {
                Some(waveform) if waveform.covered >= 1.0 => return waveform,
                _ => thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    #[test]
    fn a_newer_request_replaces_the_older_one() {
        let dir = tempfile::tempdir().unwrap();
        let (long, short) = (dir.path().join("long.wav"), dir.path().join("short.wav"));
        write(&long, 30, 0.9);
        write(&short, 1, 0.25);
        let cache = WaveformCache::new(dir.path().join("cache"));
        let mut worker = WaveformWorker::new(egui::Context::default(), Some(cache.clone()));
        for _ in 0..20 {
            worker.request(long.clone());
        }
        worker.request(short.clone());
        let waveform = wait_for_whole(&worker);
        // Nothing of the abandoned track may show up.
        assert!(waveform.peaks.buckets.iter().all(|b| b.max < 9_000));
        assert_eq!(cache.load(&short), Some(waveform.peaks));
    }

    #[test]
    fn a_cancelled_analysis_reports_and_stores_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        write(&path, 1, 0.5);
        let cache = WaveformCache::new(dir.path().join("cache"));
        let request = Request {
            path: path.clone(),
            generation: 1,
            cancel: Arc::new(AtomicBool::new(true)),
        };
        run(&request, Some(&cache), |waveform| {
            panic!("sent {waveform:?}")
        });
        assert_eq!(cache.load(&path), None);
    }
}
