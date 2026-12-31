use std::cmp::Ordering;
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "mpg", "mpeg", "ts", "m2ts", "mts", "flv", "wmv",
    "ogv", "3gp", "vob", "asf", "mp3", "flac", "ogg", "opus", "wav", "m4a", "m4b", "aac", "mka",
    "ac3", "dts", "wma", "ape", "wv", "alac", "aiff", "aif",
];
pub const PLAYLIST_EXTENSIONS: &[&str] = &["m3u", "m3u8"];

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            extensions
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

pub fn is_playlist_file(path: &Path) -> bool {
    has_extension(path, PLAYLIST_EXTENSIONS)
}

const MAX_PLAYLIST_BYTES: u64 = 4 * 1024 * 1024;

/// Read an M3U/M3U8 file; relative entries resolve against its directory.
/// `file://` entries are percent-decoded; on Unix non-UTF-8 entry bytes are
/// preserved instead of being mangled by a lossy conversion.
pub fn read_m3u(path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_PLAYLIST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_PLAYLIST_BYTES {
        return Err(format!(
            "{} is larger than {} MiB and is not a playlist.",
            path.display(),
            MAX_PLAYLIST_BYTES / (1024 * 1024)
        ));
    }
    let base = path.parent().unwrap_or_else(|| Path::new(""));
    let mut entries = Vec::new();
    for line in bytes.split(|byte| *byte == b'\n') {
        let line = trim_ascii(line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line));
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        let entry = m3u_entry_path(line);
        entries.push(if entry.is_absolute() {
            entry
        } else {
            base.join(entry)
        });
    }
    Ok(entries)
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while let Some((first, rest)) = bytes.split_first() {
        if first.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    while let Some((last, rest)) = bytes.split_last() {
        if last.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn m3u_entry_path(line: &[u8]) -> PathBuf {
    if let Some(rest) = strip_prefix_ignore_case(line, b"file://") {
        // `file:///path`, `file://localhost/path`; other hosts are not local
        // files, but keep the path part rather than failing the whole list.
        let path = match rest.iter().position(|byte| *byte == b'/') {
            Some(index) => &rest[index..],
            None => rest,
        };
        let decoded = percent_decode(path);
        // `file:///C:/...` on Windows names `C:\...`.
        #[cfg(windows)]
        let decoded = match decoded.as_slice() {
            [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => decoded[1..].to_vec(),
            _ => decoded,
        };
        return path_from_bytes(decoded);
    }
    path_from_bytes(line.to_vec())
}

fn strip_prefix_ignore_case<'a>(bytes: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    bytes
        .get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &bytes[prefix.len()..])
}

fn percent_decode(bytes: &[u8]) -> Vec<u8> {
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = if bytes[index] == b'%' && index + 2 < bytes.len() {
            match (
                (bytes[index + 1] as char).to_digit(16),
                (bytes[index + 2] as char).to_digit(16),
            ) {
                (Some(high), Some(low)) => Some((high * 16 + low) as u8),
                _ => None,
            }
        } else {
            None
        };
        if let Some(byte) = hex {
            decoded.push(byte);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    decoded
}

#[cfg(unix)]
fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
}

/// Write an M3U/M3U8 playlist atomically (temp file in the same folder, then
/// rename). Entries whose names contain a newline cannot be represented and
/// are skipped rather than corrupting the list.
pub fn write_m3u(path: &Path, entries: &[PathBuf]) -> Result<(), String> {
    use std::io::Write;
    let mut text = String::from("#EXTM3U\n");
    for entry in entries {
        let name = entry.to_string_lossy();
        if name.contains(['\n', '\r']) {
            log::warn!("playlist export: skipping entry with a newline in its name");
            continue;
        }
        text.push_str(&name);
        text.push('\n');
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp = parent.join(format!(
        ".cerium-playlist-{}-{stamp}.tmp",
        std::process::id()
    ));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|error| error.to_string())?;
        file.write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        drop(file);
        std::fs::rename(&temp, path).map_err(|error| error.to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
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

/// Supported media files beside `path`, sorted naturally by file name. The
/// opened path is always included; a missing or unreadable directory leaves it
/// alone.
pub fn directory_playlist(path: &Path) -> Vec<PathBuf> {
    let fallback = || vec![path.to_path_buf()];
    if !path.is_file() {
        return fallback();
    }
    let Some(parent) = path.parent() else {
        return fallback();
    };
    let directory = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let Ok(read_dir) = std::fs::read_dir(directory) else {
        return fallback();
    };
    let played_name = path.file_name();
    let mut opened_included = false;
    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.')
            || !has_extension(Path::new(&name), MEDIA_EXTENSIONS)
            || !entry.path().is_file()
        {
            continue;
        }
        if Some(name.as_os_str()) == played_name {
            opened_included = true;
        }
        entries.push(parent.join(name));
    }
    if !opened_included {
        entries.push(path.to_path_buf());
    }
    entries.sort_by(|a, b| {
        let a_raw = a.file_name();
        let b_raw = b.file_name();
        let a_name = a_raw.map(|name| name.to_string_lossy()).unwrap_or_default();
        let b_name = b_raw.map(|name| name.to_string_lossy()).unwrap_or_default();
        natural_cmp(&a_name, &b_name).then_with(|| a_raw.cmp(&b_raw))
    });
    entries
}

/// Build the initial queue for explicit open paths: one media file expands to
/// its directory, while explicit lists and playlists keep their entries.
pub fn resolve_open_paths(paths: Vec<PathBuf>) -> Result<(Vec<PathBuf>, usize), String> {
    let single_media = paths.len() == 1 && !is_playlist_file(&paths[0]);
    let expanded = expand_playlists(paths)?;
    if single_media {
        if let Some(path) = expanded.first() {
            let entries = directory_playlist(path);
            let index = entries
                .iter()
                .position(|entry| entry == path)
                .or_else(|| {
                    entries
                        .iter()
                        .position(|entry| entry.file_name() == path.file_name())
                })
                .unwrap_or(0);
            return Ok((entries, index));
        }
    }
    Ok((expanded, 0))
}

/// Case-insensitive natural order: runs of ASCII digits compare numerically,
/// other characters by lowercase order.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let a_start = i;
            let b_start = j;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let a_digits: String = a[a_start..i].iter().collect();
            let b_digits: String = b[b_start..j].iter().collect();
            let a_value = a_digits.trim_start_matches('0');
            let b_value = b_digits.trim_start_matches('0');
            let order = a_value
                .len()
                .cmp(&b_value.len())
                .then_with(|| a_value.cmp(b_value));
            if order != Ordering::Equal {
                return order;
            }
        } else {
            let order = a[i].cmp(&b[j]);
            if order != Ordering::Equal {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    // Compare what is left, not the total lengths: digit runs that compared
    // equal may have consumed different counts ("001" vs "1"), and total
    // length would call "001" equal to both "1aa" and "1ab" while those two
    // differ, breaking the strict weak ordering `sort_by` relies on.
    (a.len() - i)
        .cmp(&(b.len() - j))
        .then_with(|| a.len().cmp(&b.len()))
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
            // Removed the selected last entry: select the new last one.
            Some(_) => self.files.len().checked_sub(1),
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

    /// The next entry, wrapping to the first at the end (Loop Playlist).
    /// `None` only when the queue is empty.
    pub fn next_index_wrapping(&self) -> Option<usize> {
        let current = self.current?;
        if self.files.is_empty() {
            return None;
        }
        Some(if current + 1 < self.files.len() {
            current + 1
        } else {
            0
        })
    }

    /// The previous entry, wrapping to the last at the start.
    pub fn previous_index_wrapping(&self) -> Option<usize> {
        let current = self.current?;
        if self.files.is_empty() {
            return None;
        }
        Some(if current > 0 {
            current - 1
        } else {
            self.files.len() - 1
        })
    }

    pub fn advance(&mut self) -> Option<PathBuf> {
        let next = self.current.and_then(|c| c.checked_add(1))?;
        let path = self.files.get(next)?.clone();
        self.current = Some(next);
        Some(path)
    }

    /// Advance like [`Playlist::advance`], wrapping to the first entry at
    /// the end of the queue (Loop Playlist).
    pub fn advance_wrapping(&mut self) -> Option<PathBuf> {
        let next = self.next_index_wrapping()?;
        self.current = Some(next);
        self.files.get(next).cloned()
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
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("list.m3u");
        std::fs::write(
            &list,
            "\u{feff}#EXTM3U\r\n#EXTINF:12,First\r\nfirst.mp4\r\n\r\n/tmp/second.mp4\r\n",
        )
        .unwrap();
        let entries = read_m3u(&list).unwrap();
        assert_eq!(
            entries,
            &[
                dir.path().join("first.mp4"),
                PathBuf::from("/tmp/second.mp4")
            ]
        );

        let saved = dir.path().join("saved.m3u8");
        write_m3u(&saved, &entries).unwrap();
        assert_eq!(read_m3u(&saved).unwrap(), entries);

        let expanded = expand_playlists(vec![list]).unwrap();
        assert_eq!(expanded, entries);
    }

    #[test]
    fn m3u_decodes_file_urls_and_caps_the_read() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("urls.m3u");
        std::fs::write(
            &list,
            "#EXTM3U\nfile:///media/clip%20one.mkv\nfile://localhost/media/two.mkv\nrelative%20name.mkv\n",
        )
        .unwrap();
        assert_eq!(
            read_m3u(&list).unwrap(),
            &[
                PathBuf::from("/media/clip one.mkv"),
                PathBuf::from("/media/two.mkv"),
                dir.path().join("relative%20name.mkv"),
            ]
        );

        let huge = dir.path().join("huge.m3u");
        std::fs::write(&huge, vec![b'a'; (MAX_PLAYLIST_BYTES + 1) as usize]).unwrap();
        assert!(read_m3u(&huge).is_err());
    }

    #[test]
    fn write_m3u_skips_newline_names_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let saved = dir.path().join("saved.m3u8");
        write_m3u(
            &saved,
            &[
                PathBuf::from("/media/a.mkv"),
                PathBuf::from("/media/bad\nname.mkv"),
            ],
        )
        .unwrap();
        assert_eq!(read_m3u(&saved).unwrap(), &[PathBuf::from("/media/a.mkv")]);
        let leftovers: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 1);
    }

    #[test]
    fn natural_order_is_transitive_across_leading_zeros() {
        assert_eq!(natural_cmp("001", "1aa"), Ordering::Less);
        assert_eq!(natural_cmp("001", "1ab"), Ordering::Less);
        assert_eq!(natural_cmp("1aa", "1ab"), Ordering::Less);
        assert_eq!(natural_cmp("1", "001"), Ordering::Less);
        assert_eq!(natural_cmp("ep2", "ep10"), Ordering::Less);
        let mut names = vec!["1ab", "001", "1aa", "1", "01a"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["1", "001", "01a", "1aa", "1ab"]);
    }

    #[test]
    fn wrapping_neighbours_wrap_at_both_ends() {
        let mut p = Playlist::new();
        assert_eq!(p.next_index_wrapping(), None);
        assert_eq!(p.advance_wrapping(), None);
        for name in ["a.mkv", "b.mkv", "c.mkv"] {
            p.push(PathBuf::from(name));
        }
        assert_eq!(p.previous_index_wrapping(), Some(2));
        p.select(2);
        assert_eq!(p.next_index_wrapping(), Some(0));
        assert_eq!(p.advance_wrapping(), Some(PathBuf::from("a.mkv")));
        assert_eq!(p.index(), 0);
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

    #[test]
    fn directory_playlist_lists_media_files_in_natural_order() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "ep10.mp4",
            "ep2.mp4",
            "Clip.MKV",
            "theme.flac",
            ".hidden.mp3",
            "notes.txt",
        ] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/inner.mp4"), b"x").unwrap();
        std::fs::write(dir.path().join("list.m3u"), b"x").unwrap();

        let entries = directory_playlist(&dir.path().join("ep2.mp4"));
        assert_eq!(
            entries,
            vec![
                dir.path().join("Clip.MKV"),
                dir.path().join("ep2.mp4"),
                dir.path().join("ep10.mp4"),
                dir.path().join("theme.flac"),
            ]
        );
    }

    #[test]
    fn directory_playlist_includes_an_opened_file_outside_the_filter() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.mp4"), b"x").unwrap();
        std::fs::write(dir.path().join(".secret.mp4"), b"x").unwrap();
        std::fs::write(dir.path().join("clip.xyz"), b"x").unwrap();

        assert_eq!(
            directory_playlist(&dir.path().join(".secret.mp4")),
            vec![dir.path().join(".secret.mp4"), dir.path().join("a.mp4")]
        );
        assert_eq!(
            directory_playlist(&dir.path().join("clip.xyz")),
            vec![dir.path().join("a.mp4"), dir.path().join("clip.xyz")]
        );
    }

    #[test]
    fn directory_playlist_falls_back_to_the_opened_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.mp4"), b"x").unwrap();
        let missing = dir.path().join("missing.mp4");
        assert_eq!(directory_playlist(&missing), vec![missing]);
        assert_eq!(
            directory_playlist(dir.path()),
            vec![dir.path().to_path_buf()]
        );
    }

    #[cfg(unix)]
    #[test]
    fn directory_playlist_falls_back_when_the_directory_cannot_be_read() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clip.mp4");
        std::fs::write(&file, b"x").unwrap();
        std::fs::write(dir.path().join("other.mp4"), b"x").unwrap();
        let original = std::fs::metadata(dir.path()).unwrap().permissions();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o000)).unwrap();
        let unreadable = std::fs::read_dir(dir.path()).is_err();
        let entries = directory_playlist(&file);
        std::fs::set_permissions(dir.path(), original).unwrap();
        if unreadable {
            assert_eq!(entries, vec![file]);
        }
    }

    #[test]
    fn resolve_open_paths_scans_one_media_file_and_keeps_explicit_lists() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.mp4");
        let b = dir.path().join("b.mp4");
        let odd = dir.path().join("clip.xyz");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"x").unwrap();
        std::fs::write(&odd, b"x").unwrap();

        assert_eq!(
            resolve_open_paths(vec![b.clone()]).unwrap(),
            (vec![a.clone(), b.clone()], 1)
        );
        assert_eq!(
            resolve_open_paths(vec![odd.clone()]).unwrap(),
            (vec![a.clone(), b.clone(), odd], 2)
        );
        assert_eq!(
            resolve_open_paths(vec![b.clone(), a.clone()]).unwrap(),
            (vec![b, a], 0)
        );
        assert_eq!(resolve_open_paths(Vec::new()).unwrap(), (Vec::new(), 0));
    }

    #[test]
    fn resolve_open_paths_does_not_scan_a_playlist_file() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.mp4");
        std::fs::write(&first, b"x").unwrap();
        std::fs::write(dir.path().join("second.mp4"), b"x").unwrap();
        let list = dir.path().join("one.m3u");
        std::fs::write(&list, "first.mp4\n").unwrap();

        assert_eq!(resolve_open_paths(vec![list]).unwrap(), (vec![first], 0));
    }
}
