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
) -> Result<(), crate::state::PlaybackError> {
    let first = paths.first().cloned().ok_or_else(|| {
        crate::state::PlaybackError::new(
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
}

pub fn action_for_key(key: egui::Key, modifiers: &egui::Modifiers) -> Option<Action> {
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
