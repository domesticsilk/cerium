use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::state::PlaybackState;

pub type PlayerError = libmpv2::Error;

pub struct Player {
    mpv: libmpv2::Mpv,
}

impl Player {
    pub fn new() -> Result<Self, PlayerError> {
        let mpv = libmpv2::Mpv::with_initializer(|init| {
            init.set_option("config", "no")?;
            init.set_option("vo", "libmpv")?;
            init.set_option("osc", "no")?;
            init.set_option("input-default-bindings", "no")?;
            init.set_option("force-window", "no")?;
            Ok(())
        })?;
        Ok(Self { mpv })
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
                return Ok(());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    pub fn toggle_pause(&mut self) {
        let paused: bool = self.mpv.get_property("pause").unwrap_or(false);
        let _ = self.mpv.set_property("pause", !paused);
    }

    pub fn seek_to(&mut self, seconds: f64) {
        let value = seconds.max(0.0).to_string();
        let _ = self.mpv.command("seek", &[&value, "absolute"]);
    }

    pub fn set_volume(&mut self, volume: f64) {
        let _ = self.mpv.set_property("volume", volume.clamp(0.0, 100.0));
    }

    pub fn toggle_mute(&mut self) {
        let muted: bool = self.mpv.get_property("mute").unwrap_or(false);
        let _ = self.mpv.set_property("mute", !muted);
    }

    pub fn sync_state(&mut self, state: &mut PlaybackState) {
        state.path = self
            .mpv
            .get_property::<String>("path")
            .ok()
            .map(std::path::PathBuf::from);
        state.position = self.mpv.get_property("time-pos").unwrap_or(0.0);
        state.duration = self.mpv.get_property("duration").unwrap_or(0.0);
        state.playing = !self.mpv.get_property::<bool>("pause").unwrap_or(true);
        state.volume = self.mpv.get_property("volume").unwrap_or(100.0);
        state.muted = self.mpv.get_property("mute").unwrap_or(false);
    }

    pub fn track_lists(&self) -> (Vec<String>, Vec<String>) {
        // shortcut: track menus are not built yet, wire MPV_FORMAT_NODE when they are
        (Vec::new(), Vec::new())
    }
}
