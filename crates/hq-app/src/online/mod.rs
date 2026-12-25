//! Web sources: listing playlists and downloading tracks in the background.
//! Lives on the UI thread and never blocks it.

mod cache;
mod ytdlp;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui;
use hq_core::{OnlineTrack, TrackId};

pub use ytdlp::{Error, Tool};

/// Results arriving from the background threads.
pub enum Outcome {
    Listed(Result<Vec<OnlineTrack>, Error>),
    Fetched {
        id: TrackId,
        url: String,
        result: Result<PathBuf, Error>,
    },
}

/// Starts and cancels the work of `yt-dlp`.
pub struct Online {
    context: egui::Context,
    configured: Option<String>,
    folder: Option<PathBuf>,
    sender: Sender<Outcome>,
    results: Receiver<Outcome>,
    /// Downloads in flight, by address, with their cancel switches.
    downloads: HashMap<String, Arc<AtomicBool>>,
    listing: Option<Arc<AtomicBool>>,
}

impl Online {
    /// `folder` receives the downloads; `configured` is the program path from
    /// the settings.
    pub fn new(
        context: egui::Context,
        configured: Option<String>,
        folder: Option<PathBuf>,
    ) -> Self {
        let (sender, results) = unbounded();
        Self {
            context,
            configured,
            folder,
            sender,
            results,
            downloads: HashMap::new(),
            listing: None,
        }
    }

    pub fn is_listing(&self) -> bool {
        self.listing.is_some()
    }

    /// Starts listing an address, replacing a listing that is still running.
    pub fn list(&mut self, url: String) {
        self.cancel_listing();
        let cancel = Arc::new(AtomicBool::new(false));
        self.listing = Some(Arc::clone(&cancel));
        let configured = self.configured.clone();
        self.spawn("online-list", move || {
            let tool = Tool::find(configured.as_deref()).ok_or(Error::Missing);
            Outcome::Listed(tool.and_then(|tool| tool.list(&url, &cancel)))
        });
    }

    pub fn cancel_listing(&mut self) {
        if let Some(cancel) = self.listing.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Makes the running downloads match what the player needs.
    pub fn sync(&mut self, wanted: &[(TrackId, String)]) {
        self.downloads.retain(|url, cancel| {
            let keep = wanted.iter().any(|(_, other)| other == url);
            if !keep {
                cancel.store(true, Ordering::Relaxed);
            }
            keep
        });
        for (id, url) in wanted {
            if !self.downloads.contains_key(url) {
                self.download(*id, url.clone());
            }
        }
    }

    fn download(&mut self, id: TrackId, url: String) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.downloads.insert(url.clone(), Arc::clone(&cancel));
        let configured = self.configured.clone();
        let folder = self.folder.clone();
        self.spawn("online-fetch", move || {
            let tool = Tool::find(configured.as_deref()).ok_or(Error::Missing);
            let result = tool.and_then(|tool| {
                let folder = folder.ok_or_else(|| Error::Failed("no cache folder".into()))?;
                std::fs::create_dir_all(&folder)?;
                let path = tool.download(&url, &folder, &cancel)?;
                cache::prune(&folder, cache::LIMIT_BYTES, &path);
                Ok(path)
            });
            Outcome::Fetched { id, url, result }
        });
    }

    pub fn try_recv(&mut self) -> Option<Outcome> {
        loop {
            let outcome = self.results.try_recv().ok()?;
            match &outcome {
                Outcome::Listed(result) => {
                    // A cancelled listing may still arrive after a newer one started.
                    if matches!(result, Err(Error::Cancelled)) {
                        continue;
                    }
                    self.listing = None;
                }
                Outcome::Fetched { url, result, .. } => {
                    if matches!(result, Err(Error::Cancelled)) {
                        continue;
                    }
                    self.downloads.remove(url);
                }
            }
            return Some(outcome);
        }
    }

    fn spawn(&self, name: &str, work: impl FnOnce() -> Outcome + Send + 'static) {
        let (sender, context) = (self.sender.clone(), self.context.clone());
        let started = thread::Builder::new().name(name.into()).spawn(move || {
            if sender.send(work()).is_ok() {
                context.request_repaint();
            }
        });
        if let Err(error) = started {
            tracing::error!(%error, name, "cannot start a background thread");
        }
    }
}

impl Drop for Online {
    fn drop(&mut self) {
        self.cancel_listing();
        self.sync(&[]);
    }
}
