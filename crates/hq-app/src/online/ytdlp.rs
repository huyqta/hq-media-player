//! Runs the `yt-dlp` program the user installed, to list an online playlist and
//! to download one track's audio. Both calls block, so they run on their own
//! threads.
//!
//! The address is always passed after `--`, as its own argument and without a
//! shell, so it can never be read as an option or a command.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use hq_core::{OnlineTrack, is_web_url};
use serde::Deserialize;

/// Longest wait for a playlist to be listed.
const LIST_TIMEOUT: Duration = Duration::from_secs(90);
/// Longest wait for one track.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
/// Longest wait for the program to update itself.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(180);
/// How often a running program is checked for cancellation.
const POLL: Duration = Duration::from_millis(50);
/// Entries taken from one playlist at most.
const MAX_ENTRIES: &str = "1000";
/// Larger downloads are refused.
const MAX_FILE_SIZE: &str = "500M";
/// Audio formats the player can decode, best first.
const FORMATS: &str = "bestaudio[ext=m4a]/bestaudio[ext=webm]/bestaudio";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("yt-dlp was not found")]
    Missing,
    #[error("not a web address")]
    Address,
    #[error("cancelled")]
    Cancelled,
    #[error("yt-dlp took too long")]
    Timeout,
    #[error("yt-dlp: {0}")]
    Failed(String),
    #[error("cannot run yt-dlp: {0}")]
    Io(#[from] std::io::Error),
}

/// How to start the program.
#[derive(Debug, Clone)]
pub struct Tool {
    pub program: PathBuf,
    /// Arguments that come before ours.
    pub prefix: Vec<OsString>,
    /// Value of `PATH` for the program, which looks for its helpers there.
    pub search_path: Option<OsString>,
}

impl Tool {
    /// The videos behind a playlist or video address.
    pub fn list(&self, url: &str, cancel: &AtomicBool) -> Result<Vec<OnlineTrack>, Error> {
        let options = ["--flat-playlist", "-j", "--playlist-end", MAX_ENTRIES];
        let output = self.run(&options.map(OsString::from), url, LIST_TIMEOUT, cancel)?;
        Ok(parse_listing(&output))
    }

