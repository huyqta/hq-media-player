//! Keeps the folder of downloaded tracks from growing without end.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Size the downloads are trimmed to.
pub const LIMIT_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Deletes the oldest files until the folder fits in `limit`, sparing `keep`.
pub fn prune(folder: &Path, limit: u64, keep: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            let age = meta.modified().ok()?;
            meta.is_file().then(|| (age, meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    files.sort();
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        // A file that is being played cannot be removed on Windows; it goes
        // next time.
        if path != keep && fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_go_first_and_the_new_one_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        for name in ["old", "new"] {
            fs::write(path(name), [0; 10]).unwrap();
        }
        let old = SystemTime::now() - std::time::Duration::from_secs(60);
        let file = fs::File::options().write(true).open(path("old")).unwrap();
        file.set_modified(old).unwrap();
        prune(dir.path(), 15, &path("new"));
        assert!(!path("old").exists() && path("new").exists());
        prune(dir.path(), 0, &path("new"));
        assert!(path("new").exists());
    }
}
