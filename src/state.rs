use std::path::PathBuf;

#[derive(Default, Debug)]
pub struct PlaybackState {
    pub path: Option<PathBuf>,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub error: Option<String>,
    pub audio_tracks: Vec<String>,
    pub subtitle_tracks: Vec<String>,
    pub audio_id: Option<i64>,
    pub subtitle_id: Option<i64>,
    pub hwdec: Option<String>,
    pub hwdec_interop: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum View {
    Empty,
    Video,
    AudioOnly,
    Error,
}

pub fn view_for_state(state: &PlaybackState) -> View {
    if state.error.is_some() {
        return View::Error;
    }
    let Some(path) = state.path.as_ref() else {
        return View::Empty;
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ["wav", "mp3", "flac", "aac", "ogg", "m4a", "opus"].contains(&ext.as_str()) {
        View::AudioOnly
    } else {
        View::Video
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
        state.error = Some("bad file".into());
        assert_eq!(view_for_state(&state), View::Error);
    }
}