    /// Downloads the audio of one video into `folder` and returns the file. A
    /// file downloaded earlier is reused.
    pub fn download(
        &self,
        url: &str,
        folder: &Path,
        cancel: &AtomicBool,
    ) -> Result<PathBuf, Error> {
        let mut options: Vec<OsString> = [
            "-f",
            FORMATS,
            "--no-playlist",
            "--no-mtime",
            "--no-progress",
            "--max-filesize",
            MAX_FILE_SIZE,
            "--no-simulate",
            "--print",
            "after_move:filepath",
            "-o",
            "%(extractor)s-%(id)s.%(ext)s",
            "-P",
        ]
        .map(OsString::from)
        .into();
        options.push(folder.into());
        let output = self.run(&options, url, DOWNLOAD_TIMEOUT, cancel)?;
        let path = output
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty());
        match path.map(PathBuf::from).filter(|path| path.is_file()) {
            Some(path) => Ok(path),
            None => Err(Error::Failed("no audio was downloaded".into())),
        }
    }

    /// Replaces the program with the newest release. Only for a copy the player
    /// made itself.
    pub fn self_update(&self, cancel: &AtomicBool) -> Result<(), Error> {
        let command = self.command(&["-U".into()], None);
        Self::wait(command, UPDATE_TIMEOUT, cancel).map(drop)
    }

    fn command(&self, options: &[OsString], url: Option<&str>) -> Command {
        let mut command = Command::new(&self.program);
        command
            .args(&self.prefix)
            // The user's own configuration could change what is printed.
            .args(["--ignore-config", "--no-warnings", "--encoding", "utf-8"])
            .args(options);
        if let Some(url) = url {
            command.arg("--").arg(url);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(path) = &self.search_path {
            command.env("PATH", path);
        }
        hide_console(&mut command);
        command
    }

    fn run(
        &self,
        options: &[OsString],
        url: &str,
        timeout: Duration,
        cancel: &AtomicBool,
    ) -> Result<String, Error> {
        if !is_web_url(url) {
            return Err(Error::Address);
        }
        Self::wait(self.command(options, Some(url)), timeout, cancel)
    }

    /// Runs a command to its end and returns what it printed.
    fn wait(mut command: Command, timeout: Duration, cancel: &AtomicBool) -> Result<String, Error> {
        let mut child = command.spawn()?;
        // Both pipes are drained while waiting; a full pipe would stall the child.
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            let cancelled = cancel.load(Ordering::Relaxed);
            if cancelled || started.elapsed() > timeout {
                child.kill()?;
                child.wait()?;
                // The readers are left behind: a helper the program started
                // may hold the pipes open for a while.
                return Err(if cancelled {
                    Error::Cancelled
                } else {
                    Error::Timeout
                });
            }
            thread::sleep(POLL);
        };
        let output = stdout.join().unwrap_or_default();
        let errors = stderr.join().unwrap_or_default();
        // A playlist with unavailable videos fails but still lists the others.
        if status.success() || !output.trim().is_empty() {
            return Ok(output);
        }
        let reason = errors.lines().rev().find(|line| !line.trim().is_empty());
        Err(Error::Failed(reason.unwrap_or("unknown error").to_owned()))
    }
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe
            && let Err(error) = pipe.read_to_end(&mut bytes)
        {
            tracing::warn!(%error, "cannot read from yt-dlp");
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Keeps a console window from flashing up on Windows.
#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}

/// One line of `yt-dlp -j`.
#[derive(Deserialize)]
struct Line {
    webpage_url: Option<String>,
    url: Option<String>,
    title: Option<String>,
    duration: Option<f64>,
}

/// Reads the listing, leaving out what cannot be played.
fn parse_listing(output: &str) -> Vec<OnlineTrack> {
    output
        .lines()
        .filter_map(|line| serde_json::from_str::<Line>(line).ok())
        .filter_map(|line| {
            let url = line
                .webpage_url
                .or(line.url)
                .filter(|url| is_web_url(url))?;
            let title = line.title.unwrap_or_default();
            // Placeholders the site leaves in playlists.
            if title == "[Private video]" || title == "[Deleted video]" {
                return None;
            }
            Some(OnlineTrack {
                url,
                title,
                seconds: line.duration.map(|seconds| seconds.max(0.0) as u64),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_keep_only_playable_web_entries() {
        let output = concat!(
            r#"{"_type":"url","webpage_url":"https://a.example/1","title":"Một","duration":61.0}"#,
            "\n",
            r#"{"url":"https://a.example/2","title":"[Private video]"}"#,
            "\n",
            r#"{"url":"file:///etc/passwd","title":"x"}"#,
            "\nnot json\n",
            r#"{"url":"https://a.example/3"}"#,
        );
        let tracks = parse_listing(output);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].title, "Một");
        assert_eq!(tracks[0].seconds, Some(61));
        assert_eq!(tracks[1].url, "https://a.example/3");
    }

    /// A shell script standing in for `yt-dlp`, run through `sh` so that no
    /// freshly written file has to be executed.
    #[cfg(unix)]
    fn script(folder: &Path, body: &str) -> Tool {
        let path = folder.join("fake.sh");
        std::fs::write(&path, body).unwrap();
        Tool {
            program: "/bin/sh".into(),
            prefix: vec![path.into()],
            search_path: None,
        }
    }

    #[cfg(unix)]
    #[test]
    fn downloads_report_the_file_and_failures_report_the_reason() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.m4a");
        std::fs::write(&file, b"x").unwrap();
        let cancel = AtomicBool::new(false);
        let tool = script(dir.path(), &format!("echo '{}'", file.display()));
        let found = tool.download("https://a.example/1", dir.path(), &cancel);
        assert_eq!(found.unwrap(), file);

        let tool = script(dir.path(), "echo 'ERROR: gone' >&2; exit 1");
        let error = tool.list("https://a.example/1", &cancel).unwrap_err();
        assert!(error.to_string().contains("ERROR: gone"), "{error}");
        let refused = tool.list("file:///etc/passwd", &cancel);
        assert!(matches!(refused, Err(Error::Address)));
    }

    #[cfg(unix)]
    #[test]
    fn a_running_download_can_be_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let tool = script(dir.path(), "exec sleep 30");
        let cancel = AtomicBool::new(true);
        let started = Instant::now();
        let result = tool.download("https://a.example/1", dir.path(), &cancel);
        assert!(matches!(result, Err(Error::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
