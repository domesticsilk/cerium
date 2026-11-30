use std::path::Path;
use std::time::{Duration, Instant};

use crate::state::{Phase, PlaybackError, PlaybackState};

pub type PlayerError = libmpv2::Error;

const LOAD_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Player {
    mpv: libmpv2::Mpv,
    tracks_key: Option<(String, i64)>,
    load_started: Option<Instant>,
}

impl Player {
    pub fn new() -> Result<Self, PlayerError> {
        let mpv = libmpv2::Mpv::with_initializer(|init| {
            init.set_option("config", "no")?;
            init.set_option("vo", "libmpv")?;
            init.set_option("osc", "no")?;
            init.set_option("input-default-bindings", "no")?;
            init.set_option("force-window", "no")?;
            init.set_option("hwdec", "auto-safe")?;
            Ok(())
        })?;
        Ok(Self {
            mpv,
            tracks_key: None,
            load_started: None,
        })
    }

    pub fn handle(&self) -> &libmpv2::Mpv {
        &self.mpv
    }

    pub fn handle_mut(&mut self) -> &mut libmpv2::Mpv {
        &mut self.mpv
    }

    pub fn version(&self) -> String {
        self.mpv.get_property("mpv-version").unwrap_or_default()
    }

    pub fn get_option(&self, name: &str) -> Option<String> {
        self.mpv.get_property(&format!("options/{name}")).ok()
    }

    pub fn load(&mut self, path: &Path, state: &mut PlaybackState) -> Result<(), PlaybackError> {
        let metadata = std::fs::metadata(path).map_err(open_error)?;
        if !metadata.is_file() {
            return Err(PlaybackError::new(
                crate::state::ErrorKind::Unsupported,
                "That path is not a file.",
            ));
        }
        let name = path.to_string_lossy();
        self.mpv
            .command("loadfile", &[&name, "replace"])
            .map_err(PlaybackError::engine)?;

        state.phase = Phase::Loading;
        state.pending_path = Some(path.to_path_buf());
        state.path = Some(path.to_path_buf());
        state.error = None;
        state.notice = None;
        self.load_started = Some(Instant::now());
        log::debug!("loading {}", path.display());
        Ok(())
    }

    pub fn toggle_pause(&mut self) {
        if self
            .mpv
            .get_property::<bool>("eof-reached")
            .unwrap_or(false)
        {
            let _ = self.mpv.command("seek", &["0", "absolute"]);
            let _ = self.mpv.set_property("pause", false);
            return;
        }
        let paused: bool = self.mpv.get_property("pause").unwrap_or(false);
        let _ = self.mpv.set_property("pause", !paused);
    }

    pub fn seek_to(&mut self, seconds: f64) {
        let value = seconds.max(0.0).to_string();
        let _ = self.mpv.command("seek", &[&value, "absolute"]);
    }

    pub fn set_volume(&mut self, volume: f64) {
        let volume = volume.clamp(0.0, 100.0);
        let _ = self.mpv.set_property("volume", volume);
        // Turning the level up is an implicit unmute, like every desktop player.
        if volume > 0.0 {
            let _ = self.mpv.set_property("mute", false);
        }
    }

    pub fn toggle_mute(&mut self) {
        let muted: bool = self.mpv.get_property("mute").unwrap_or(false);
        let _ = self.mpv.set_property("mute", !muted);
    }

    pub fn drain_events(&mut self, state: &mut PlaybackState) {
        while let Some(event) = self.mpv.wait_event(0.0) {
            match event {
                Err(error) => {
                    log::warn!("mpv event error: {error}");
                    let error = if state.phase == Phase::Loading {
                        PlaybackError::unsupported()
                    } else {
                        PlaybackError::engine(error)
                    };
                    state.fail(error);
                }
                Ok(libmpv2::events::Event::FileLoaded) => {
                    self.load_started = None;
                    state.phase = Phase::Ready;
                    state.pending_path = None;
                    state.error = None;
                    state.notice = None;
                    if let Ok(path) = self.mpv.get_property::<String>("path") {
                        state.path = Some(path.into());
                    }
                    let hwdec = self
                        .mpv
                        .get_property::<String>("hwdec-current")
                        .unwrap_or_default();
                    log::debug!("file loaded (hwdec {hwdec:?})");
                }
                Ok(libmpv2::events::Event::EndFile(reason)) => {
                    self.load_started = None;
                    if reason == libmpv2::mpv_end_file_reason::Error {
                        let error = end_file_error(state.phase);
                        log::warn!("file ended with an error: {}", error.message);
                        state.fail(error);
                    } else if reason == libmpv2::mpv_end_file_reason::Eof {
                        if state.phase != Phase::Error {
                            state.phase = Phase::Ended;
                            state.pending_path = None;
                        }
                    }
                }
                Ok(_) => {}
            }
        }
    }

