//! Loading and saving the settings file. Called before the window opens and
//! when it closes, never while a frame is being drawn.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use hq_core::{Session, Settings};

/// File name of the settings inside the configuration directory.
const SETTINGS_FILE: &str = "settings.toml";

/// The settings path for the current user, if the system reports a home.
pub fn settings_path() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "HQ Media Player")?;
    Some(dirs.config_dir().join(SETTINGS_FILE))
}

/// The session file, next to the settings.
pub fn session_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("session.toml")
}

/// Reads the saved playlist; a damaged file is set aside like the settings.
pub fn load_session(path: &Path) -> Session {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                tracing::warn!(%error, "cannot read the session");
                set_aside(path);
            }
            return Session::default();
        }
    };
    Session::from_toml(&text).unwrap_or_else(|error| {
        tracing::warn!(%error, "the session is damaged");
        set_aside(path);
        Session::default()
    })
}

/// Where things that can be rebuilt are kept.
pub fn cache_folder() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "HQ Media Player")?;
    Some(dirs.cache_dir().to_owned())
}

/// Reads the settings. A damaged file is renamed to `.bak` and the defaults are
/// used, so a bad file never prevents the player from starting.
pub fn load_settings(path: &Path) -> Settings {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Settings::default(),
        Err(error) => {
            tracing::warn!(%error, "cannot read settings");
            set_aside(path);
            return Settings::default();
        }
    };
    match Settings::from_toml(&text) {
        Ok(settings) => settings,
        Err(error) => {
            tracing::warn!(%error, "settings are damaged");
            set_aside(path);
            Settings::default()
        }
    }
}

/// Writes the settings through a temporary file, so that losing power leaves
/// either the old or the new content.
///
/// # Errors
/// Returns the underlying I/O or encoding error.
pub fn save_settings(path: &Path, settings: &Settings) -> anyhow::Result<()> {
    write_atomically(path, &settings.to_toml()?)
}

/// Writes the session like [`save_settings`] writes the settings.
///
/// # Errors
/// Fails when the file cannot be written.
pub fn save_session(path: &Path, session: &Session) -> anyhow::Result<()> {
    write_atomically(path, &session.to_toml()?)
}

/// Writes beside the file and renames, so a crash leaves the old one intact.
fn write_atomically(path: &Path, text: &str) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    let mut file = fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)?;
    Ok(())
}

fn set_aside(path: &Path) {
    let backup = path.with_extension("toml.bak");
    if let Err(error) = fs::rename(path, &backup) {
        tracing::warn!(%error, "cannot keep a copy of the damaged file");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hq_core::Volume;

    #[test]
    fn session_round_trips_and_damage_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = session_path(&dir.path().join("settings.toml"));
        assert_eq!(load_session(&path), Session::default());
        let tracks = vec!["a.flac".into()];
        let session = Session::new(tracks, Some(0), std::time::Duration::from_secs(5));
        save_session(&path, &session).unwrap();
        assert_eq!(load_session(&path), session);
        fs::write(&path, "[[[").unwrap();
        assert_eq!(load_session(&path), Session::default());
        assert!(dir.path().join("session.toml.bak").exists());
    }

    #[test]
    fn saved_settings_load_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join(SETTINGS_FILE);
        let settings = Settings {
            volume: Volume::new(0.25),
            ..Default::default()
        };
        save_settings(&path, &settings).unwrap();
        save_settings(&path, &settings).unwrap();
        assert_eq!(load_settings(&path), settings);
    }

    #[test]
    fn missing_file_gives_defaults_without_creating_anything() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE);
        assert_eq!(load_settings(&path), Settings::default());
        assert!(!path.exists());
    }

    #[test]
    fn damaged_file_is_kept_as_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE);
        for content in [b"volume = [".as_slice(), &[0xff, 0xfe, 0x00]] {
            fs::write(&path, content).unwrap();
            assert_eq!(load_settings(&path), Settings::default());
            assert!(!path.exists());
            assert_eq!(
                fs::read(dir.path().join("settings.toml.bak")).unwrap(),
                content
            );
        }
    }
}
