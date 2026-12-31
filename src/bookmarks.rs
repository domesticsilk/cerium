//! Persistent per-file scene bookmarks, stored inside the session file.
//!
//! A bookmark set belongs to one exact file identity — canonical path plus
//! size and modification time, the same identity resume positions and sync
//! delays use. If the file at that path is replaced, its old bookmarks are
//! not shown for the new content and are discarded on the next add.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::session::{modified_secs, now_secs, path_key};

pub const MAX_BOOKMARKS_PER_FILE: usize = 200;
pub const MAX_BOOKMARK_FILES: usize = 500;
pub const MAX_BOOKMARKS_TOTAL: usize = 2_000;
pub const MAX_BOOKMARK_NOTE_CHARS: usize = 200;
/// Adding within this distance of an existing bookmark updates it instead
/// of creating a near-duplicate.
pub const BOOKMARK_DEDUPE_SECONDS: f64 = 0.5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    /// Position in seconds from the start of the file.
    pub position: f64,
    #[serde(default)]
    pub note: String,
    /// Creation time in seconds since the Unix epoch.
    #[serde(default)]
    pub created: i64,
}

/// The identity bookmarks are stored under. Derive it once when a file
/// opens and keep it for rendering; deriving canonicalizes and stats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkKey {
    pub path: String,
    pub size: u64,
    pub modified: Option<u64>,
}

