use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::bookmarks::{Bookmark, BookmarkAddOutcome, BookmarkKey, BookmarkStore};
use crate::settings::store::write_atomic;

pub const SESSION_SCHEMA_VERSION: u32 = 1;
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(300);
// Bookmarks (capped in bookmarks.rs) are the bulk of a large session; the
// cap stays well above their worst case so a full store still loads.
const SESSION_MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_RESUME_ENTRIES: usize = 500;
const MAX_SYNC_ENTRIES: usize = 500;
const MAX_RECENT_ENTRIES: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub schema_version: u32,
    pub recent: Vec<RecentFile>,
    pub resume: BTreeMap<String, ResumeEntry>,
    /// Per-file audio and subtitle delay, keyed by canonical path.
    pub sync: BTreeMap<String, SyncEntry>,
    /// Per-file scene bookmarks. Missing in older session files, which
    /// load with an empty store via the struct-level `serde(default)`.
    #[serde(default)]
    pub bookmarks: BookmarkStore,
    pub playlist: Vec<String>,
    pub playlist_index: usize,
    pub window: Option<WindowGeometry>,
    pub last_dir: Option<String>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            schema_version: SESSION_SCHEMA_VERSION,
            recent: Vec::new(),
            resume: BTreeMap::new(),
            sync: BTreeMap::new(),
            bookmarks: BookmarkStore::default(),
            playlist: Vec::new(),
            playlist_index: 0,
            window: None,
            last_dir: None,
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
    #[serde(default)]
    pub duration: Option<f64>,
}

/// Canonical path as stored in the session. On Windows `canonicalize`
/// returns a `\\?\` verbatim path; strip it so recents, resume keys and the
/// player all see the ordinary `C:\...` spelling.
pub(crate) fn path_key(canonical: &Path) -> String {
    let text = canonical.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.into_owned()
    }
}

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

