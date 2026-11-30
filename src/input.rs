use crate::player::Player;
use crate::playlist::Playlist;
use crate::state::PlaybackState;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: cerium [options] [files…]

Options:
  -h, --help       Show this help and exit
  -V, --version    Show the version and exit
      --fullscreen Start fullscreen
      --no-resume  Do not restore the saved position
      --           Treat every later argument as a file";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub files: Vec<PathBuf>,
    pub fullscreen: bool,
    pub no_resume: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Run(Args),
    Help,
    Version,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Outcome, String> {
        let mut parsed = Args::default();
        let mut files_only = false;
        for arg in args.into_iter().skip(1) {
            if !files_only && arg == "--" {
                files_only = true;
            } else if !files_only && arg.starts_with('-') && arg != "-" {
                match arg.as_str() {
                    "-h" | "--help" => return Ok(Outcome::Help),
                    "-V" | "--version" => return Ok(Outcome::Version),
                    "--fullscreen" => parsed.fullscreen = true,
                    "--no-resume" => parsed.no_resume = true,
                    _ => return Err(format!("unknown option: {arg}")),
                }
            } else {
                parsed.files.push(PathBuf::from(arg));
            }
        }
        Ok(Outcome::Run(parsed))
    }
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
    Stop,
    SeekBack,
    SeekForward,
    SeekFineBack,
    SeekFineForward,
    SeekStart,
    SeekEnd,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    ToggleFullscreen,
    Loop,
    SpeedUp,
    SpeedDown,
    SpeedReset,
    FrameStep,
    FrameBack,
    ChapterPrev,
    ChapterNext,
    SubtitlesToggle,
    Back,
    Quit,
    OpenFile,
}

pub fn action_for_key(key: egui::Key, modifiers: &egui::Modifiers) -> Option<Action> {
    if modifiers.ctrl && !modifiers.alt && !modifiers.shift && key == egui::Key::O {
        return Some(Action::OpenFile);
    }
    if modifiers.ctrl && !modifiers.alt && !modifiers.shift {
        return match key {
            egui::Key::ArrowLeft => Some(Action::ChapterPrev),
            egui::Key::ArrowRight => Some(Action::ChapterNext),
            _ => None,
        };
    }
    if modifiers.ctrl || modifiers.alt || modifiers.command {
        return None;
    }
    if modifiers.shift {
        return match key {
            egui::Key::ArrowLeft => Some(Action::SeekFineBack),
            egui::Key::ArrowRight => Some(Action::SeekFineForward),
            _ => None,
        };
    }
    match key {
        egui::Key::Space => Some(Action::TogglePlay),
        egui::Key::S => Some(Action::Stop),
        egui::Key::ArrowLeft => Some(Action::SeekBack),
        egui::Key::ArrowRight => Some(Action::SeekForward),
        egui::Key::Home => Some(Action::SeekStart),
        egui::Key::End => Some(Action::SeekEnd),
        egui::Key::ArrowUp => Some(Action::VolumeUp),
        egui::Key::ArrowDown => Some(Action::VolumeDown),
        egui::Key::M => Some(Action::ToggleMute),
        egui::Key::V => Some(Action::SubtitlesToggle),
        egui::Key::F => Some(Action::ToggleFullscreen),
        egui::Key::L => Some(Action::Loop),
        egui::Key::CloseBracket => Some(Action::SpeedUp),
        egui::Key::OpenBracket => Some(Action::SpeedDown),
        egui::Key::Backspace => Some(Action::SpeedReset),
        egui::Key::Period => Some(Action::FrameStep),
        egui::Key::Comma => Some(Action::FrameBack),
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
        assert_eq!(
            action_for_key(egui::Key::V, &egui::Modifiers::NONE),
            Some(Action::SubtitlesToggle)
        );
        assert_eq!(action_for_key(egui::Key::Q, &egui::Modifiers::CTRL), None);
    }

    fn parse(args: &[&str]) -> Result<Outcome, String> {
        Args::parse(std::iter::once("cerium".to_string()).chain(args.iter().map(|a| a.to_string())))
    }

    fn run(args: &[&str]) -> Args {
        match parse(args).unwrap() {
            Outcome::Run(args) => args,
            other => panic!("expected Run, got {other:?}"),
        }
    }

    #[test]
    fn args_accept_several_files_in_order() {
        let args = run(&["a.mkv", "b.mp4"]);
        assert_eq!(
            args.files,
            vec![PathBuf::from("a.mkv"), PathBuf::from("b.mp4")]
        );
        assert!(!args.fullscreen);
        assert!(!args.no_resume);
    }

    #[test]
    fn args_accept_the_flags() {
        let args = run(&["--fullscreen", "--no-resume", "clip.mkv"]);
        assert!(args.fullscreen);
        assert!(args.no_resume);
        assert_eq!(args.files, vec![PathBuf::from("clip.mkv")]);
    }

    #[test]
    fn args_double_dash_keeps_dashed_file_names() {
        let args = run(&["--", "-weird.mkv"]);
        assert_eq!(args.files, vec![PathBuf::from("-weird.mkv")]);
    }

    #[test]
    fn args_help_and_version_are_outcomes() {
        assert_eq!(parse(&["--help"]).unwrap(), Outcome::Help);
        assert_eq!(parse(&["-h"]).unwrap(), Outcome::Help);
        assert_eq!(parse(&["--version"]).unwrap(), Outcome::Version);
        assert_eq!(parse(&["-V"]).unwrap(), Outcome::Version);
        assert!(USAGE.contains("--fullscreen"));
        assert!(USAGE.contains("--no-resume"));
    }

    #[test]
    fn args_reject_an_unknown_option_by_name() {
        let error = parse(&["--wat"]).unwrap_err();
        assert!(error.contains("--wat"), "{error}");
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
    fn action_for_key_maps_transport_additions() {
        assert_eq!(
            action_for_key(egui::Key::S, &egui::Modifiers::NONE),
            Some(Action::Stop)
        );
        assert_eq!(
            action_for_key(egui::Key::L, &egui::Modifiers::NONE),
            Some(Action::Loop)
        );
        assert_eq!(
            action_for_key(egui::Key::Period, &egui::Modifiers::NONE),
            Some(Action::FrameStep)
        );
        assert_eq!(
            action_for_key(egui::Key::Comma, &egui::Modifiers::NONE),
            Some(Action::FrameBack)
        );
        assert_eq!(
            action_for_key(egui::Key::CloseBracket, &egui::Modifiers::NONE),
            Some(Action::SpeedUp)
        );
        assert_eq!(
            action_for_key(egui::Key::Home, &egui::Modifiers::NONE),
            Some(Action::SeekStart)
        );
        assert_eq!(
            action_for_key(egui::Key::ArrowLeft, &egui::Modifiers::SHIFT),
            Some(Action::SeekFineBack)
        );
        assert_eq!(
            action_for_key(egui::Key::ArrowRight, &egui::Modifiers::SHIFT),
            Some(Action::SeekFineForward)
        );
        assert_eq!(
            action_for_key(egui::Key::ArrowLeft, &egui::Modifiers::CTRL),
            Some(Action::ChapterPrev)
        );
        assert_eq!(
            action_for_key(egui::Key::ArrowRight, &egui::Modifiers::CTRL),
            Some(Action::ChapterNext)
        );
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