impl BookmarkKey {
    pub fn from_path(path: &Path) -> Option<Self> {
        let canonical = std::fs::canonicalize(path).ok()?;
        let metadata = std::fs::metadata(&canonical).ok()?;
        Some(Self {
            path: path_key(&canonical),
            size: metadata.len(),
            modified: modified_secs(&metadata),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookmarkStore {
    files: BTreeMap<String, BookmarkFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct BookmarkFile {
    size: u64,
    #[serde(default)]
    modified: Option<u64>,
    /// When this file's bookmarks last changed; the oldest files are
    /// evicted first once the store hits its file cap.
    #[serde(default)]
    last_used: u64,
    #[serde(default)]
    bookmarks: Vec<Bookmark>,
}

impl BookmarkFile {
    fn matches(&self, key: &BookmarkKey) -> bool {
        self.size == key.size && self.modified == key.modified
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookmarkAddOutcome {
    /// A new bookmark, at this index in the file's sorted list.
    Added(usize),
    /// An existing bookmark within [`BOOKMARK_DEDUPE_SECONDS`] was updated,
    /// at this index.
    Updated(usize),
    /// Invalid position, or a cap is full. Nothing changed.
    Rejected,
}

fn sanitize_note(note: &str) -> String {
    let cleaned: String = note
        .trim()
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .take(MAX_BOOKMARK_NOTE_CHARS)
        .collect();
    cleaned.trim_end().to_string()
}

/// Millisecond precision keeps the session file tidy; `None` for positions
/// that cannot be a scene.
fn sanitize_position(position: f64) -> Option<f64> {
    if position.is_finite() && position >= 0.0 {
        Some((position * 1000.0).round() / 1000.0)
    } else {
        None
    }
}

impl BookmarkStore {
    /// The file's bookmarks, sorted by position. Empty when the file has
    /// none, or when the stored set belongs to different content at the
    /// same path.
    pub fn for_file(&self, key: &BookmarkKey) -> &[Bookmark] {
        match self.files.get(&key.path) {
            Some(file) if file.matches(key) => &file.bookmarks,
            _ => &[],
        }
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn bookmark_count(&self) -> usize {
        self.files.values().map(|file| file.bookmarks.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Add a bookmark, or update the note of one within
    /// [`BOOKMARK_DEDUPE_SECONDS`]. An empty note never erases an existing
    /// one, so a quick-add beside a noted bookmark is harmless; the
    /// original position and creation time are kept on update.
    pub fn add(&mut self, key: &BookmarkKey, position: f64, note: &str) -> BookmarkAddOutcome {
        let now = now_secs();
        self.add_at(
            key,
            position,
            note,
            i64::try_from(now).unwrap_or(i64::MAX),
            now,
        )
    }

    fn add_at(
        &mut self,
        key: &BookmarkKey,
        position: f64,
        note: &str,
        created: i64,
        now: u64,
    ) -> BookmarkAddOutcome {
        let Some(position) = sanitize_position(position) else {
            return BookmarkAddOutcome::Rejected;
        };
        let note = sanitize_note(note);
        // Bookmarks of replaced content at this path are unreachable;
        // drop them rather than letting them shadow the new file.
        if self
            .files
            .get(&key.path)
            .is_some_and(|file| !file.matches(key))
        {
            self.files.remove(&key.path);
        }
        let total = self.bookmark_count();
        if let Some(file) = self.files.get_mut(&key.path) {
            if let Some((index, _)) = nearest(&file.bookmarks, position) {
                if !note.is_empty() {
                    file.bookmarks[index].note = note;
                }
                file.last_used = now;
                return BookmarkAddOutcome::Updated(index);
            }
            if file.bookmarks.len() >= MAX_BOOKMARKS_PER_FILE || total >= MAX_BOOKMARKS_TOTAL {
                return BookmarkAddOutcome::Rejected;
            }
            let index = file
                .bookmarks
                .partition_point(|bookmark| bookmark.position < position);
            file.bookmarks.insert(
                index,
                Bookmark {
                    position,
                    note,
                    created: created.max(0),
                },
            );
            file.last_used = now;
            return BookmarkAddOutcome::Added(index);
        }
        if total >= MAX_BOOKMARKS_TOTAL {
            return BookmarkAddOutcome::Rejected;
        }
        while self.files.len() >= MAX_BOOKMARK_FILES {
            if !self.evict_oldest_file() {
                break;
            }
        }
        self.files.insert(
            key.path.clone(),
            BookmarkFile {
                size: key.size,
                modified: key.modified,
                last_used: now,
                bookmarks: vec![Bookmark {
                    position,
                    note,
                    created: created.max(0),
                }],
            },
        );
        BookmarkAddOutcome::Added(0)
    }

    /// Remove by index into the sorted list from [`Self::for_file`].
    pub fn remove(&mut self, key: &BookmarkKey, index: usize) -> Option<Bookmark> {
        let file = self.files.get_mut(&key.path)?;
        if !file.matches(key) || index >= file.bookmarks.len() {
            return None;
        }
        let removed = file.bookmarks.remove(index);
        file.last_used = now_secs();
        if file.bookmarks.is_empty() {
            self.files.remove(&key.path);
        }
        Some(removed)
    }

    /// Remove the bookmark nearest `position`, if one is within
    /// [`BOOKMARK_DEDUPE_SECONDS`] — for clicks on a seekbar marker.
    pub fn remove_near(&mut self, key: &BookmarkKey, position: f64) -> Option<Bookmark> {
        let position = sanitize_position(position)?;
        let file = self.files.get(&key.path)?;
        if !file.matches(key) {
            return None;
        }
        let (index, _) = nearest(&file.bookmarks, position)?;
        self.remove(key, index)
    }

    /// Drop every bookmark stored under this path, including a stale set
    /// from replaced content. Returns whether anything was stored.
    pub fn clear_file(&mut self, key: &BookmarkKey) -> bool {
        self.files.remove(&key.path).is_some()
    }

    pub fn clear(&mut self) {
        self.files.clear();
    }

    fn evict_oldest_file(&mut self) -> bool {
        let oldest = self
            .files
            .iter()
            .min_by_key(|(_, file)| file.last_used)
            .map(|(path, _)| path.clone());
        match oldest {
            Some(path) => self.files.remove(&path).is_some(),
            None => false,
        }
    }

    /// Bound and clean every set, so a hand-edited or long-lived session
    /// can never grow past the load cap and wipe itself on the next start.
    pub(crate) fn sanitize(&mut self) {
        for file in self.files.values_mut() {
            file.bookmarks
                .retain_mut(|bookmark| match sanitize_position(bookmark.position) {
                    Some(position) => {
                        bookmark.position = position;
                        bookmark.note = sanitize_note(&bookmark.note);
                        bookmark.created = bookmark.created.max(0);
                        true
                    }
                    None => false,
                });
            file.bookmarks
                .sort_by(|a, b| a.position.total_cmp(&b.position));
            let mut deduped: Vec<Bookmark> = Vec::with_capacity(file.bookmarks.len());
            for bookmark in file.bookmarks.drain(..) {
                match deduped.last_mut() {
                    Some(kept) if bookmark.position - kept.position <= BOOKMARK_DEDUPE_SECONDS => {
                        if kept.note.is_empty() {
                            kept.note = bookmark.note;
                        }
                        if bookmark.created > 0
                            && (kept.created == 0 || bookmark.created < kept.created)
                        {
                            kept.created = bookmark.created;
                        }
                    }
                    _ => deduped.push(bookmark),
                }
            }
            deduped.truncate(MAX_BOOKMARKS_PER_FILE);
            file.bookmarks = deduped;
        }
        self.files.retain(|_, file| !file.bookmarks.is_empty());
        // Evict whole files, oldest first, until both caps hold. One file
        // holds at most MAX_BOOKMARKS_PER_FILE, so this always terminates
        // under the total cap.
        while self.files.len() > MAX_BOOKMARK_FILES || self.bookmark_count() > MAX_BOOKMARKS_TOTAL {
            if !self.evict_oldest_file() {
                break;
            }
        }
    }
}

/// Index and distance of the closest bookmark, when within dedupe range.
fn nearest(bookmarks: &[Bookmark], position: f64) -> Option<(usize, f64)> {
    bookmarks
        .iter()
        .enumerate()
        .map(|(index, bookmark)| (index, (bookmark.position - position).abs()))
        .filter(|(_, distance)| *distance <= BOOKMARK_DEDUPE_SECONDS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(path: &str) -> BookmarkKey {
        BookmarkKey {
            path: path.to_string(),
            size: 100,
            modified: Some(7),
        }
    }

    fn positions(store: &BookmarkStore, key: &BookmarkKey) -> Vec<f64> {
        store
            .for_file(key)
            .iter()
            .map(|bookmark| bookmark.position)
            .collect()
    }

    #[test]
    fn bookmarks_stay_sorted_by_position() {
        let mut store = BookmarkStore::default();
        let key = key("/media/clip.mkv");
        assert_eq!(
            store.add_at(&key, 90.0, "end", 10, 10),
            BookmarkAddOutcome::Added(0)
        );
        assert_eq!(
            store.add_at(&key, 10.0, "start", 11, 11),
            BookmarkAddOutcome::Added(0)
        );
        assert_eq!(
            store.add_at(&key, 45.25, "", 12, 12),
            BookmarkAddOutcome::Added(1)
        );
        assert_eq!(positions(&store, &key), vec![10.0, 45.25, 90.0]);
        assert_eq!(store.for_file(&key)[0].note, "start");
        assert_eq!(store.for_file(&key)[0].created, 11);
    }

    #[test]
    fn adding_within_half_a_second_updates_the_note() {
        let mut store = BookmarkStore::default();
        let key = key("/media/clip.mkv");
        store.add_at(&key, 30.0, "first", 10, 10);
        assert_eq!(
            store.add_at(&key, 30.5, "renamed", 99, 99),
            BookmarkAddOutcome::Updated(0)
        );
        assert_eq!(store.for_file(&key).len(), 1);
        // Position and creation time are the original bookmark's.
        assert_eq!(store.for_file(&key)[0].position, 30.0);
        assert_eq!(store.for_file(&key)[0].created, 10);
        assert_eq!(store.for_file(&key)[0].note, "renamed");
        // An empty note does not erase the existing one.
        assert_eq!(
            store.add_at(&key, 29.8, "  ", 100, 100),
            BookmarkAddOutcome::Updated(0)
        );
        assert_eq!(store.for_file(&key)[0].note, "renamed");
        // Just outside the window is a separate bookmark.
        assert_eq!(
            store.add_at(&key, 30.501, "nearby", 101, 101),
            BookmarkAddOutcome::Added(1)
        );
        assert_eq!(positions(&store, &key), vec![30.0, 30.501]);
    }

    #[test]
    fn invalid_positions_are_rejected() {
        let mut store = BookmarkStore::default();
        let key = key("/media/clip.mkv");
        for position in [f64::NAN, f64::INFINITY, -1.0] {
            assert_eq!(
                store.add_at(&key, position, "", 1, 1),
                BookmarkAddOutcome::Rejected
            );
        }
        assert!(store.is_empty());
        // Zero is a scene; sub-millisecond detail is rounded away.
        store.add_at(&key, 0.0, "", 1, 1);
        store.add_at(&key, 12.3456, "", 1, 1);
        assert_eq!(positions(&store, &key), vec![0.0, 12.346]);
    }

    #[test]
    fn notes_are_trimmed_cleaned_and_capped_by_characters() {
        let mut store = BookmarkStore::default();
        let key = key("/media/clip.mkv");
        store.add_at(&key, 1.0, "  line\nbreak\t", 1, 1);
        assert_eq!(store.for_file(&key)[0].note, "line break");
        let long = "é".repeat(MAX_BOOKMARK_NOTE_CHARS + 50);
        store.add_at(&key, 5.0, &long, 1, 1);
        assert_eq!(
            store.for_file(&key)[1].note.chars().count(),
            MAX_BOOKMARK_NOTE_CHARS
        );
    }

    #[test]
    fn the_per_file_cap_rejects_new_but_still_updates() {
        let mut store = BookmarkStore::default();
        let key = key("/media/clip.mkv");
        for index in 0..MAX_BOOKMARKS_PER_FILE {
            let outcome = store.add_at(&key, index as f64 * 2.0, "", 1, 1);
            assert!(matches!(outcome, BookmarkAddOutcome::Added(_)));
        }
        assert_eq!(
            store.add_at(&key, 10_000.0, "", 1, 1),
            BookmarkAddOutcome::Rejected
        );
        assert_eq!(
            store.add_at(&key, 0.25, "still editable", 1, 1),
            BookmarkAddOutcome::Updated(0)
        );
        assert_eq!(store.for_file(&key).len(), MAX_BOOKMARKS_PER_FILE);
    }

    #[test]
    fn the_file_cap_evicts_the_least_recently_touched_file() {
        let mut store = BookmarkStore::default();
        for index in 0..MAX_BOOKMARK_FILES {
            let key = key(&format!("/media/{index:04}.mkv"));
            // The lexicographically last paths are the oldest.
            store.add_at(&key, 1.0, "", 1, (MAX_BOOKMARK_FILES - index) as u64);
        }
        let fresh = key("/media/fresh.mkv");
        store.add_at(&fresh, 1.0, "", 1, u64::MAX);
        assert_eq!(store.file_count(), MAX_BOOKMARK_FILES);
        assert_eq!(store.for_file(&fresh).len(), 1);
        assert!(store
            .for_file(&key(&format!("/media/{:04}.mkv", MAX_BOOKMARK_FILES - 1)))
            .is_empty());
        assert_eq!(store.for_file(&key("/media/0000.mkv")).len(), 1);
    }

    #[test]
    fn remove_and_clear_drop_the_file_entry_when_empty() {
        let mut store = BookmarkStore::default();
        let key = key("/media/clip.mkv");
        store.add_at(&key, 10.0, "a", 1, 1);
        store.add_at(&key, 20.0, "b", 1, 1);
        store.add_at(&key, 30.0, "c", 1, 1);
        assert_eq!(store.remove(&key, 3), None);
        assert_eq!(store.remove(&key, 1).map(|b| b.note), Some("b".to_string()));
        assert_eq!(
            store.remove_near(&key, 30.4).map(|b| b.note),
            Some("c".to_string())
        );
        assert_eq!(store.remove_near(&key, 25.0), None);
        assert_eq!(positions(&store, &key), vec![10.0]);
        assert!(store.clear_file(&key));
        assert!(!store.clear_file(&key));
        assert!(store.is_empty());
    }

    #[test]
    fn replaced_content_at_the_same_path_hides_and_loses_old_bookmarks() {
        let mut store = BookmarkStore::default();
        let old = key("/media/clip.mkv");
        store.add_at(&old, 10.0, "old scene", 1, 1);
        let new = BookmarkKey {
            size: 200,
            ..old.clone()
        };
        assert!(store.for_file(&new).is_empty());
        assert_eq!(store.remove(&new, 0), None);
        // Adding for the new content discards the stale set.
        store.add_at(&new, 5.0, "new scene", 2, 2);
        assert_eq!(positions(&store, &new), vec![5.0]);
        assert!(store.for_file(&old).is_empty());
        assert_eq!(store.bookmark_count(), 1);
        // A different modification time is also different content.
        let retimed = BookmarkKey {
            modified: Some(8),
            ..new.clone()
        };
        assert!(store.for_file(&retimed).is_empty());
        assert!(store.clear_file(&retimed));
        assert!(store.is_empty());
    }

    #[test]
    fn store_round_trips_through_toml() {
        let mut store = BookmarkStore::default();
        let key = key("/media/فیلم.mkv");
        store.add_at(&key, 61.5, "صحنهٔ مهم", 1_700_000_000, 1_700_000_000);
        store.add_at(&key, 12.0, "", 1_700_000_100, 1_700_000_100);
        let text = toml::to_string_pretty(&store).unwrap();
        let loaded: BookmarkStore = toml::from_str(&text).unwrap();
        assert_eq!(loaded, store);
        assert_eq!(positions(&loaded, &key), vec![12.0, 61.5]);
    }

    #[test]
    fn sanitize_sorts_dedupes_and_drops_unusable_entries() {
        let text = r#"
            [files."/media/clip.mkv"]
            size = 100
            modified = 7
            last_used = 3
            [[files."/media/clip.mkv".bookmarks]]
            position = 30.0
            [[files."/media/clip.mkv".bookmarks]]
            position = nan
            note = "broken"
            [[files."/media/clip.mkv".bookmarks]]
            position = 30.4
            note = "kept note"
            created = 5
            [[files."/media/clip.mkv".bookmarks]]
            position = -2.0
            [[files."/media/clip.mkv".bookmarks]]
            position = 10.0
            created = -9
            [files."/media/empty.mkv"]
            size = 1
        "#;
        let mut store: BookmarkStore = toml::from_str(text).unwrap();
        store.sanitize();
        let key = key("/media/clip.mkv");
        assert_eq!(positions(&store, &key), vec![10.0, 30.0]);
        assert_eq!(store.for_file(&key)[0].created, 0);
        assert_eq!(store.for_file(&key)[1].note, "kept note");
        assert_eq!(store.for_file(&key)[1].created, 5);
        assert_eq!(store.file_count(), 1);
    }

    #[test]
    fn sanitize_enforces_the_total_cap_by_evicting_oldest_files() {
        let mut store = BookmarkStore::default();
        // Fill the store to the total cap: 10 files x 200 bookmarks.
        for file_index in 0..11u64 {
            let key = key(&format!("/media/{file_index}.mkv"));
            for index in 0..MAX_BOOKMARKS_PER_FILE {
                store.add_at(&key, index as f64 * 2.0, "", 1, file_index);
            }
        }
        // add() itself refuses past the total cap, so build the over-cap
        // state the way a hand-edited file would: insert directly.
        assert_eq!(store.bookmark_count(), MAX_BOOKMARKS_TOTAL);
        let extra = key("/media/extra.mkv");
        store.files.insert(
            extra.path.clone(),
            BookmarkFile {
                size: extra.size,
                modified: extra.modified,
                last_used: u64::MAX,
                bookmarks: vec![Bookmark {
                    position: 1.0,
                    note: String::new(),
                    created: 1,
                }],
            },
        );
        store.sanitize();
        assert!(store.bookmark_count() <= MAX_BOOKMARKS_TOTAL);
        assert_eq!(store.for_file(&extra).len(), 1);
        assert!(store.for_file(&key("/media/0.mkv")).is_empty());
    }

    #[test]
    fn key_from_path_uses_canonical_path_and_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip.mkv");
        std::fs::write(&path, b"0123456789").unwrap();
        let key = BookmarkKey::from_path(&path).unwrap();
        assert_eq!(key.size, 10);
        assert!(key.modified.is_some());
        assert_eq!(key.path, path_key(&std::fs::canonicalize(&path).unwrap()));
        assert_eq!(BookmarkKey::from_path(&dir.path().join("gone.mkv")), None);
    }
}
