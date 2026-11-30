use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::settings::store::write_atomic;

pub const SESSION_SCHEMA_VERSION: u32 = 1;
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(300);
const SESSION_MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub schema_version: u32,
    pub recent: Vec<RecentFile>,
    pub resume: BTreeMap<String, ResumeEntry>,
    pub playlist: Vec<String>,
    pub playlist_index: usize,
    pub window: Option<WindowGeometry>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            schema_version: SESSION_SCHEMA_VERSION,
            recent: Vec::new(),
            resume: BTreeMap::new(),
            playlist: Vec::new(),
            playlist_index: 0,
            window: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentFile {
    /// Canonical path, so the same file is not listed twice through a symlink.
    pub path: String,
    pub size: u64,
    /// Modification time in seconds since the Unix epoch, when available.
    pub modified: Option<u64>,
}

impl RecentFile {
    pub fn from_path(path: &Path) -> io::Result<Self> {
        let canonical = std::fs::canonicalize(path)?;
        let metadata = std::fs::metadata(&canonical)?;
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs());
        Ok(Self {
            path: canonical.to_string_lossy().into_owned(),
            size: metadata.len(),
            modified,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResumeEntry {
    pub position: f64,
    pub size: u64,
    pub modified: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Session {
    /// Missing or corrupt session state starts empty; it is not an error.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        if text.len() > SESSION_MAX_BYTES {
            return Self::default();
        }
        match toml::from_str::<Session>(&text) {
            Ok(session) if session.schema_version <= SESSION_SCHEMA_VERSION => session,
            _ => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut session = self.clone();
        session.schema_version = SESSION_SCHEMA_VERSION;
        let text = toml::to_string_pretty(&session).map_err(io::Error::other)?;
        write_atomic(path, text.as_bytes())
    }
}

/// Tracks when a session change may be written. The caller marks on every
/// change and saves once at or after the deadline.
#[derive(Debug, Default)]
pub struct SaveDebounce {
    due: Option<Instant>,
}

impl SaveDebounce {
    pub fn mark(&mut self, now: Instant) {
        self.due = Some(now + SAVE_DEBOUNCE);
    }

    pub fn ready(&self, now: Instant) -> bool {
        matches!(self.due, Some(due) if now >= due)
    }

    pub fn clear(&mut self) {
        self.due = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn session_round_trips_recent_resume_playlist_and_window() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        let mut session = Session::default();
        session.recent.push(RecentFile {
            path: "/media/clip.mkv".to_string(),
            size: 1234,
            modified: Some(99),
        });
        session.resume.insert(
            "/media/clip.mkv".to_string(),
            ResumeEntry {
                position: 64.5,
                size: 1234,
                modified: Some(99),
            },
        );
        session.playlist = vec!["/media/clip.mkv".to_string()];
        session.playlist_index = 0;
        session.window = Some(WindowGeometry {
            x: 10,
            y: 20,
            width: 1280.0,
            height: 720.0,
            maximized: false,
        });
        session.save(&path).unwrap();

        assert_eq!(Session::load(&path), session);
    }

    #[test]
    fn corrupt_session_starts_empty_without_an_error() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        std::fs::write(&path, "\0\0not toml [[[").unwrap();
        assert_eq!(Session::load(&path), Session::default());
    }

    #[test]
    fn newer_session_versions_start_empty() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        std::fs::write(&path, "schema_version = 99\n").unwrap();
        assert_eq!(Session::load(&path), Session::default());
    }

    #[test]
    fn recents_use_the_canonical_path_and_metadata() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("clip.mkv");
        std::fs::write(&path, b"0123456789").unwrap();
        let recent = RecentFile::from_path(&path).unwrap();
        assert_eq!(
            recent.path,
            std::fs::canonicalize(&path)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        );
        assert_eq!(recent.size, 10);
        assert!(recent.modified.is_some());
    }

    #[test]
    fn save_debounce_fires_once_the_window_passes() {
        let start = Instant::now();
        let mut debounce = SaveDebounce::default();
        debounce.mark(start);
        assert!(!debounce.ready(start));
        assert!(!debounce.ready(start + SAVE_DEBOUNCE - Duration::from_millis(1)));
        assert!(debounce.ready(start + SAVE_DEBOUNCE));
        debounce.clear();
        assert!(!debounce.ready(start + SAVE_DEBOUNCE));
    }
}
