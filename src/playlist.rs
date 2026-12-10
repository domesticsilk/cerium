use std::path::{Path, PathBuf};

pub fn is_playlist_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("m3u") || extension.eq_ignore_ascii_case("m3u8")
    })
}

/// Read an M3U/M3U8 file; relative entries resolve against its directory.
pub fn read_m3u(path: &Path) -> Result<Vec<PathBuf>, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let base = path.parent().unwrap_or_else(|| Path::new(""));
    let mut entries = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let entry = PathBuf::from(line);
        entries.push(if entry.is_absolute() {
            entry
        } else {
            base.join(entry)
        });
    }
    Ok(entries)
}

pub fn write_m3u(path: &Path, entries: &[PathBuf]) -> Result<(), String> {
    let mut text = String::from("#EXTM3U\n");
    for entry in entries {
        text.push_str(&entry.to_string_lossy());
        text.push('\n');
    }
    std::fs::write(path, text).map_err(|error| error.to_string())
}

/// Replace M3U/M3U8 paths with their entries; other paths pass through.
pub fn expand_playlists(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let mut expanded = Vec::new();
    for path in paths {
        if !is_playlist_file(&path) {
            expanded.push(path);
            continue;
        }
        let entries = read_m3u(&path)?;
        if entries.is_empty() {
            return Err(format!("{} has no playable entries.", path.display()));
        }
        expanded.extend(entries);
    }
    Ok(expanded)
}

#[derive(Default)]
pub struct Playlist {
    files: Vec<PathBuf>,
    current: Option<usize>,
}