    pub fn sync_state(&mut self, state: &mut PlaybackState) {
        if state.phase == Phase::Loading {
            if let Some(started) = self.load_started {
                if started.elapsed() >= LOAD_TIMEOUT {
                    self.load_started = None;
                    let error = PlaybackError::load_timeout();
                    log::warn!("{}", error.message);
                    state.fail(error);
                }
            }
        }
        let path = self.mpv.get_property::<String>("path").ok();
        if let Some(path) = &path {
            state.path = Some(std::path::PathBuf::from(path));
        }
        state.position = self.mpv.get_property("time-pos").unwrap_or(0.0);
        state.duration = self.mpv.get_property("duration").unwrap_or(0.0);
        let eof = self
            .mpv
            .get_property::<bool>("eof-reached")
            .unwrap_or(false);
        let paused = self.mpv.get_property::<bool>("pause").unwrap_or(true);
        state.playing = state.phase == Phase::Ready && !paused && !eof;
        state.volume = self.mpv.get_property("volume").unwrap_or(100.0);
        state.muted = self.mpv.get_property("mute").unwrap_or(false);
        // Track queries are the expensive part, so rebuild only when the file
        // or track count changes.
        let count: i64 = self.mpv.get_property("track-list/count").unwrap_or(0);
        let key = path.map(|path| (path, count));
        if key.is_some() && key != self.tracks_key {
            self.tracks_key = key;
            let (audio, subtitles) = self.track_lists();
            state.audio_tracks = audio;
            state.subtitle_tracks = subtitles;
        }
        state.audio_id = self.mpv.get_property::<i64>("aid").ok();
        state.subtitle_id = self.mpv.get_property::<i64>("sid").ok();
        state.hwdec = self.mpv.get_property::<String>("hwdec-current").ok();
        state.hwdec_interop = self.mpv.get_property::<String>("hwdec-interop").ok();
    }

    pub fn track_lists(&self) -> (Vec<String>, Vec<String>) {
        let count: i64 = self.mpv.get_property("track-list/count").unwrap_or(0);
        let mut audio = Vec::new();
        let mut subtitles = Vec::new();
        for index in 0..count {
            let prefix = format!("track-list/{index}");
            let kind: String = self
                .mpv
                .get_property(&format!("{prefix}/type"))
                .unwrap_or_default();
            let id: i64 = self
                .mpv
                .get_property(&format!("{prefix}/id"))
                .unwrap_or_default();
            let title: String = self
                .mpv
                .get_property(&format!("{prefix}/title"))
                .unwrap_or_default();
            let label = if title.is_empty() {
                id.to_string()
            } else {
                format!("{id}: {title}")
            };
            match kind.as_str() {
                "audio" => audio.push(label),
                "sub" => subtitles.push(label),
                _ => {}
            }
        }
        (audio, subtitles)
    }

    pub fn set_track(&mut self, kind: &str, id: i64) {
        let property = if kind == "sub" { "sid" } else { "aid" };
        let value = if kind == "sub" && id == 0 {
            "no".to_string()
        } else {
            id.to_string()
        };
        let _ = self.mpv.set_property(property, value);
    }
}

fn open_error(error: std::io::Error) -> PlaybackError {
    match error.kind() {
        std::io::ErrorKind::NotFound => PlaybackError::file_not_found(),
        std::io::ErrorKind::PermissionDenied => PlaybackError::permission(),
        _ => PlaybackError::new(
            crate::state::ErrorKind::Unsupported,
            "Cerium could not open this file.",
        ),
    }
}

fn end_file_error(phase: Phase) -> PlaybackError {
    if phase == Phase::Loading {
        PlaybackError::unsupported()
    } else {
        PlaybackError::decode()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ErrorKind;
    use std::io::Write;

    fn silent_wav() -> std::path::PathBuf {
        let rate = 8000u32;
        let data_len = rate / 5 * 2;
        let path = std::env::temp_dir().join(format!(
            "cerium-load-{}-{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + data_len).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        file.write_all(&16u32.to_le_bytes()).unwrap();
        file.write_all(&1u16.to_le_bytes()).unwrap();
        file.write_all(&1u16.to_le_bytes()).unwrap();
        file.write_all(&rate.to_le_bytes()).unwrap();
        file.write_all(&(rate * 2).to_le_bytes()).unwrap();
        file.write_all(&2u16.to_le_bytes()).unwrap();
        file.write_all(&16u16.to_le_bytes()).unwrap();
        file.write_all(b"data").unwrap();
        file.write_all(&data_len.to_le_bytes()).unwrap();
        file.write_all(&vec![0u8; data_len as usize]).unwrap();
        path
    }

    #[test]
    fn requests_auto_safe_hardware_decoding() {
        let player = Player::new().expect("mpv must initialize");
        assert_eq!(player.get_option("hwdec").as_deref(), Some("auto-safe"));
    }

    #[test]
    fn missing_path_fails_before_the_engine() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState::default();
        let started = Instant::now();
        let error = player
            .load(Path::new("/does/not/exist.mkv"), &mut state)
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::FileNotFound);
        assert!(started.elapsed() < Duration::from_millis(50));
        assert_eq!(state.phase, Phase::Empty);
    }

    #[test]
    fn directory_is_rejected_without_blocking() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState::default();
        let error = player.load(&std::env::temp_dir(), &mut state).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Unsupported);
    }

    #[test]
    fn load_queues_the_file_and_returns_immediately() {
        let wav = silent_wav();
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState::default();
        let started = Instant::now();
        player.load(&wav, &mut state).unwrap();
        assert!(started.elapsed() < Duration::from_millis(100));
        assert_eq!(state.phase, Phase::Loading);
        assert_eq!(state.pending_path.as_deref(), Some(wav.as_path()));
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn end_file_error_kind_depends_on_load_progress() {
        assert_eq!(end_file_error(Phase::Loading).kind, ErrorKind::Unsupported);
        assert_eq!(end_file_error(Phase::Ready).kind, ErrorKind::Decode);
        assert_eq!(end_file_error(Phase::Ended).kind, ErrorKind::Decode);
    }

    #[test]
    fn loading_that_outlives_the_deadline_fails() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState::default();
        state.phase = Phase::Loading;
        player.load_started = Some(Instant::now() - LOAD_TIMEOUT - Duration::from_millis(1));
        player.sync_state(&mut state);
        assert_eq!(state.phase, Phase::Error);
        assert_eq!(
            state.error.as_ref().map(|error| error.kind),
            Some(ErrorKind::LoadTimeout)
        );
    }
}
