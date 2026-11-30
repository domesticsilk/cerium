use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;
pub const SETTINGS_MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub playback: PlaybackSettings,
    pub video: VideoSettings,
    pub audio: AudioSettings,
    pub subtitles: SubtitleSettings,
    pub window: WindowSettings,
    pub playlist: PlaylistSettings,
    pub history: HistorySettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            playback: PlaybackSettings::default(),
            video: VideoSettings::default(),
            audio: AudioSettings::default(),
            subtitles: SubtitleSettings::default(),
            window: WindowSettings::default(),
            playlist: PlaylistSettings::default(),
            history: HistorySettings::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackSettings {
    pub resume: bool,
    pub resume_min_seconds: u32,
    pub autoplay_next: bool,
    pub keep_open: bool,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            resume: true,
            resume_min_seconds: 60,
            autoplay_next: true,
            keep_open: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VideoSettings {
    pub hwdec: Hwdec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub volume: f64,
    pub mute: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            volume: 100.0,
            mute: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleSettings {
    pub auto: SubtitleAuto,
    pub scale: f64,
    pub position: i32,
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        Self {
            auto: SubtitleAuto::default(),
            scale: 1.0,
            position: 95,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    pub remember_geometry: bool,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            remember_geometry: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaylistSettings {
    pub restore: bool,
}

impl Default for PlaylistSettings {
    fn default() -> Self {
        Self { restore: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistorySettings {
    pub recent_limit: usize,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self { recent_limit: 15 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Hwdec {
    #[default]
    AutoSafe,
    Off,
    Auto,
    Vaapi,
    Nvdec,
    Vulkan,
}

impl Hwdec {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AutoSafe => "auto-safe",
            // The TOML value is "off"; mpv's value for disabled is "no".
            Self::Off => "no",
            Self::Auto => "auto",
            Self::Vaapi => "vaapi",
            Self::Nvdec => "nvdec",
            Self::Vulkan => "vulkan",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SubtitleAuto {
    No,
    #[default]
    Exact,
    Fuzzy,
    All,
}

impl SubtitleAuto {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Exact => "exact",
            Self::Fuzzy => "fuzzy",
            Self::All => "all",
        }
    }
}

impl Settings {
    /// Clamp every range-typed field, returning one message per changed value.
    pub fn clamp(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();
        let volume = clamp_float(self.audio.volume, 0.0, 100.0, 100.0);
        if volume != self.audio.volume {
            warnings.push(format!(
                "audio.volume {} clamped to {volume}",
                self.audio.volume
            ));
        }
        self.audio.volume = volume;

        let scale = clamp_float(self.subtitles.scale, 0.5, 2.0, 1.0);
        if scale != self.subtitles.scale {
            warnings.push(format!(
                "subtitles.scale {} clamped to {scale}",
                self.subtitles.scale
            ));
        }
        self.subtitles.scale = scale;

        let position = self.subtitles.position.clamp(0, 100);
        if position != self.subtitles.position {
            warnings.push(format!(
                "subtitles.position {} clamped to {position}",
                self.subtitles.position
            ));
        }
        self.subtitles.position = position;

        let resume_min_seconds = self.playback.resume_min_seconds.min(3_600);
        if resume_min_seconds != self.playback.resume_min_seconds {
            warnings.push(format!(
                "playback.resume_min_seconds {} clamped to {resume_min_seconds}",
                self.playback.resume_min_seconds
            ));
        }
        self.playback.resume_min_seconds = resume_min_seconds;

        let recent_limit = self.history.recent_limit.min(50);
        if recent_limit != self.history.recent_limit {
            warnings.push(format!(
                "history.recent_limit {} clamped to {recent_limit}",
                self.history.recent_limit
            ));
        }
        self.history.recent_limit = recent_limit;
        warnings
    }
}

fn clamp_float(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// Keys that are not part of the schema, as `section.name`, sorted.
pub fn unknown_keys(value: &toml::Value) -> Vec<String> {
    let Some(table) = value.as_table() else {
        return Vec::new();
    };
    let mut unknown = Vec::new();
    for (key, child) in table {
        let known: &[&str] = match key.as_str() {
            "schema_version" => continue,
            "playback" => &["resume", "resume_min_seconds", "autoplay_next", "keep_open"],
            "video" => &["hwdec"],
            "audio" => &["volume", "mute"],
            "subtitles" => &["auto", "scale", "position"],
            "window" => &["remember_geometry"],
            "playlist" => &["restore"],
            "history" => &["recent_limit"],
            _ => {
                unknown.push(key.clone());
                continue;
            }
        };
        if let Some(section) = child.as_table() {
            for section_key in section.keys() {
                if !known.contains(&section_key.as_str()) {
                    unknown.push(format!("{key}.{section_key}"));
                }
            }
        }
    }
    unknown.sort();
    unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_reports_each_changed_value() {
        let mut settings = Settings::default();
        settings.audio.volume = 200.0;
        settings.subtitles.scale = 0.1;
        settings.subtitles.position = 140;
        settings.history.recent_limit = 99;
        let warnings = settings.clamp();
        assert_eq!(settings.audio.volume, 100.0);
        assert_eq!(settings.subtitles.scale, 0.5);
        assert_eq!(settings.subtitles.position, 100);
        assert_eq!(settings.history.recent_limit, 50);
        assert_eq!(warnings.len(), 4);
    }

    #[test]
    fn hwdec_off_speaks_mpv() {
        // mpv rejects "off"; "no" is its disabled value.
        assert_eq!(Hwdec::Off.as_str(), "no");
    }

    #[test]
    fn playlist_restore_defaults_on_and_round_trips() {
        let settings = Settings::default();
        assert!(settings.playlist.restore);
        let mut settings = Settings::default();
        settings.playlist.restore = false;
        let text = toml::to_string_pretty(&settings).unwrap();
        let loaded: Settings = toml::from_str(&text).unwrap();
        assert!(!loaded.playlist.restore);
    }

    #[test]
    fn resume_minimum_is_clamped_and_defaults_to_a_minute() {
        let settings = Settings::default();
        assert_eq!(settings.playback.resume_min_seconds, 60);
        let mut settings = Settings::default();
        settings.playback.resume_min_seconds = 9_000;
        let warnings = settings.clamp();
        assert_eq!(settings.playback.resume_min_seconds, 3_600);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn clamp_replaces_non_finite_values() {
        let mut settings = Settings::default();
        settings.audio.volume = f64::NAN;
        settings.subtitles.scale = f64::INFINITY;
        settings.clamp();
        assert_eq!(settings.audio.volume, 100.0);
        assert_eq!(settings.subtitles.scale, 1.0);
    }

    #[test]
    fn unknown_keys_are_reported_with_their_section() {
        let value: toml::Value =
            toml::from_str("[playback]\nresume = false\nmystery = 1\n[audio]\nloud = true\n")
                .unwrap();
        assert_eq!(
            unknown_keys(&value),
            vec!["audio.loud".to_string(), "playback.mystery".to_string()]
        );
    }
}