impl Playlist {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, path: PathBuf) {
        self.files.push(path);
        if self.current.is_none() {
            self.current = Some(0);
        }
    }

    pub fn replace(&mut self, paths: Vec<PathBuf>) {
        self.files = paths;
        self.current = if self.files.is_empty() { None } else { Some(0) };
    }

    pub fn restore(&mut self, paths: Vec<PathBuf>, index: usize) {
        self.replace(paths);
        if !self.files.is_empty() {
            self.current = Some(index.min(self.files.len() - 1));
        }
    }

    /// Remove `index`; when it was selected, return the path that now plays.
    pub fn remove_selected(&mut self, index: usize) -> Option<PathBuf> {
        if Some(index) != self.current {
            self.remove(index);
            return None;
        }
        self.remove(index)?;
        self.current().map(PathBuf::from)
    }

    pub fn remove(&mut self, index: usize) -> Option<PathBuf> {
        if index >= self.files.len() {
            return None;
        }
        let removed = self.files.remove(index);
        self.current = match self.current {
            Some(c) if c > index => Some(c - 1),
            Some(c) if c == index && index < self.files.len() => Some(index),
            Some(c) if c < index => Some(c),
            Some(_) if self.files.is_empty() => None,
            Some(_) => self.current.and_then(|c| c.checked_sub(1)),
            None => None,
        };
        Some(removed)
    }

    pub fn select(&mut self, index: usize) {
        if index < self.files.len() {
            self.current = Some(index);
        }
    }

    /// Move the selected entry by `delta`; the selection follows it.
    pub fn move_selected(&mut self, delta: isize) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        let Some(target) = current.checked_add_signed(delta) else {
            return false;
        };
        if target >= self.files.len() {
            return false;
        }
        let path = self.files.remove(current);
        self.files.insert(target, path);
        self.current = Some(target);
        true
    }

    /// Move the entry at `from` to `to`; the selection follows the moved entry.
    pub fn move_entry(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.files.len() || to >= self.files.len() {
            return false;
        }
        let path = self.files.remove(from);
        self.files.insert(to, path);
        self.current = self.current.map(|current| {
            if current == from {
                to
            } else if from < current && to >= current {
                current - 1
            } else if from > current && to <= current {
                current + 1
            } else {
                current
            }
        });
        true
    }

    pub fn current(&self) -> Option<&Path> {
        self.current
            .and_then(|i| self.files.get(i))
            .map(PathBuf::as_path)
    }

    pub fn index(&self) -> usize {
        self.current.unwrap_or(0)
    }

    /// The next entry in queue order; `None` at the end. Shuffle picks its
    /// own index, so this stays the honest linear neighbour.
    pub fn next_index(&self) -> Option<usize> {
        let next = self.current?.checked_add(1)?;
        (next < self.files.len()).then_some(next)
    }

    /// The previous entry in queue order; `None` at the first entry.
    pub fn previous_index(&self) -> Option<usize> {
        self.current?.checked_sub(1)
    }

    pub fn advance(&mut self) -> Option<PathBuf> {
        let next = self.current.and_then(|c| c.checked_add(1))?;
        let path = self.files.get(next)?.clone();
        self.current = Some(next);
        Some(path)
    }

    /// A random index other than the current one; `random` is caller-supplied
    /// so the pick is testable. `None` with fewer than two entries.
    pub fn shuffled_index(&self, random: u64) -> Option<usize> {
        let len = self.files.len();
        if len < 2 {
            return None;
        }
        let current = self.current.unwrap_or(0);
        let pick = (random % (len as u64 - 1)) as usize;
        Some(if pick >= current { pick + 1 } else { pick })
    }

    pub fn advance_shuffled(&mut self, random: u64) -> Option<PathBuf> {
        let next = self.shuffled_index(random)?;
        self.current = Some(next);
        self.files.get(next).cloned()
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn entries(&self) -> &[PathBuf] {
        &self.files
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn m3u_round_trips_and_resolves_relative_entries() {
        let dir = std::env::temp_dir().join(format!("cerium-m3u-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = dir.join("list.m3u");
        std::fs::write(
            &list,
            "\u{feff}#EXTM3U\r\n#EXTINF:12,First\r\nfirst.mp4\r\n\r\n/tmp/second.mp4\r\n",
        )
        .unwrap();
        let entries = read_m3u(&list).unwrap();
        assert_eq!(
            entries,
            &[dir.join("first.mp4"), PathBuf::from("/tmp/second.mp4")]
        );

        let saved = dir.join("saved.m3u8");
        write_m3u(&saved, &entries).unwrap();
        assert_eq!(read_m3u(&saved).unwrap(), entries);

        let expanded = expand_playlists(vec![list]).unwrap();
        assert_eq!(expanded, entries);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn next_and_previous_follow_queue_order_without_wrapping() {
        let mut p = Playlist::new();
        assert_eq!(p.next_index(), None);
        assert_eq!(p.previous_index(), None);

        for name in ["a.mp3", "b.mkv", "c.flac"] {
            p.push(PathBuf::from(name));
        }
        assert_eq!(p.next_index(), Some(1));
        assert_eq!(p.previous_index(), None);
        p.select(1);
        assert_eq!(p.next_index(), Some(2));
        assert_eq!(p.previous_index(), Some(0));
        p.select(2);
        assert_eq!(p.next_index(), None);
        assert_eq!(p.previous_index(), Some(1));

        // A mixed audio/video queue is still one queue.
        p.replace(vec![PathBuf::from("song.flac"), PathBuf::from("clip.mkv")]);
        assert_eq!(p.next_index(), Some(1));
    }

    #[test]
    fn playlist_advances_without_wrapping() {
        let mut p = Playlist::new();
        p.push(PathBuf::from("a.mkv"));
        p.push(PathBuf::from("b.mkv"));
        assert_eq!(p.advance(), Some(PathBuf::from("b.mkv")));
        assert_eq!(p.advance(), None);
    }

    #[test]
    fn moving_the_selection_reorders_and_follows_it() {
        let mut p = Playlist::new();
        for name in ["a.mkv", "b.mkv", "c.mkv"] {
            p.push(PathBuf::from(name));
        }
        p.select(1);
        assert!(p.move_selected(-1));
        assert_eq!(
            p.entries(),
            &[
                PathBuf::from("b.mkv"),
                PathBuf::from("a.mkv"),
                PathBuf::from("c.mkv")
            ]
        );
        assert_eq!(p.index(), 0);
        assert!(!p.move_selected(-1));
        assert!(p.move_selected(1));
        assert_eq!(p.index(), 1);
        assert!(!p.move_selected(5));

        let mut empty = Playlist::new();
        assert!(!empty.move_selected(1));
    }

    #[test]
    fn moving_an_entry_keeps_the_selection_on_the_same_file() {
        let mut p = Playlist::new();
        for name in ["a.mkv", "b.mkv", "c.mkv", "d.mkv"] {
            p.push(PathBuf::from(name));
        }
        p.select(0);
        assert!(p.move_entry(0, 2));
        assert_eq!(p.entries()[2], PathBuf::from("a.mkv"));
        assert_eq!(p.current(), Some(std::path::Path::new("a.mkv")));
        assert_eq!(p.index(), 2);

        // Moving another entry across the current one keeps the current file.
        assert!(p.move_entry(0, 3));
        assert_eq!(p.current(), Some(std::path::Path::new("a.mkv")));
        assert_eq!(p.index(), 1);

        assert!(!p.move_entry(1, 1));
        assert!(!p.move_entry(0, 9));
        assert!(!p.move_entry(9, 0));
    }

    #[test]
    fn shuffle_never_picks_the_current_entry() {
        let mut p = Playlist::new();
        for name in ["a.mkv", "b.mkv", "c.mkv"] {
            p.push(PathBuf::from(name));
        }
        p.select(1);
        // len 3: random % 2 picks one of the two others.
        assert_eq!(p.shuffled_index(0), Some(0));
        assert_eq!(p.shuffled_index(1), Some(2));
        assert_eq!(p.advance_shuffled(1), Some(PathBuf::from("c.mkv")));
        assert_eq!(p.index(), 2);
        assert_eq!(p.advance_shuffled(0), Some(PathBuf::from("a.mkv")));

        p.replace(vec![PathBuf::from("only.mkv")]);
        assert_eq!(p.advance_shuffled(7), None);
    }

    #[test]
    fn playlist_remove_updates_current() {
        let mut p = Playlist::new();
        p.push(PathBuf::from("a.mkv"));
        p.push(PathBuf::from("b.mkv"));
        assert_eq!(p.remove(0), Some(PathBuf::from("a.mkv")));
        assert_eq!(p.current(), Some(Path::new("b.mkv")));
    }

    #[test]
    fn replace_replaces_the_queue_and_selects_the_first() {
        let mut p = Playlist::new();
        p.push(PathBuf::from("old.mkv"));
        p.replace(vec![PathBuf::from("a.mkv"), PathBuf::from("b.mkv")]);
        assert_eq!(
            p.entries(),
            &[PathBuf::from("a.mkv"), PathBuf::from("b.mkv")]
        );
        assert_eq!(p.current(), Some(Path::new("a.mkv")));
    }

    #[test]
    fn restore_keeps_order_and_clamps_the_selected_index() {
        let mut p = Playlist::new();
        p.restore(
            vec![
                PathBuf::from("a.mkv"),
                PathBuf::from("b.mkv"),
                PathBuf::from("c.mkv"),
            ],
            1,
        );
        assert_eq!(
            p.entries(),
            &[
                PathBuf::from("a.mkv"),
                PathBuf::from("b.mkv"),
                PathBuf::from("c.mkv")
            ]
        );
        assert_eq!(p.current(), Some(Path::new("b.mkv")));

        p.restore(vec![PathBuf::from("a.mkv")], 99);
        assert_eq!(p.index(), 0);
        assert_eq!(p.current(), Some(Path::new("a.mkv")));

        p.restore(Vec::new(), 3);
        assert!(p.is_empty());
        assert_eq!(p.current(), None);
        assert_eq!(p.index(), 0);
    }

    #[test]
    fn removing_the_selected_item_returns_the_next_one() {
        let mut p = Playlist::new();
        p.restore(vec![PathBuf::from("a.mkv"), PathBuf::from("b.mkv")], 0);
        assert_eq!(p.remove_selected(0), Some(PathBuf::from("b.mkv")));
        assert_eq!(p.current(), Some(Path::new("b.mkv")));
        assert_eq!(p.remove_selected(0), None);
        assert_eq!(p.current(), None);

        p.restore(vec![PathBuf::from("a.mkv"), PathBuf::from("b.mkv")], 0);
        assert_eq!(p.remove_selected(1), None);
        assert_eq!(p.current(), Some(Path::new("a.mkv")));

        p.restore(vec![PathBuf::from("a.mkv"), PathBuf::from("b.mkv")], 1);
        assert_eq!(p.remove_selected(1), Some(PathBuf::from("a.mkv")));
        assert_eq!(p.current(), Some(Path::new("a.mkv")));
    }

    #[test]
    fn replace_with_nothing_clears_the_current() {
        let mut p = Playlist::new();
        p.push(PathBuf::from("old.mkv"));
        p.replace(Vec::new());
        assert!(p.is_empty());
        assert_eq!(p.current(), None);
    }
}
