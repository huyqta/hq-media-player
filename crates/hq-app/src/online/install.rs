//! Which copy of `yt-dlp` to run, and keeping it current. The packaged player
//! ships one next to itself; sites change faster than the player is released,
//! so a failing call makes a private copy that updates itself.
//!
//! Everything here blocks and runs on the download threads.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, PoisonError};

use super::ytdlp::{Error, Tool};

/// File name of the program.
const PROGRAM: &str = if cfg!(windows) {
    "yt-dlp.exe"
} else {
    "yt-dlp"
};

/// Where copies of the program may be.
pub struct Install {
    /// Path from the settings; when set, nothing else is considered.
    configured: Option<String>,
    /// Folder of the helpers shipped with the player.
    bundled: Option<PathBuf>,
    /// Folder for copies that update themselves.
    updates: Option<PathBuf>,
    /// Whether an update was already tried in this run.
    updated: Mutex<bool>,
}

impl Install {
    pub fn new(configured: Option<String>, updates: Option<PathBuf>) -> Self {
        Self {
            configured,
            bundled: bundled_folder(),
            updates,
            updated: Mutex::new(false),
        }
    }

    /// Runs `work` with the best copy. When the program reports a failure, the
    /// shipped copy is updated once and `work` runs again.
    pub fn run<T>(
        &self,
        cancel: &AtomicBool,
        work: impl Fn(&Tool) -> Result<T, Error>,
    ) -> Result<T, Error> {
        match work(&self.find()?) {
            Err(error @ Error::Failed(_)) => {
                if self.update(cancel) {
                    work(&self.find()?)
                } else {
                    Err(error)
                }
            }
            result => result,
        }
    }

    fn find(&self) -> Result<Tool, Error> {
        let program = match &self.configured {
            Some(path) => Some(PathBuf::from(path)).filter(|path| path.is_file()),
            None => [self.private_copy(), self.shipped()]
                .into_iter()
                .flatten()
                .find(|path| path.is_file())
                .or_else(|| {
                    let mut candidates = search_folders().into_iter();
                    candidates
                        .find_map(|folder| Some(folder.join(PROGRAM)).filter(|path| path.is_file()))
                }),
        };
        let program = program.ok_or(Error::Missing)?;
        // The shipped JavaScript runtime comes first, for the program to find.
        let folders = self.bundled.iter().cloned().chain(search_folders());
        Ok(Tool {
            program,
            prefix: Vec::new(),
            search_path: std::env::join_paths(folders).ok(),
        })
    }

    fn shipped(&self) -> Option<PathBuf> {
        let path = self.bundled.as_ref()?.join(PROGRAM);
        path.is_file().then_some(path)
    }

    /// The updating copy of the shipped program. The folder is named after the
    /// shipped file's size, so a newer player starts from its own copy.
    fn private_copy(&self) -> Option<PathBuf> {
        let size = self.shipped()?.metadata().ok()?.len();
        Some(self.updates.as_ref()?.join(size.to_string()).join(PROGRAM))
    }

    /// Copies the shipped program somewhere writable and lets it update itself.
    /// Returns whether it is worth trying again.
    fn update(&self, cancel: &AtomicBool) -> bool {
        // Held while updating, so that a second thread waits for the result.
        let mut updated = self.updated.lock().unwrap_or_else(PoisonError::into_inner);
        if *updated {
            return true;
        }
        if self.configured.is_some() {
            return false;
        }
        let (Some(shipped), Some(copy)) = (self.shipped(), self.private_copy()) else {
            return false;
        };
        let outcome = copy_once(&shipped, &copy).and_then(|()| {
            let mut tool = self.find()?;
            tool.program = copy;
            tool.self_update(cancel)
        });
        match outcome {
            Ok(()) => *updated = true,
            Err(error) => tracing::warn!(%error, "cannot update yt-dlp"),
        }
        *updated
    }
}

fn copy_once(from: &Path, to: &Path) -> Result<(), Error> {
    if !to.is_file() {
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// `tools` next to the program on Windows, `Resources/tools` in a macOS bundle.
fn bundled_folder() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let folder = program.parent()?;
    let tools = if cfg!(target_os = "macos") {
        folder.parent()?.join("Resources").join("tools")
    } else {
        folder.join("tools")
    };
    tools.is_dir().then_some(tools)
}

/// The folders of `PATH`, plus the usual install places that programs started
/// from the macOS desktop do not have on it.
fn search_folders() -> Vec<PathBuf> {
    let path: OsString = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    if cfg!(target_os = "macos") {
        folders.push("/opt/homebrew/bin".into());
        folders.push("/usr/local/bin".into());
        if let Some(home) = std::env::var_os("HOME") {
            folders.push(PathBuf::from(home).join(".deno/bin"));
        }
    }
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(configured: Option<String>, root: &Path) -> Install {
        Install {
            configured,
            bundled: Some(root.join("shipped")),
            updates: Some(root.join("updates")),
            updated: Mutex::new(false),
        }
    }

    #[test]
    fn the_updated_copy_wins_over_the_shipped_one_and_settings_over_both() {
        let dir = tempfile::tempdir().unwrap();
        let shipped = dir.path().join("shipped").join(PROGRAM);
        std::fs::create_dir(dir.path().join("shipped")).unwrap();
        std::fs::write(&shipped, b"four").unwrap();
        let found = install(None, dir.path());
        assert_eq!(found.find().unwrap().program, shipped);

        let copy = dir.path().join("updates").join("4").join(PROGRAM);
        copy_once(&shipped, &copy).unwrap();
        assert_eq!(found.find().unwrap().program, copy);

        let named = dir.path().join("mine");
        std::fs::write(&named, b"x").unwrap();
        let named_text = named.to_str().unwrap().to_owned();
        let configured = install(Some(named_text), dir.path());
        assert_eq!(configured.find().unwrap().program, named);
        let wrong = install(Some("nowhere".into()), dir.path());
        assert!(matches!(wrong.find(), Err(Error::Missing)));
    }
}
