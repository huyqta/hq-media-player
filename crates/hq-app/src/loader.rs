//! File system work away from the UI thread: the file dialog, walking dropped
//! folders and reading tags.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui;
use hq_core::{TrackId, TrackInfo};

use crate::skin::Skin;

/// Extensions offered in the file dialog and picked up from folders.
pub const AUDIO_EXTENSIONS: [&str; 14] = [
    "flac", "mp3", "m4a", "m4b", "mp4", "aac", "ogg", "oga", "opus", "wav", "aif", "aiff", "mka",
    "webm",
];
/// Folders nested deeper than this are ignored.
const MAX_DEPTH: u32 = 32;
/// Tags are delivered to the interface in groups of this size.
const INFO_BATCH: usize = 32;
/// How often a watched skin file is checked.
const SKIN_POLL: Duration = Duration::from_millis(500);

/// Results arriving from the background threads.
pub enum Loaded {
    /// Audio files to append, in order.
    Files(Vec<PathBuf>),
    /// Tags of rows already in the playlist.
    Info(Vec<(TrackId, TrackInfo)>),
    /// The skin file changed.
    Skin(Box<Skin>),
}

/// Starts background work and collects the results.
pub struct Loader {
    sender: Sender<Loaded>,
    results: Receiver<Loaded>,
    tags: Sender<Vec<(TrackId, PathBuf)>>,
    context: egui::Context,
}

impl Loader {
    /// `context` is woken when results are ready.
    pub fn new(context: egui::Context) -> Self {
        let (sender, results) = unbounded();
        let (tags, requests) = unbounded();
        let reader_sender = sender.clone();
        let reader_context = context.clone();
        spawn("tag-reader", move || {
            read_tags(&requests, &reader_sender, &reader_context);
        });
        Self {
            sender,
            results,
            tags,
            context,
        }
    }

    pub fn try_recv(&self) -> Option<Loaded> {
        self.results.try_recv().ok()
    }

    /// Turns files and folders into a list of audio files.
    pub fn expand(&self, paths: Vec<PathBuf>) {
        let (sender, context) = (self.sender.clone(), self.context.clone());
        spawn("folder-walk", move || {
            deliver(&sender, &context, Loaded::Files(collect(paths)));
        });
    }

    /// Delivers the skin again every time its file changes.
    pub fn watch_skin(&self, path: PathBuf) {
        let (sender, context) = (self.sender.clone(), self.context.clone());
        spawn("skin-watch", move || {
            let modified = || path.metadata().and_then(|meta| meta.modified()).ok();
            let mut seen = modified();
            loop {
                thread::sleep(SKIN_POLL);
                let now = modified();
                if now == seen {
                    continue;
                }
                seen = now;
                match Skin::load(&path) {
                    Ok(skin) => deliver(&sender, &context, Loaded::Skin(Box::new(skin))),
                    Err(error) => tracing::warn!(%error, "cannot reload the skin"),
                }
            }
        });
    }

    /// Asks the user for files.
    pub fn open_dialog(&self) {
        // Created here, on the UI thread, as macOS requires; awaited elsewhere.
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter("Audio", &AUDIO_EXTENSIONS)
            .pick_files();
        let (sender, context) = (self.sender.clone(), self.context.clone());
        spawn("file-dialog", move || {
            if let Some(files) = pollster::block_on(dialog) {
                let paths = files.iter().map(|file| file.path().to_owned()).collect();
                deliver(&sender, &context, Loaded::Files(paths));
            }
        });
    }

    /// Asks the user for a folder; its audio files are added, subfolders too.
    pub fn open_folder_dialog(&self) {
        // Created on the UI thread for the same reason as the file dialog.
        let dialog = rfd::AsyncFileDialog::new().pick_folder();
        let (sender, context) = (self.sender.clone(), self.context.clone());
        spawn("folder-dialog", move || {
            if let Some(folder) = pollster::block_on(dialog) {
                let files = collect(vec![folder.path().to_owned()]);
                deliver(&sender, &context, Loaded::Files(files));
            }
        });
    }

    /// Reads tags and lengths of rows that were just added.
    pub fn read_info(&self, rows: Vec<(TrackId, PathBuf)>) {
        let rows = rows
            .into_iter()
            .filter(|(_, path)| !path.to_str().is_some_and(hq_core::is_web_url))
            .collect();
        // The reader only ends when the loader is dropped.
        let _ = self.tags.send(rows);
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(error) = thread::Builder::new().name(name.into()).spawn(work) {
        tracing::error!(%error, name, "cannot start a background thread");
    }
}

fn deliver(sender: &Sender<Loaded>, context: &egui::Context, loaded: Loaded) {
    if sender.send(loaded).is_ok() {
        context.request_repaint();
    }
}

fn read_tags(
    requests: &Receiver<Vec<(TrackId, PathBuf)>>,
    sender: &Sender<Loaded>,
    context: &egui::Context,
) {
    for rows in requests {
        for batch in rows.chunks(INFO_BATCH) {
            let info = batch
                .iter()
                .filter_map(|(id, path)| {
                    let decoder = hq_audio::decode::Decoder::open(path).ok()?;
                    Some((*id, decoder.info().clone()))
                })
                .collect();
            deliver(sender, context, Loaded::Info(info));
        }
    }
}

fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            AUDIO_EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

/// Expands folders, sorted by name. Files named directly are kept whatever their
/// extension, so that opening one always gives an answer.
fn collect(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            walk(&path, 0, &mut files);
        } else {
            files.push(path);
        }
    }
    files
}

fn walk(folder: &Path, depth: u32, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        tracing::warn!("cannot read a folder");
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_lowercase());
    for entry in entries {
        // `file_type` does not follow links, so link loops cannot occur.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                walk(&path, depth + 1, files);
            }
        } else if is_audio(&path) {
            files.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_expand_to_sorted_audio_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("sub")).unwrap();
        for name in ["b.FLAC", "A.mp3", "cover.jpg", "sub/c.ogg", "notes.txt"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        let named = root.join("notes.txt");
        let found = collect(vec![root.to_owned(), named.clone()]);
        let expected = ["A.mp3", "b.FLAC", "sub/c.ogg"].map(|name| root.join(name));
        assert_eq!(found[..3], expected);
        assert_eq!(found[3], named);
    }
}
