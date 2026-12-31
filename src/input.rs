use crate::player::Player;
use crate::playlist::Playlist;
use crate::state::PlaybackState;
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: cerium [options] [files…]

Options:
  -h, --help       Show this help and exit
  -V, --version    Show the version and exit
      --fullscreen Start fullscreen
      --no-resume  Do not restore the saved position
      --gallery    Open the component gallery
      --x11        Run on XWayland (always-on-top on Wayland sessions)
      --           Treat every later argument as a file";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub files: Vec<PathBuf>,
    pub fullscreen: bool,
    pub no_resume: bool,
    pub gallery: bool,
    pub x11: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Run(Args),
    Help,
    Version,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Outcome, String> {
        Self::parse_os(args.into_iter().map(std::ffi::OsString::from))
    }

    /// Parse OS arguments without requiring UTF-8: file names on Unix may
    /// contain arbitrary bytes, and `std::env::args` would panic on them.
    pub fn parse_os(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Outcome, String> {
        let mut parsed = Args::default();
        let mut files_only = false;
        for arg in args.into_iter().skip(1) {
            let flag = if files_only {
                None
            } else {
                arg.to_str()
                    .filter(|text| text.starts_with('-') && *text != "-")
                    .map(str::to_string)
            };
            match flag.as_deref() {
                Some("--") => files_only = true,
                Some("-h" | "--help") => return Ok(Outcome::Help),
                Some("-V" | "--version") => return Ok(Outcome::Version),
                Some("--fullscreen") => parsed.fullscreen = true,
                Some("--no-resume") => parsed.no_resume = true,
                Some("--gallery") => parsed.gallery = true,
                Some("--x11") => parsed.x11 = true,
                Some(other) => return Err(format!("unknown option: {other}")),
                None => parsed.files.push(PathBuf::from(arg)),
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
    let paths: Vec<PathBuf> = expand(paths)?
        .into_iter()
        .filter(|path| !path.is_dir())
        .collect();
    let first = paths.first().cloned().ok_or_else(|| {
        crate::state::CeriumError::new(
            crate::state::ErrorKind::Unsupported,
            "No playable files were dropped.",
        )
    })?;
    // Load before mutating the queue, so a failed drop changes nothing.
    player.load(&first, state)?;
    for path in &paths {
        if !playlist.entries().contains(path) {
            playlist.push(path.clone());
        }
    }
    if let Some(index) = playlist.entries().iter().position(|p| p == &first) {
        playlist.select(index);
    }
    Ok(())
}

/// Open picked, recent or command-line paths: replace the queue with the
/// resolved entries and play the selected one.
pub fn handle_open_files(
    paths: Vec<PathBuf>,
    player: &mut Player,
    playlist: &mut Playlist,
    state: &mut PlaybackState,
) -> Result<(), crate::state::CeriumError> {
    let (paths, index) = crate::playlist::resolve_open_paths(paths).map_err(|detail| {
        crate::state::CeriumError::new(
            crate::state::ErrorKind::Unsupported,
            "The playlist could not be read.",
        )
        .with_detail(detail)
    })?;
    let Some(first) = paths.get(index).cloned() else {
        return Ok(());
    };
    // Load before replacing the queue, so a failed open keeps the old one.
    player.load(&first, state)?;
    playlist.restore(paths, index);
    Ok(())
}

fn expand(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>, crate::state::CeriumError> {
    crate::playlist::expand_playlists(paths).map_err(|detail| {
        crate::state::CeriumError::new(
            crate::state::ErrorKind::Unsupported,
            "The playlist could not be read.",
        )
        .with_detail(detail)
    })
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Action {
    TogglePlay,
    NextTrack,
    PreviousTrack,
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
    Shuffle,
    MovePlaylistUp,
    MovePlaylistDown,
    Rotate,
    FlipHorizontal,
    FlipVertical,
    SubtitleDelayEarlier,
    SubtitleDelayLater,
    AudioDelayEarlier,
    AudioDelayLater,
    LoopABStart,
    LoopABEnd,
    SpeedUp,
    SpeedDown,
    SpeedReset,
    SpeedToggle,
    FrameStep,
    FrameBack,
    ChapterPrev,
    ChapterNext,
    SubtitlesToggle,
    Screenshot,
    BookmarkAdd,
    Bookmarks,
    MediaInfo,
    Picture,
    Settings,
    CloseWindow,
    Back,
    Quit,
    OpenFile,
}

impl Action {
    pub const ALL: &'static [Action] = &[
        Self::TogglePlay,
        Self::NextTrack,
        Self::PreviousTrack,
        Self::Stop,
        Self::SeekBack,
        Self::SeekForward,
        Self::SeekFineBack,
        Self::SeekFineForward,
        Self::SeekStart,
        Self::SeekEnd,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::ToggleMute,
        Self::ToggleFullscreen,
        Self::Loop,
        Self::Shuffle,
        Self::MovePlaylistUp,
        Self::MovePlaylistDown,
        Self::Rotate,
        Self::FlipHorizontal,
        Self::FlipVertical,
        Self::SubtitleDelayEarlier,
        Self::SubtitleDelayLater,
        Self::AudioDelayEarlier,
        Self::AudioDelayLater,
        Self::LoopABStart,
        Self::LoopABEnd,
        Self::SpeedUp,
        Self::SpeedDown,
        Self::SpeedReset,
        Self::SpeedToggle,
        Self::FrameStep,
        Self::FrameBack,
        Self::ChapterPrev,
        Self::ChapterNext,
        Self::SubtitlesToggle,
        Self::Screenshot,
        Self::BookmarkAdd,
        Self::Bookmarks,
        Self::MediaInfo,
        Self::Picture,
        Self::Settings,
        Self::CloseWindow,
        Self::Back,
        Self::Quit,
        Self::OpenFile,
    ];

    pub fn config_name(self) -> &'static str {
        match self {
            Self::TogglePlay => "play_pause",
            Self::NextTrack => "next_track",
            Self::PreviousTrack => "previous_track",
            Self::Stop => "stop",
            Self::SeekBack => "seek_back",
            Self::SeekForward => "seek_forward",
            Self::SeekFineBack => "seek_fine_back",
            Self::SeekFineForward => "seek_fine_forward",
            Self::SeekStart => "seek_start",
            Self::SeekEnd => "seek_end",
            Self::VolumeUp => "volume_up",
            Self::VolumeDown => "volume_down",
            Self::ToggleMute => "mute",
            Self::ToggleFullscreen => "fullscreen",
            Self::Loop => "loop",
            Self::Shuffle => "shuffle",
            Self::MovePlaylistUp => "playlist_up",
            Self::MovePlaylistDown => "playlist_down",
            Self::Rotate => "rotate",
            Self::FlipHorizontal => "flip_horizontal",
            Self::FlipVertical => "flip_vertical",
            Self::SubtitleDelayEarlier => "subtitle_delay_earlier",
            Self::SubtitleDelayLater => "subtitle_delay_later",
            Self::AudioDelayEarlier => "audio_delay_earlier",
            Self::AudioDelayLater => "audio_delay_later",
            Self::LoopABStart => "loop_ab_start",
            Self::LoopABEnd => "loop_ab_end",
            Self::SpeedUp => "speed_up",
            Self::SpeedDown => "speed_down",
            Self::SpeedReset => "speed_reset",
            Self::SpeedToggle => "speed_toggle",
            Self::FrameStep => "frame_step",
            Self::FrameBack => "frame_back",
            Self::ChapterPrev => "chapter_prev",
            Self::ChapterNext => "chapter_next",
            Self::SubtitlesToggle => "subtitles_toggle",
            Self::Screenshot => "screenshot",
            Self::BookmarkAdd => "bookmark_add",
            Self::Bookmarks => "bookmarks",
            Self::MediaInfo => "media_info",
            Self::Picture => "picture",
            Self::Settings => "settings",
            Self::CloseWindow => "close_window",
            Self::Back => "exit_fullscreen",
            Self::Quit => "quit",
            Self::OpenFile => "open",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TogglePlay => "Play / pause",
            Self::NextTrack => "Next track",
            Self::PreviousTrack => "Previous track",
            Self::Stop => "Stop",
            Self::SeekBack => "Seek back",
            Self::SeekForward => "Seek forward",
            Self::SeekFineBack => "Seek back finely",
            Self::SeekFineForward => "Seek forward finely",
            Self::SeekStart => "Go to start",
            Self::SeekEnd => "Go to end",
            Self::VolumeUp => "Volume up",
            Self::VolumeDown => "Volume down",
            Self::ToggleMute => "Mute",
            Self::ToggleFullscreen => "Fullscreen",
            Self::Loop => "Loop",
            Self::Shuffle => "Shuffle",
            Self::MovePlaylistUp => "Move playlist item up",
            Self::MovePlaylistDown => "Move playlist item down",
            Self::Rotate => "Rotate 90° right",
            Self::FlipHorizontal => "Flip horizontally",
            Self::FlipVertical => "Flip vertically",
            Self::SubtitleDelayEarlier => "Subtitle delay earlier",
            Self::SubtitleDelayLater => "Subtitle delay later",
            Self::AudioDelayEarlier => "Audio delay earlier",
            Self::AudioDelayLater => "Audio delay later",
            Self::LoopABStart => "A–B loop: set A",
            Self::LoopABEnd => "A–B loop: set B",
            Self::SpeedUp => "Faster",
            Self::SpeedDown => "Slower",
            Self::SpeedReset => "Normal speed",
            Self::SpeedToggle => "Toggle custom speed",
            Self::FrameStep => "Next frame",
            Self::FrameBack => "Previous frame",
            Self::ChapterPrev => "Previous chapter",
            Self::ChapterNext => "Next chapter",
            Self::SubtitlesToggle => "Subtitles",
            Self::Screenshot => "Take screenshot",
            Self::BookmarkAdd => "Add bookmark",
            Self::Bookmarks => "Bookmarks",
            Self::MediaInfo => "Media information",
            Self::Picture => "Picture adjustments",
            Self::Settings => "Settings",
            Self::CloseWindow => "Close window",
            Self::Back => "Back / exit fullscreen",
            Self::Quit => "Quit",
            Self::OpenFile => "Open file",
        }
    }

    pub fn defaults(self) -> &'static [&'static str] {
        match self {
            Self::TogglePlay => &["Space"],
            Self::NextTrack => &["Shift+Period"],
            Self::PreviousTrack => &["Shift+Comma"],
            Self::Stop => &["S"],
            Self::SeekBack => &["Left"],
            Self::SeekForward => &["Right"],
            Self::SeekFineBack => &["Shift+Left"],
            Self::SeekFineForward => &["Shift+Right"],
            Self::SeekStart => &["Home"],
            Self::SeekEnd => &["End"],
            Self::VolumeUp => &["Up"],
            Self::VolumeDown => &["Down"],
            Self::ToggleMute => &["M"],
            Self::ToggleFullscreen => &["F"],
            Self::Loop => &["L"],
            Self::Shuffle => &["Shift+S"],
            Self::MovePlaylistUp => &["Alt+Up"],
            Self::MovePlaylistDown => &["Alt+Down"],
            Self::Rotate => &["R"],
            Self::FlipHorizontal => &["Shift+H"],
            Self::FlipVertical => &["Shift+V"],
            Self::SubtitleDelayEarlier => &["Alt+Left"],
            Self::SubtitleDelayLater => &["Alt+Right"],
            Self::AudioDelayEarlier => &["Alt+Shift+Left"],
            Self::AudioDelayLater => &["Alt+Shift+Right"],
            Self::LoopABStart => &["Shift+OpenBracket"],
            Self::LoopABEnd => &["Shift+CloseBracket"],
            Self::SpeedUp => &["CloseBracket"],
            Self::SpeedDown => &["OpenBracket"],
            Self::SpeedReset => &["Backspace"],
            Self::SpeedToggle => &["Shift+Backspace"],
            Self::FrameStep => &["Period"],
            Self::FrameBack => &["Comma"],
            Self::ChapterPrev => &["Ctrl+Left"],
            Self::ChapterNext => &["Ctrl+Right"],
            Self::SubtitlesToggle => &["V"],
            Self::Screenshot => &["Ctrl+S"],
            Self::BookmarkAdd => &["B"],
            Self::Bookmarks => &["Shift+B"],
            Self::MediaInfo => &["I"],
            Self::Picture => &["P"],
            Self::Settings => &["Ctrl+Comma"],
            Self::CloseWindow => &["Ctrl+W"],
            Self::Back => &["Escape"],
            Self::Quit => &["Q", "Ctrl+Q"],
            Self::OpenFile => &["Ctrl+O"],
        }
    }

    pub fn from_config_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|action| action.config_name() == name)
    }

    /// `Esc` dismisses the current layer and cannot be captured.
    pub fn reserved(self) -> bool {
        self == Self::Back
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
    pub key: egui::Key,
}

impl Chord {
    pub fn new(key: egui::Key, modifiers: &egui::Modifiers) -> Self {
        Self {
            ctrl: modifiers.ctrl || modifiers.command,
            shift: modifiers.shift,
            alt: modifiers.alt,
            meta: modifiers.mac_cmd,
            key,
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (key_name, modifier_parts) = parts
            .split_last()
            .filter(|(key, _)| !key.is_empty())
            .ok_or_else(|| format!("{text:?} has no key"))?;
        let mut chord = Self {
            ctrl: false,
            shift: false,
            alt: false,
            meta: false,
            key: egui::Key::from_name(key_name)
                .ok_or_else(|| format!("unknown key {key_name:?}"))?,
        };
        for part in modifier_parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => chord.ctrl = true,
                "shift" => chord.shift = true,
                "alt" => chord.alt = true,
                "meta" | "super" => chord.meta = true,
                "" => return Err(format!("{text:?} has an empty modifier")),
                other => return Err(format!("unknown modifier {other:?}")),
            }
        }
        Ok(chord)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (set, name) in [
            (self.ctrl, "Ctrl"),
            (self.shift, "Shift"),
            (self.alt, "Alt"),
            (self.meta, "Meta"),
        ] {
            if set {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(self.key.name())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Keymap {
    bindings: Vec<(Action, Vec<Chord>)>,
}

impl Keymap {
    pub fn defaults() -> Self {
        Self {
            bindings: Action::ALL
                .iter()
                .map(|action| {
                    let chords = action
                        .defaults()
                        .iter()
                        .filter_map(|text| Chord::parse(text).ok())
                        .collect();
                    (*action, chords)
                })
                .collect(),
        }
    }

    /// Overrides from `[shortcuts]`; unknown actions, bad chords, duplicates and
    /// reserved keys are reported and left at their defaults.
    pub fn from_settings(raw: &BTreeMap<String, Vec<String>>) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        // First pass: collect every syntactically valid override. Conflicts
        // are judged against the final map, so swapping two shortcuts
        // (play_pause = ["S"], stop = ["Space"]) works.
        let mut overrides: Vec<(Action, Vec<Chord>)> = Vec::new();
        for (name, texts) in raw {
            let Some(action) = Action::from_config_name(name) else {
                warnings.push(format!("shortcuts: unknown action {name:?}"));
                continue;
            };
            if action.reserved() {
                if texts.as_slice() != action.defaults() {
                    warnings.push(format!(
                        "shortcuts: {} is reserved and cannot be rebound",
                        action.label()
                    ));
                }
                continue;
            }
            let mut chords = Vec::new();
            let mut failed = false;
            for text in texts {
                match Chord::parse(text) {
                    Ok(chord) => {
                        if chords.contains(&chord) {
                            warnings.push(format!(
                                "shortcuts: {} repeats {}",
                                action.label(),
                                chord
                            ));
                            failed = true;
                            break;
                        }
                        chords.push(chord);
                    }
                    Err(error) => {
                        warnings.push(format!("shortcuts: {}: {error}", action.label()));
                        failed = true;
                        break;
                    }
                }
            }
            if failed {
                continue;
            }
            overrides.push((action, chords));
        }
        // Second pass: apply overrides to a candidate map, then resolve
        // conflicts by reverting the later override (in config order) to
        // its defaults, repeating until the map is conflict-free.
        loop {
            let mut keymap = Self::defaults();
            for (action, chords) in &overrides {
                if let Some(slot) = keymap
                    .bindings
                    .iter_mut()
                    .find(|(candidate, _)| candidate == action)
                {
                    slot.1 = chords.clone();
                }
            }
            let loser = overrides.iter().rev().find_map(|(action, chords)| {
                keymap.bindings.iter().find_map(|(other, bound)| {
                    if other == action {
                        return None;
                    }
                    chords
                        .iter()
                        .find(|chord| bound.contains(chord))
                        .map(|chord| (*action, *other, *chord))
                })
            });
            let Some((action, conflict, chord)) = loser else {
                return (keymap, warnings);
            };
            warnings.push(format!(
                "shortcuts: {} would use {chord}, already used by {}",
                action.label(),
                conflict.label()
            ));
            overrides.retain(|(candidate, _)| *candidate != action);
        }
    }

    pub fn action_for(&self, key: egui::Key, modifiers: &egui::Modifiers) -> Option<Action> {
        let chord = Chord::new(key, modifiers);
        self.bindings
            .iter()
            .find(|(_, chords)| chords.contains(&chord))
            .map(|(action, _)| *action)
    }

    /// Prefer the layout key, then the physical key, so shifted punctuation
    /// (`{`) still matches its unshifted binding (`Shift+[`).
    pub fn action_for_event(
        &self,
        key: egui::Key,
        physical: Option<egui::Key>,
        modifiers: &egui::Modifiers,
    ) -> Option<Action> {
        self.action_for(key, modifiers)
            .or_else(|| physical.and_then(|key| self.action_for(key, modifiers)))
    }

    pub fn bindings(&self) -> &[(Action, Vec<Chord>)] {
        &self.bindings
    }

    pub fn chords_for(&self, action: Action) -> &[Chord] {
        self.bindings
            .iter()
            .find(|(candidate, _)| *candidate == action)
            .map(|(_, chords)| chords.as_slice())
            .unwrap_or(&[])
    }

    pub fn conflict(&self, chord: Chord, action: Action) -> Option<Action> {
        self.bindings
            .iter()
            .find(|(other, chords)| *other != action && chords.contains(&chord))
            .map(|(other, _)| *other)
    }

    pub fn with_binding(&self, action: Action, chords: Vec<Chord>) -> Self {
        let mut next = self.clone();
        if let Some(slot) = next
            .bindings
            .iter_mut()
            .find(|(candidate, _)| *candidate == action)
        {
            slot.1 = chords;
        }
        next
    }

    pub fn with_defaults(&self, action: Action) -> Self {
        let chords = action
            .defaults()
            .iter()
            .filter_map(|text| Chord::parse(text).ok())
            .collect();
        self.with_binding(action, chords)
    }

    pub fn to_settings(&self) -> BTreeMap<String, Vec<String>> {
        self.bindings
            .iter()
            .map(|(action, chords)| {
                (
                    action.config_name().to_string(),
                    chords.iter().map(Chord::to_string).collect(),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_round_trip_and_reject_bad_input() {
        for text in [
            "Space",
            "Left",
            "Shift+Left",
            "Ctrl+Left",
            "Ctrl+Shift+Alt+Meta+K",
            "Ctrl+Comma",
            "CloseBracket",
        ] {
            let chord = Chord::parse(text).unwrap();
            assert_eq!(chord.to_string(), text);
        }
        assert!(Chord::parse("Ctrl+Nope").is_err());
        assert!(Chord::parse("").is_err());
        assert!(Chord::parse("Ctrl+").is_err());
        assert!(Chord::parse("Ctrl++K").is_err());
    }

    #[test]
    fn every_action_has_a_unique_name_and_valid_defaults() {
        let mut names = std::collections::BTreeSet::new();
        for action in Action::ALL {
            assert!(names.insert(action.config_name()), "{action:?}");
            assert!(!action.label().is_empty());
            assert!(!action.defaults().is_empty());
            for text in action.defaults() {
                Chord::parse(text).unwrap_or_else(|error| panic!("{action:?}: {error}"));
            }
            assert_eq!(
                Action::from_config_name(action.config_name()),
                Some(*action)
            );
        }
    }

    #[test]
    fn shifted_punctuation_falls_back_to_the_physical_key() {
        let keymap = Keymap::defaults();
        assert_eq!(
            keymap.action_for_event(
                egui::Key::OpenCurlyBracket,
                Some(egui::Key::OpenBracket),
                &egui::Modifiers::SHIFT,
            ),
            Some(Action::LoopABStart)
        );
        assert_eq!(
            keymap.action_for_event(
                egui::Key::CloseCurlyBracket,
                Some(egui::Key::CloseBracket),
                &egui::Modifiers::SHIFT,
            ),
            Some(Action::LoopABEnd)
        );
    }

    #[test]
    fn default_keymap_maps_the_main_shortcuts() {
        let keymap = Keymap::defaults();
        assert_eq!(
            keymap.action_for(egui::Key::S, &egui::Modifiers::SHIFT),
            Some(Action::Shuffle)
        );
        assert_eq!(
            keymap.action_for(egui::Key::S, &egui::Modifiers::NONE),
            Some(Action::Stop)
        );
        assert_eq!(
            keymap.action_for(egui::Key::Space, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );
        assert_eq!(
            keymap.action_for(egui::Key::ArrowUp, &egui::Modifiers::ALT),
            Some(Action::MovePlaylistUp)
        );
        assert_eq!(
            keymap.action_for(egui::Key::ArrowDown, &egui::Modifiers::ALT),
            Some(Action::MovePlaylistDown)
        );
        assert_eq!(
            keymap.action_for(egui::Key::ArrowLeft, &egui::Modifiers::CTRL),
            Some(Action::ChapterPrev)
        );
        assert_eq!(
            keymap.action_for(egui::Key::O, &egui::Modifiers::CTRL),
            Some(Action::OpenFile)
        );
        assert_eq!(
            keymap.action_for(egui::Key::Q, &egui::Modifiers::CTRL),
            Some(Action::Quit)
        );
        assert_eq!(
            keymap.action_for(egui::Key::Escape, &egui::Modifiers::NONE),
            Some(Action::Back)
        );
    }

    #[test]
    fn custom_bindings_replace_defaults_and_duplicates_are_reported() {
        let mut raw = BTreeMap::new();
        raw.insert("play_pause".to_string(), vec!["K".to_string()]);
        let (keymap, warnings) = Keymap::from_settings(&raw);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            keymap.action_for(egui::Key::K, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );
        assert_eq!(
            keymap.action_for(egui::Key::Space, &egui::Modifiers::NONE),
            None
        );

        raw.insert("stop".to_string(), vec!["K".to_string()]);
        let (keymap, warnings) = Keymap::from_settings(&raw);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("Stop"), "{warnings:?}");
        assert_eq!(
            keymap.action_for(egui::Key::K, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );
        assert_eq!(
            keymap.action_for(egui::Key::S, &egui::Modifiers::NONE),
            Some(Action::Stop)
        );
    }

    #[test]
    fn two_shortcuts_can_swap_keys() {
        let mut raw = BTreeMap::new();
        raw.insert("play_pause".to_string(), vec!["S".to_string()]);
        raw.insert("stop".to_string(), vec!["Space".to_string()]);
        let (keymap, warnings) = Keymap::from_settings(&raw);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            keymap.action_for(egui::Key::S, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );
        assert_eq!(
            keymap.action_for(egui::Key::Space, &egui::Modifiers::NONE),
            Some(Action::Stop)
        );
    }

    #[test]
    fn escape_is_reserved_and_empty_bindings_are_allowed() {
        let mut raw = BTreeMap::new();
        raw.insert("play_pause".to_string(), vec!["Escape".to_string()]);
        let (keymap, warnings) = Keymap::from_settings(&raw);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(
            keymap.action_for(egui::Key::Space, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );

        raw.clear();
        raw.insert("stop".to_string(), Vec::new());
        let (keymap, warnings) = Keymap::from_settings(&raw);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(keymap.chords_for(Action::Stop), &[]);
    }

    #[test]
    fn keymap_serializes_back_to_settings() {
        let keymap = Keymap::defaults();
        let raw = keymap.to_settings();
        let (round_trip, warnings) = Keymap::from_settings(&raw);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            round_trip.action_for(egui::Key::Space, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );
        assert_eq!(raw["quit"], vec!["Q", "Ctrl+Q"]);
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
        let args = run(&[
            "--fullscreen",
            "--no-resume",
            "--gallery",
            "--x11",
            "clip.mkv",
        ]);
        assert!(args.fullscreen);
        assert!(args.no_resume);
        assert!(args.gallery);
        assert!(args.x11);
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
        assert!(USAGE.contains("--x11"));
    }

    #[cfg(unix)]
    #[test]
    fn args_accept_non_utf8_file_names() {
        use std::os::unix::ffi::OsStringExt;
        let name = std::ffi::OsString::from_vec(b"bad-\xff.mkv".to_vec());
        let outcome = Args::parse_os(["cerium".into(), name.clone()]).unwrap();
        match outcome {
            Outcome::Run(args) => assert_eq!(args.files, vec![PathBuf::from(name)]),
            other => panic!("expected Run, got {other:?}"),
        }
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
    fn open_files_with_one_file_queues_its_directory() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.mp4");
        let b = dir.path().join("b.mp4");
        let c = dir.path().join("c.mp4");
        for path in [&a, &b, &c] {
            std::fs::write(path, b"not decoded by this test").unwrap();
        }
        let mut player = Player::new().unwrap();
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("old.mkv"));
        let mut state = PlaybackState::default();
        handle_open_files(vec![b.clone()], &mut player, &mut playlist, &mut state).unwrap();
        assert_eq!(playlist.entries(), &[a, b.clone(), c]);
        assert_eq!(playlist.current(), Some(b.as_path()));
        assert_eq!(state.pending_path.as_deref(), Some(b.as_path()));
    }
}
