use crate::player::Player;
use crate::playlist::Playlist;
use crate::state::PlaybackState;
use std::path::PathBuf;

pub fn parse_args(args: impl Iterator<Item = String>) -> Vec<PathBuf> {
    args.skip(1)
        .filter(|arg| !arg.starts_with('-'))
        .map(PathBuf::from)
        .collect()
}

pub fn handle_dropped_files(
    paths: Vec<PathBuf>,
    player: &mut Player,
    playlist: &mut Playlist,
    state: &mut PlaybackState,
) -> Result<(), crate::state::CeriumError> {
    let first = paths.first().cloned().ok_or_else(|| {
        crate::state::CeriumError::new(
            crate::state::ErrorKind::Unsupported,
            "No files were dropped.",
        )
    })?;
    for path in paths {
        playlist.push(path);
    }
    if let Some(index) = playlist.entries().iter().position(|p| p == &first) {
        playlist.select(index);
    }
    player.load(&first, state)
}

/// Open picked or command-line files: replace the queue, play the first.
pub fn handle_open_files(
    paths: Vec<PathBuf>,
    player: &mut Player,
    playlist: &mut Playlist,
    state: &mut PlaybackState,
) -> Result<(), crate::state::CeriumError> {
    let Some(first) = paths.first().cloned() else {
        return Ok(());
    };
    playlist.replace(paths);
    player.load(&first, state)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Action {
    TogglePlay,
    SeekBack,
    SeekForward,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    ToggleFullscreen,
    Back,
    Quit,
    OpenFile,
}

pub fn action_for_key(key: egui::Key, modifiers: &egui::Modifiers) -> Option<Action> {
    if modifiers.ctrl && !modifiers.alt && !modifiers.shift && key == egui::Key::O {
        return Some(Action::OpenFile);
    }
    if modifiers.ctrl || modifiers.alt || modifiers.shift || modifiers.command {
        return None;
    }
    match key {
        egui::Key::Space => Some(Action::TogglePlay),
        egui::Key::ArrowLeft => Some(Action::SeekBack),
        egui::Key::ArrowRight => Some(Action::SeekForward),
        egui::Key::ArrowUp => Some(Action::VolumeUp),
        egui::Key::ArrowDown => Some(Action::VolumeDown),
        egui::Key::M => Some(Action::ToggleMute),
        egui::Key::F => Some(Action::ToggleFullscreen),
        egui::Key::Escape => Some(Action::Back),
        egui::Key::Q => Some(Action::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_for_key_maps_main_shortcuts() {
        assert_eq!(
            action_for_key(egui::Key::Space, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );
        assert_eq!(
            action_for_key(egui::Key::F, &egui::Modifiers::NONE),
            Some(Action::ToggleFullscreen)
        );
        assert_eq!(action_for_key(egui::Key::Q, &egui::Modifiers::CTRL), None);
    }

    #[test]
    fn parse_args_returns_existing_paths() {
        let paths = parse_args(["pakhsh".into(), "a.mkv".into()].into_iter());
        assert_eq!(paths, vec![std::path::PathBuf::from("a.mkv")]);
    }

    #[test]
    fn open_files_replaces_the_playlist_and_loads_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.mp4");
        std::fs::write(&first, b"not decoded by this test").unwrap();
        let mut player = Player::new().unwrap();
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("old.mkv"));
        let mut state = PlaybackState::default();
        handle_open_files(
            vec![first.clone(), PathBuf::from("second.mp4")],
            &mut player,
            &mut playlist,
            &mut state,
        )
        .unwrap();
        assert_eq!(playlist.len(), 2);
        assert_eq!(playlist.current(), Some(first.as_path()));
        assert_eq!(state.pending_path.as_deref(), Some(first.as_path()));
    }

    #[test]
    fn open_files_with_no_paths_changes_nothing() {
        let mut player = Player::new().unwrap();
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("old.mkv"));
        let mut state = PlaybackState::default();
        handle_open_files(Vec::new(), &mut player, &mut playlist, &mut state).unwrap();
        assert_eq!(playlist.current(), Some(std::path::Path::new("old.mkv")));
    }

    #[test]
    fn action_for_key_maps_open_file() {
        assert_eq!(
            action_for_key(egui::Key::O, &egui::Modifiers::CTRL),
            Some(Action::OpenFile)
        );
    }

    #[test]
    fn action_for_key_maps_fullscreen_and_play() {
        assert_eq!(
            action_for_key(egui::Key::Space, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );
        assert_eq!(
            action_for_key(egui::Key::F, &egui::Modifiers::NONE),
            Some(Action::ToggleFullscreen)
        );
        assert_eq!(
            action_for_key(egui::Key::Escape, &egui::Modifiers::NONE),
            Some(Action::Back)
        );
    }
}