impl RecentFile {
    pub fn from_path(path: &Path) -> io::Result<Self> {
        let canonical = std::fs::canonicalize(path)?;
        let metadata = std::fs::metadata(&canonical)?;
        Ok(Self {
            path: path_key(&canonical),
            size: metadata.len(),
            modified: modified_secs(&metadata),
            duration: None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResumeEntry {
    pub position: f64,
    pub size: u64,
    pub modified: Option<u64>,
    #[serde(default)]
    pub duration: Option<f64>,
    /// When this entry was last written; the oldest entries are evicted
    /// first once the map hits its cap. Zero for pre-cap session files.
    #[serde(default)]
    pub last_used: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncEntry {
    pub audio_delay: f64,
    pub sub_delay: f64,
    pub size: u64,
    pub modified: Option<u64>,
    #[serde(default)]
    pub last_used: u64,
}

pub(crate) fn modified_secs(metadata: &std::fs::Metadata) -> Option<u64> {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl WindowGeometry {
    pub const MIN_WIDTH: f32 = 360.0;
    pub const MIN_HEIGHT: f32 = 260.0;
    const MAX_SIZE: f32 = 16_384.0;
    const MAX_POSITION: i32 = 32_767;

    /// Keep a corrupt or absurd session from restoring an unusable window.
    pub fn sanitized(mut self) -> Self {
        self.width = sane_size(self.width, 1280.0, Self::MIN_WIDTH);
        self.height = sane_size(self.height, 720.0, Self::MIN_HEIGHT);
        self.x = self.x.clamp(-Self::MAX_POSITION, Self::MAX_POSITION);
        self.y = self.y.clamp(-Self::MAX_POSITION, Self::MAX_POSITION);
        self
    }
}

fn sane_size(value: f32, fallback: f32, min: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, WindowGeometry::MAX_SIZE)
    } else {
        fallback
    }
}

pub const MAX_SYNC_DELAY: f64 = 10.0;

/// `+0.2 s`, `-0.1 s`, or `0.0 s`.
pub fn format_delay(seconds: f64) -> String {
    if !seconds.is_finite() || seconds.abs() < 0.05 {
        "0.0 s".to_string()
    } else {
        format!("{seconds:+.1} s")
    }
}

fn clamp_delay(seconds: f64) -> f64 {
    if seconds.is_finite() {
        (seconds.clamp(-MAX_SYNC_DELAY, MAX_SYNC_DELAY) * 1000.0).round() / 1000.0
    } else {
        0.0
    }
}

/// The inner size and outer position are what the window manager sees;
/// `outer_min` is `None` on Wayland, where placement is not readable.
pub fn geometry_from(
    inner: (f32, f32),
    outer_min: Option<(f32, f32)>,
    maximized: bool,
) -> WindowGeometry {
    let (x, y) = outer_min.unwrap_or((0.0, 0.0));
    WindowGeometry {
        x: x.round() as i32,
        y: y.round() as i32,
        width: inner.0,
        height: inner.1,
        maximized,
    }
}

fn read_capped(path: &Path) -> Result<Option<String>, String> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    let mut bytes = Vec::new();
    file.by_ref()
        .take(SESSION_MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() > SESSION_MAX_BYTES {
        return Err(format!(
            "{} is larger than {} MiB",
            path.display(),
            SESSION_MAX_BYTES / (1024 * 1024)
        ));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| format!("{} is not valid UTF-8", path.display()))
}

/// Keep the first unusable session file as `<name>.corrupt`; never overwrite
/// an earlier preserved copy.
fn preserve_corrupt(path: &Path) {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".corrupt");
    let backup = PathBuf::from(backup);
    if backup.exists() {
        return;
    }
    match std::fs::copy(path, &backup) {
        Ok(_) => log::warn!(
            "session: preserved the unusable file as {}",
            backup.display()
        ),
        Err(error) => log::warn!("session: could not preserve {}: {error}", path.display()),
    }
}

fn evict_oldest<T>(map: &mut BTreeMap<String, T>, cap: usize, last_used: impl Fn(&T) -> u64) {
    while map.len() > cap {
        let oldest = map
            .iter()
            .min_by_key(|(_, entry)| last_used(entry))
            .map(|(key, _)| key.clone());
        match oldest {
            Some(key) => {
                map.remove(&key);
            }
            None => break,
        }
    }
}

impl Session {
    /// Missing session state starts empty. A corrupt, oversized or
    /// newer-version file also starts empty, but the original is preserved
    /// beside it as `.corrupt` first so the next save cannot destroy it.
    pub fn load(path: &Path) -> Self {
        let text = match read_capped(path) {
            Ok(Some(text)) => text,
            Ok(None) => return Self::default(),
            Err(reason) => {
                log::warn!("session: {reason}; starting empty");
                preserve_corrupt(path);
                return Self::default();
            }
        };
        match toml::from_str::<Session>(&text) {
            Ok(mut session) if session.schema_version <= SESSION_SCHEMA_VERSION => {
                session.sanitize();
                session
            }
            Ok(session) => {
                log::warn!(
                    "session: version {} is newer than supported {SESSION_SCHEMA_VERSION}; starting empty",
                    session.schema_version
                );
                preserve_corrupt(path);
                Self::default()
            }
            Err(error) => {
                log::warn!(
                    "session: could not parse {}: {error}; starting empty",
                    path.display()
                );
                preserve_corrupt(path);
                Self::default()
            }
        }
    }

    /// Bound every collection and drop non-finite numbers, so a hand-edited
    /// or long-lived session can never grow past the load cap and wipe
    /// itself on the next start.
    fn sanitize(&mut self) {
        for entry in &mut self.recent {
            entry.duration = entry
                .duration
                .filter(|duration| duration.is_finite() && *duration > 0.0);
        }
        self.recent.truncate(MAX_RECENT_ENTRIES);
        self.resume.retain(|_, entry| {
            entry.position.is_finite()
                && entry.position > 0.0
                && entry
                    .duration
                    .is_none_or(|duration| duration.is_finite() && duration > 0.0)
        });
        evict_oldest(&mut self.resume, MAX_RESUME_ENTRIES, |entry| {
            entry.last_used
        });
        for entry in self.sync.values_mut() {
            entry.audio_delay = clamp_delay(entry.audio_delay);
            entry.sub_delay = clamp_delay(entry.sub_delay);
        }
        evict_oldest(&mut self.sync, MAX_SYNC_ENTRIES, |entry| entry.last_used);
        self.bookmarks.sanitize();
    }

    pub fn set_playlist(&mut self, paths: &[PathBuf], index: usize) {
        self.playlist = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        self.playlist_index = index;
    }

    pub fn playlist_paths(&self) -> Vec<PathBuf> {
        self.playlist.iter().map(PathBuf::from).collect()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut session = self.clone();
        session.sanitize();
        session.schema_version = SESSION_SCHEMA_VERSION;
        let text = toml::to_string_pretty(&session).map_err(io::Error::other)?;
        write_atomic(path, text.as_bytes())
    }

    pub fn record_recent(
        &mut self,
        path: &Path,
        duration: Option<f64>,
        limit: usize,
    ) -> io::Result<()> {
        let mut recent = RecentFile::from_path(path)?;
        recent.duration = duration.filter(|value| value.is_finite() && *value > 0.0);
        self.recent.retain(|entry| entry.path != recent.path);
        self.recent.insert(0, recent);
        self.recent.truncate(limit);
        Ok(())
    }

    /// Remember where playback stopped. Very short files, the start and the
    /// last five seconds are not worth resuming, so they clear the entry.
    pub fn update_resume(&mut self, path: &Path, position: f64, duration: f64, min_seconds: u32) {
        let Ok(canonical) = std::fs::canonicalize(path) else {
            return;
        };
        let key = path_key(&canonical);
        let Ok(metadata) = std::fs::metadata(&canonical) else {
            self.resume.remove(&key);
            return;
        };
        let long_enough = min_seconds == 0 || duration >= f64::from(min_seconds);
        let worth_resuming = duration.is_finite()
            && position.is_finite()
            && duration > 0.0
            && position > 0.0
            && long_enough
            && position < duration - 5.0;
        if !worth_resuming {
            self.resume.remove(&key);
            return;
        }
        self.resume.insert(
            key,
            ResumeEntry {
                position,
                size: metadata.len(),
                modified: modified_secs(&metadata),
                duration: Some(duration),
                last_used: now_secs(),
            },
        );
        evict_oldest(&mut self.resume, MAX_RESUME_ENTRIES, |entry| {
            entry.last_used
        });
    }

    /// The saved position, only when the file still has the same size and
    /// modification time.
    pub fn resume_position(&self, path: &Path) -> Option<f64> {
        let canonical = std::fs::canonicalize(path).ok()?;
        let entry = self.resume.get(&path_key(&canonical))?;
        let metadata = std::fs::metadata(&canonical).ok()?;
        if entry.size != metadata.len() || entry.modified != modified_secs(&metadata) {
            return None;
        }
        if !entry.position.is_finite() || entry.position <= 0.0 {
            return None;
        }
        if entry
            .duration
            .is_some_and(|duration| !duration.is_finite() || entry.position >= duration - 5.0)
        {
            return None;
        }
        Some(entry.position)
    }

    /// Remember per-file delays; a zero pair removes the entry.
    pub fn update_sync(&mut self, path: &Path, audio_delay: f64, sub_delay: f64) {
        let Ok(canonical) = std::fs::canonicalize(path) else {
            return;
        };
        let key = path_key(&canonical);
        // Non-finite delays clamp to zero below, so they count as "no delay".
        if clamp_delay(audio_delay).abs() < 0.001 && clamp_delay(sub_delay).abs() < 0.001 {
            self.sync.remove(&key);
            return;
        }
        let Ok(metadata) = std::fs::metadata(&canonical) else {
            self.sync.remove(&key);
            return;
        };
        self.sync.insert(
            key,
            SyncEntry {
                audio_delay: clamp_delay(audio_delay),
                sub_delay: clamp_delay(sub_delay),
                size: metadata.len(),
                modified: modified_secs(&metadata),
                last_used: now_secs(),
            },
        );
        evict_oldest(&mut self.sync, MAX_SYNC_ENTRIES, |entry| entry.last_used);
    }

    pub fn sync_for(&self, path: &Path) -> (f64, f64) {
        let Ok(canonical) = std::fs::canonicalize(path) else {
            return (0.0, 0.0);
        };
        let Some(entry) = self.sync.get(&path_key(&canonical)) else {
            return (0.0, 0.0);
        };
        let Ok(metadata) = std::fs::metadata(&canonical) else {
            return (0.0, 0.0);
        };
        if entry.size != metadata.len() || entry.modified != modified_secs(&metadata) {
            return (0.0, 0.0);
        }
        (clamp_delay(entry.audio_delay), clamp_delay(entry.sub_delay))
    }

    /// The file's bookmarks, sorted by position. Deriving the key
    /// canonicalizes and stats, so per-frame rendering should keep a
    /// [`BookmarkKey`] from when the file opened and call
    /// `bookmarks.for_file(&key)` instead.
    pub fn bookmarks_for(&self, path: &Path) -> &[Bookmark] {
        match BookmarkKey::from_path(path) {
            Some(key) => self.bookmarks.for_file(&key),
            None => &[],
        }
    }

    pub fn add_bookmark(&mut self, path: &Path, position: f64, note: &str) -> BookmarkAddOutcome {
        match BookmarkKey::from_path(path) {
            Some(key) => self.bookmarks.add(&key, position, note),
            None => BookmarkAddOutcome::Rejected,
        }
    }

    pub fn remove_bookmark(&mut self, path: &Path, index: usize) -> Option<Bookmark> {
        let key = BookmarkKey::from_path(path)?;
        self.bookmarks.remove(&key, index)
    }

    pub fn clear_bookmarks_for(&mut self, path: &Path) -> bool {
        match BookmarkKey::from_path(path) {
            Some(key) => self.bookmarks.clear_file(&key),
            None => false,
        }
    }

    pub fn set_last_dir(&mut self, path: &Path) {
        let dir = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        if dir.is_dir() {
            self.last_dir = Some(dir.to_string_lossy().into_owned());
        }
    }

    /// Bookmarks are user-authored, not history, so they survive this;
    /// `bookmarks.clear()` is the explicit way to drop them all.
    pub fn clear_history(&mut self) {
        self.recent.clear();
        self.resume.clear();
        self.sync.clear();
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

    pub fn pending(&self) -> bool {
        self.due.is_some()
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
            duration: Some(90.0),
        });
        session.resume.insert(
            "/media/clip.mkv".to_string(),
            ResumeEntry {
                position: 64.5,
                size: 1234,
                modified: Some(99),
                duration: Some(90.0),
                last_used: 7,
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
    fn per_file_delays_are_clamped_and_invalidated_by_a_changed_file() {
        let dir = tempdir().unwrap();
        let path = file(dir.path(), "clip.mkv", b"0123456789");
        let mut session = Session::default();
        session.update_sync(&path, 0.4, -20.0);
        assert_eq!(session.sync_for(&path), (0.4, -MAX_SYNC_DELAY));
        assert!(session.sync.contains_key(&canonical(&path)));

        session.update_sync(&path, 0.0, 0.0);
        assert_eq!(session.sync_for(&path), (0.0, 0.0));
        assert!(session.sync.is_empty());

        session.update_sync(&path, 0.2, 0.3);
        std::fs::write(&path, b"changed").unwrap();
        assert_eq!(session.sync_for(&path), (0.0, 0.0));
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
        assert_eq!(recent.path, canonical(&path));
        assert_eq!(recent.size, 10);
        assert!(recent.modified.is_some());
    }

    fn file(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn canonical(path: &Path) -> String {
        path_key(&std::fs::canonicalize(path).unwrap())
    }

    #[test]
    fn recents_move_a_reopened_file_to_the_front_and_respect_the_limit() {
        let dir = tempdir().unwrap();
        let a = file(dir.path(), "a.mkv", b"a");
        let b = file(dir.path(), "b.mkv", b"b");
        let c = file(dir.path(), "c.mkv", b"c");
        let mut session = Session::default();
        session.record_recent(&a, Some(10.0), 2).unwrap();
        session.record_recent(&b, Some(20.0), 2).unwrap();
        session.record_recent(&a, Some(11.0), 2).unwrap();
        assert_eq!(session.recent.len(), 2);
        assert_eq!(session.recent[0].path, canonical(&a));
        assert_eq!(session.recent[0].duration, Some(11.0));
        assert_eq!(session.recent[1].path, canonical(&b));

        session.record_recent(&c, None, 2).unwrap();
        assert_eq!(session.recent.len(), 2);
        assert_eq!(session.recent[0].path, canonical(&c));
        assert_eq!(session.recent[0].duration, None);
    }

    #[test]
    fn record_recent_ignores_a_missing_file() {
        let dir = tempdir().unwrap();
        let mut session = Session::default();
        assert!(session
            .record_recent(&dir.path().join("gone.mkv"), None, 5)
            .is_err());
        assert!(session.recent.is_empty());
    }

    #[test]
    fn resume_is_stored_for_a_long_file_away_from_the_end() {
        let dir = tempdir().unwrap();
        let path = file(dir.path(), "clip.mkv", b"0123456789");
        let mut session = Session::default();
        session.update_resume(&path, 20.0, 90.0, 60);
        assert_eq!(session.resume_position(&path), Some(20.0));
    }

    #[test]
    fn resume_is_refused_for_short_files_positions_at_the_end_and_the_start() {
        let dir = tempdir().unwrap();
        let path = file(dir.path(), "clip.mkv", b"0123456789");
        let mut session = Session::default();
        session.update_resume(&path, 20.0, 30.0, 60);
        assert_eq!(session.resume_position(&path), None);
        session.update_resume(&path, 88.0, 90.0, 60);
        assert_eq!(session.resume_position(&path), None);
        session.update_resume(&path, 0.0, 90.0, 60);
        assert_eq!(session.resume_position(&path), None);
        session.update_resume(&path, 20.0, 90.0, 0);
        assert_eq!(session.resume_position(&path), Some(20.0));
    }

    #[test]
    fn resume_is_refused_when_the_file_changed() {
        let dir = tempdir().unwrap();
        let path = file(dir.path(), "clip.mkv", b"0123456789");
        let mut session = Session::default();
        session.update_resume(&path, 20.0, 90.0, 60);
        std::fs::write(&path, b"0123456789-changed").unwrap();
        assert_eq!(session.resume_position(&path), None);
    }

    #[test]
    fn clear_history_keeps_the_playlist_and_last_folder() {
        let dir = tempdir().unwrap();
        let path = file(dir.path(), "clip.mkv", b"0123456789");
        let mut session = Session::default();
        session.record_recent(&path, Some(90.0), 5).unwrap();
        session.update_resume(&path, 20.0, 90.0, 60);
        session.playlist = vec![path.to_string_lossy().into_owned()];
        session.set_last_dir(&path);
        session.clear_history();
        assert!(session.recent.is_empty());
        assert!(session.resume.is_empty());
        assert_eq!(session.playlist.len(), 1);
        assert!(session.last_dir.is_some());
    }

    #[test]
    fn last_dir_is_the_parent_of_the_opened_file() {
        let dir = tempdir().unwrap();
        let path = file(dir.path(), "clip.mkv", b"x");
        let mut session = Session::default();
        session.set_last_dir(&path);
        assert_eq!(
            session.last_dir.as_deref(),
            Some(dir.path().to_string_lossy().as_ref())
        );
    }

    #[test]
    fn an_old_session_without_new_fields_still_loads() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        std::fs::write(
            &path,
            "schema_version = 1\n[[recent]]\npath = \"/media/old.mkv\"\nsize = 4\n",
        )
        .unwrap();
        let session = Session::load(&path);
        assert_eq!(session.recent[0].path, "/media/old.mkv");
        assert_eq!(session.recent[0].duration, None);
        assert_eq!(session.last_dir, None);
    }

    #[test]
    fn an_old_session_without_bookmarks_still_loads_and_then_saves_them() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        std::fs::write(
            &path,
            "schema_version = 1\n[[recent]]\npath = \"/media/old.mkv\"\nsize = 4\n",
        )
        .unwrap();
        let mut session = Session::load(&path);
        assert_eq!(session.recent[0].path, "/media/old.mkv");
        assert!(session.bookmarks.is_empty());

        let clip = file(dir.path(), "clip.mkv", b"0123456789");
        assert_eq!(
            session.add_bookmark(&clip, 42.5, "scene"),
            crate::bookmarks::BookmarkAddOutcome::Added(0)
        );
        assert_eq!(session.bookmarks_for(&clip).len(), 1);
        session.save(&path).unwrap();
        let loaded = Session::load(&path);
        assert_eq!(loaded.bookmarks_for(&clip), session.bookmarks_for(&clip));
        assert_eq!(loaded.bookmarks_for(&clip)[0].note, "scene");
        assert!(loaded.bookmarks_for(&clip)[0].created > 0);
        // Removing through the path API empties the store again.
        let mut loaded = loaded;
        assert!(loaded.remove_bookmark(&clip, 0).is_some());
        assert!(loaded.bookmarks.is_empty());
    }

    #[test]
    fn a_corrupt_bookmarks_section_starts_the_session_empty() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        std::fs::write(
            &path,
            "schema_version = 1\n[bookmarks]\nfiles = \"not a table\"\n",
        )
        .unwrap();
        assert_eq!(Session::load(&path), Session::default());
        assert!(dir.path().join("session.toml.corrupt").exists());
    }

    #[test]
    fn clear_history_keeps_bookmarks() {
        let dir = tempdir().unwrap();
        let clip = file(dir.path(), "clip.mkv", b"0123456789");
        let mut session = Session::default();
        session.add_bookmark(&clip, 10.0, "keep me");
        session.clear_history();
        assert_eq!(session.bookmarks_for(&clip).len(), 1);
        assert!(session.clear_bookmarks_for(&clip));
        assert!(session.bookmarks.is_empty());
    }

    #[test]
    fn playlist_paths_round_trip_with_their_index() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        let mut session = Session::default();
        session.set_playlist(
            &[PathBuf::from("/media/a.mkv"), PathBuf::from("/media/b.mkv")],
            1,
        );
        assert_eq!(
            session.playlist_paths(),
            vec![PathBuf::from("/media/a.mkv"), PathBuf::from("/media/b.mkv")]
        );
        session.save(&path).unwrap();
        let loaded = Session::load(&path);
        assert_eq!(loaded.playlist_paths(), session.playlist_paths());
        assert_eq!(loaded.playlist_index, 1);
    }

    #[test]
    fn geometry_sanitized_clamps_size_and_position() {
        let geometry = WindowGeometry {
            x: -99_999,
            y: 40_000,
            width: 100.0,
            height: 50.0,
            maximized: false,
        }
        .sanitized();
        assert_eq!(geometry.width, 360.0);
        assert_eq!(geometry.height, 260.0);
        assert_eq!(geometry.x, -32_767);
        assert_eq!(geometry.y, 32_767);
    }

    #[test]
    fn geometry_sanitized_replaces_non_finite_and_huge_values() {
        let geometry = WindowGeometry {
            x: 10,
            y: 20,
            width: f32::NAN,
            height: f32::INFINITY,
            maximized: false,
        }
        .sanitized();
        assert_eq!((geometry.width, geometry.height), (1280.0, 720.0));

        let huge = WindowGeometry {
            x: 0,
            y: 0,
            width: 1e9,
            height: 1e9,
            maximized: true,
        }
        .sanitized();
        assert_eq!((huge.width, huge.height), (16_384.0, 16_384.0));
        assert!(huge.maximized);
    }

    #[test]
    fn geometry_from_uses_inner_size_outer_position_and_maximized() {
        let geometry = geometry_from((1000.0, 700.0), Some((30.4, 59.6)), true);
        assert_eq!(
            geometry,
            WindowGeometry {
                x: 30,
                y: 60,
                width: 1000.0,
                height: 700.0,
                maximized: true,
            }
        );
        let geometry = geometry_from((1000.0, 700.0), None, false);
        assert_eq!((geometry.x, geometry.y), (0, 0));
        assert!(!geometry.maximized);
    }

    #[test]
    fn resume_rejects_non_finite_values() {
        let dir = tempdir().unwrap();
        let path = file(dir.path(), "clip.mkv", b"0123456789");
        let mut session = Session::default();
        session.update_resume(&path, 20.0, f64::INFINITY, 0);
        assert_eq!(session.resume_position(&path), None);
        session.update_resume(&path, f64::NAN, 90.0, 0);
        assert_eq!(session.resume_position(&path), None);
        session.update_resume(&path, -5.0, 90.0, 0);
        assert_eq!(session.resume_position(&path), None);
        assert_eq!(format_delay(f64::NAN), "0.0 s");
    }

    #[test]
    fn corrupt_session_is_preserved_beside_the_original() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        std::fs::write(&path, "not toml [[[\n").unwrap();
        assert_eq!(Session::load(&path), Session::default());
        let backup = dir.path().join("session.toml.corrupt");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "not toml [[[\n");
        // A second corrupt file does not overwrite the first preserved copy.
        std::fs::write(&path, "still bad [[[").unwrap();
        assert_eq!(Session::load(&path), Session::default());
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "not toml [[[\n");
    }

    #[test]
    fn oversized_session_is_rejected_without_reading_it_all() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.toml");
        std::fs::write(&path, vec![b'a'; SESSION_MAX_BYTES + 1]).unwrap();
        assert_eq!(Session::load(&path), Session::default());
        assert!(dir.path().join("session.toml.corrupt").exists());
    }

    #[test]
    fn eviction_drops_the_oldest_entries_not_the_first_paths() {
        let mut session = Session::default();
        for index in 0..(MAX_SYNC_ENTRIES + 2) {
            session.sync.insert(
                format!("/media/{index:04}.mkv"),
                SyncEntry {
                    audio_delay: 0.1,
                    sub_delay: 0.0,
                    size: 1,
                    modified: None,
                    // The lexicographically last paths are the oldest.
                    last_used: (MAX_SYNC_ENTRIES + 2 - index) as u64,
                },
            );
        }
        session.sanitize();
        assert_eq!(session.sync.len(), MAX_SYNC_ENTRIES);
        assert!(session.sync.contains_key("/media/0000.mkv"));
        assert!(!session
            .sync
            .contains_key(&format!("/media/{:04}.mkv", MAX_SYNC_ENTRIES + 1)));
    }

    #[test]
    fn save_debounce_fires_once_the_window_passes() {
        let start = Instant::now();
        let mut debounce = SaveDebounce::default();
        debounce.mark(start);
        assert!(debounce.pending());
        assert!(!debounce.ready(start));
        assert!(!debounce.ready(start + SAVE_DEBOUNCE - Duration::from_millis(1)));
        assert!(debounce.ready(start + SAVE_DEBOUNCE));
        debounce.clear();
        assert!(!debounce.pending());
        assert!(!debounce.ready(start + SAVE_DEBOUNCE));
    }
}
