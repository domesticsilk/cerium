use std::path::{Path, PathBuf};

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

    pub fn current(&self) -> Option<&Path> {
        self.current
            .and_then(|i| self.files.get(i))
            .map(PathBuf::as_path)
    }

    pub fn index(&self) -> usize {
        self.current.unwrap_or(0)
    }

    pub fn advance(&mut self) -> Option<PathBuf> {
        let next = self.current.and_then(|c| c.checked_add(1))?;
        let path = self.files.get(next)?.clone();
        self.current = Some(next);
        Some(path)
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
    fn playlist_advances_without_wrapping() {
        let mut p = Playlist::new();
        p.push(PathBuf::from("a.mkv"));
        p.push(PathBuf::from("b.mkv"));
        assert_eq!(p.advance(), Some(PathBuf::from("b.mkv")));
        assert_eq!(p.advance(), None);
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
