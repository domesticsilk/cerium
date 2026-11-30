use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::state::PlaybackState;

pub type PlayerError = libmpv2::Error;

pub struct Player {
    mpv: libmpv2::Mpv,
    tracks_key: Option<(String, i64)>,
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

    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        if !path.exists() {
            return Err(format!("file not found: {}", path.display()));
        }
        let name = path.to_string_lossy();
        self.mpv
            .command("loadfile", &[&name, "replace"])
            .map_err(|e| e.to_string())?;

        let deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < deadline {
            if self.mpv.get_property::<f64>("duration").unwrap_or(0.0) > 0.0 {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let hwdec = self
            .mpv
            .get_property::<String>("hwdec-current")
            .unwrap_or_default();
        log::debug!("loaded {} (hwdec {hwdec:?})", path.display());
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
                Err(error) => state.error = Some(error.to_string()),
                Ok(libmpv2::events::Event::EndFile(reason)) => {
                    // mpv 0.42: MPV_END_FILE_REASON_ERROR == 4, 0/2/3 are normal endings.
                    if reason as i32 == 4 {
                        state.error = Some("playback ended with an error".to_string());
                    }
                }
                Ok(_) => {}
            }
        }
    }

    pub fn sync_state(&mut self, state: &mut PlaybackState) {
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
        state.playing = !self.mpv.get_property::<bool>("pause").unwrap_or(true) && !eof;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_auto_safe_hardware_decoding() {
        let player = Player::new().expect("mpv must initialize");
        assert_eq!(player.get_option("hwdec").as_deref(), Some("auto-safe"));
    }
}
