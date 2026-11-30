use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Empty,
    Loading,
    Ready,
    Ended,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    FileNotFound,
    Permission,
    Unsupported,
    Decode,
    LoadTimeout,
    Engine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackError {
    pub kind: ErrorKind,
    pub message: String,
}

impl PlaybackError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn file_not_found() -> Self {
        Self::new(ErrorKind::FileNotFound, "That file is no longer there.")
    }

    pub fn permission() -> Self {
        Self::new(ErrorKind::Permission, "Cerium can't read this file.")
    }

    pub fn unsupported() -> Self {
        Self::new(
            ErrorKind::Unsupported,
            "This file uses a format Cerium can't decode.",
        )
    }

    pub fn decode() -> Self {
        Self::new(
            ErrorKind::Decode,
            "Playback stopped because the file could not be decoded.",
        )
    }

    pub fn load_timeout() -> Self {
        Self::new(ErrorKind::LoadTimeout, "This file took too long to open.")
    }

    pub fn engine(detail: impl fmt::Display) -> Self {
        Self::new(
            ErrorKind::Engine,
            format!("Cerium could not start playback. {detail}"),
        )
    }
}

#[derive(Default, Debug)]
pub struct PlaybackState {
    pub path: Option<PathBuf>,
    pub pending_path: Option<PathBuf>,
    pub phase: Phase,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub error: Option<PlaybackError>,
    pub notice: Option<String>,
    pub audio_tracks: Vec<String>,
    pub subtitle_tracks: Vec<String>,
    pub has_video: bool,
    pub audio_id: Option<i64>,
    pub subtitle_id: Option<i64>,
    pub hwdec: Option<String>,
    pub hwdec_interop: Option<String>,
}

impl PlaybackState {
    pub fn fail(&mut self, error: PlaybackError) {
        self.phase = Phase::Error;
        self.playing = false;
        self.pending_path = None;
        self.error = Some(error);
    }

    /// A failed open while something is still playing stays a notice; the
    /// picture and the engine state survive.
    pub fn report_open_error(&mut self, error: PlaybackError) {
        if matches!(self.phase, Phase::Ready | Phase::Ended) && self.path.is_some() {
            self.notice = Some(error.message);
        } else {
            self.fail(error);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum View {
    Empty,
    Loading,
    Video,
    AudioOnly,
    Error,
}

pub fn view_for_state(state: &PlaybackState) -> View {
    if state.phase == Phase::Error || state.error.is_some() {
        return View::Error;
    }
    if state.phase == Phase::Loading {
        return View::Loading;
    }
    if state.path.is_none() {
        return View::Empty;
    }
    if state.has_video {
        View::Video
    } else {
        View::AudioOnly
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_file_gives_empty_view() {
        assert_eq!(view_for_state(&PlaybackState::default()), View::Empty);
    }

    #[test]
    fn error_gives_error_view() {
        let mut state = PlaybackState::default();
        state.fail(PlaybackError::decode());
        assert_eq!(view_for_state(&state), View::Error);
    }

    #[test]
    fn loading_gives_loading_view() {
        let mut state = PlaybackState::default();
        state.phase = Phase::Loading;
        state.pending_path = Some(PathBuf::from("clip.mkv"));
        assert_eq!(view_for_state(&state), View::Loading);
    }

    #[test]
    fn view_follows_track_types_not_the_extension() {
        let mut state = PlaybackState::default();
        state.phase = Phase::Ready;
        state.path = Some(PathBuf::from("song.mp3"));
        state.has_video = true;
        assert_eq!(view_for_state(&state), View::Video);

        state.path = Some(PathBuf::from("clip.mkv"));
        state.has_video = false;
        assert_eq!(view_for_state(&state), View::AudioOnly);
    }

    #[test]
    fn open_error_keeps_ready_playback() {
        let mut state = PlaybackState::default();
        state.phase = Phase::Ready;
        state.path = Some(PathBuf::from("clip.mkv"));
        state.has_video = true;
        state.report_open_error(PlaybackError::file_not_found());
        assert_eq!(view_for_state(&state), View::Video);
        assert!(state.notice.is_some());
        assert!(state.error.is_none());
    }

    #[test]
    fn open_error_without_playback_fails() {
        let mut state = PlaybackState::default();
        state.report_open_error(PlaybackError::file_not_found());
        assert_eq!(view_for_state(&state), View::Error);
    }
}
