use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crate::state::SubtitleStyle;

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
    pub screenshots: ScreenshotSettings,
    pub interface: InterfaceSettings,
    pub shortcuts: ShortcutSettings,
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
            screenshots: ScreenshotSettings::default(),
            interface: InterfaceSettings::default(),
            shortcuts: ShortcutSettings::default(),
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
    pub chapter_skip: bool,
    pub audio_language: String,
    pub subtitle_language: String,
    pub seek_step_seconds: u32,
    pub seek_step_fine_seconds: u32,
    pub volume_step: u32,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            resume: true,
            resume_min_seconds: 60,
            autoplay_next: true,
            keep_open: true,
            chapter_skip: true,
            audio_language: String::new(),
            subtitle_language: String::new(),
            seek_step_seconds: 5,
            seek_step_fine_seconds: 1,
            volume_step: 5,
        }
    }
}

/// `[shortcuts]` maps a registry action name to its chords.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutSettings {
    #[serde(flatten)]
    pub bindings: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VideoSettings {
    pub hwdec: Hwdec,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub enum VolumeLimit {
    #[default]
    Standard,
    Extended,
}

impl VolumeLimit {
    pub const fn max(self) -> f64 {
        match self {
            Self::Standard => 100.0,
            Self::Extended => 130.0,
        }
    }

    pub fn clamp(self, volume: f64) -> f64 {
        if volume.is_finite() {
            volume.clamp(0.0, self.max())
        } else {
            100.0
        }
    }
}

impl TryFrom<u32> for VolumeLimit {
    type Error = String;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            100 => Ok(Self::Standard),
            130 => Ok(Self::Extended),
            _ => Err(format!("volume_limit must be 100 or 130, got {value}")),
        }
    }
}

impl From<VolumeLimit> for u32 {
    fn from(limit: VolumeLimit) -> Self {
        match limit {
            VolumeLimit::Standard => 100,
            VolumeLimit::Extended => 130,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub volume: f64,
    pub mute: bool,
    pub volume_limit: VolumeLimit,
    pub device: String,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            volume: 100.0,
            mute: false,
            volume_limit: VolumeLimit::Standard,
            device: "auto".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleSettings {
    pub auto: SubtitleAuto,
    pub scale: f64,
    pub position: i32,
    pub background_opacity: i32,
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        Self {
            auto: SubtitleAuto::default(),
            scale: 1.0,
            position: 95,
            background_opacity: 70,
        }
    }
}

impl SubtitleSettings {
    pub fn style(&self) -> SubtitleStyle {
        SubtitleStyle {
            scale: self.scale,
            position: self.position,
            background_opacity: self.background_opacity,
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
pub struct ScreenshotSettings {
    /// Empty means `$XDG_PICTURES_DIR/Cerium`.
    pub directory: PathBuf,
    pub format: ScreenshotFormat,
}

impl Default for ScreenshotSettings {
    fn default() -> Self {
        Self {
            directory: PathBuf::new(),
            format: ScreenshotFormat::Png,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScreenshotFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
}

impl ScreenshotFormat {
    /// The name mpv expects for `screenshot-format`.
    pub const fn mpv(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InterfaceSettings {
    pub scale: f64,
    pub reduced_motion: bool,
    pub frame_rate: FrameRate,
    pub theme: Theme,
    pub custom_accent: Option<String>,
}

impl Default for InterfaceSettings {
    fn default() -> Self {
        Self {
            scale: 1.0,
            reduced_motion: false,
            frame_rate: FrameRate::Auto,
            theme: Theme::Cerium,
            custom_accent: None,
        }
    }
}

/// A minimum UI redraw rate while media plays. The display stays the ceiling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum FrameRate {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "30")]
    Fps30,
    #[serde(rename = "60")]
    Fps60,
    #[serde(rename = "90")]
    Fps90,
    #[serde(rename = "120")]
    Fps120,
    #[serde(rename = "144")]
    Fps144,
}

impl FrameRate {
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::Fps30,
        Self::Fps60,
        Self::Fps90,
        Self::Fps120,
        Self::Fps144,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Fps30 => "30 fps",
            Self::Fps60 => "60 fps",
            Self::Fps90 => "90 fps",
            Self::Fps120 => "120 fps",
            Self::Fps144 => "144 fps",
        }
    }

    /// Repaint interval. `Auto` is zero: repaint every frame and let vsync pace it.
    pub fn interval(self) -> Duration {
        match self {
            Self::Auto => Duration::ZERO,
            Self::Fps30 => Duration::from_millis(33),
            Self::Fps60 => Duration::from_millis(16),
            Self::Fps90 => Duration::from_millis(11),
            Self::Fps120 => Duration::from_millis(8),
            Self::Fps144 => Duration::from_millis(7),
        }
    }
}

impl<'de> Deserialize<'de> for FrameRate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.trim() {
            "30" => Self::Fps30,
            "60" => Self::Fps60,
            "90" => Self::Fps90,
            "120" => Self::Fps120,
            "144" => Self::Fps144,
            _ => Self::Auto,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Theme {
    #[default]
    #[serde(rename = "cerium")]
    Cerium,
    #[serde(rename = "gruvbox")]
    Gruvbox,
    #[serde(rename = "nord")]
    Nord,
    #[serde(rename = "catppuccin-mocha")]
    CatppuccinMocha,
    #[serde(rename = "tokyo-night")]
    TokyoNight,
    #[serde(rename = "dracula")]
    Dracula,
}

impl Theme {
    pub const ALL: [Self; 6] = [
        Self::Cerium,
        Self::Gruvbox,
        Self::Nord,
        Self::CatppuccinMocha,
        Self::TokyoNight,
        Self::Dracula,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cerium => "Cerium",
            Self::Gruvbox => "Gruvbox",
            Self::Nord => "Nord",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::TokyoNight => "Tokyo Night",
            Self::Dracula => "Dracula",
        }
    }
}

impl<'de> Deserialize<'de> for Theme {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.trim() {
            "gruvbox" => Self::Gruvbox,
            "nord" => Self::Nord,
            "catppuccin-mocha" => Self::CatppuccinMocha,
            "tokyo-night" => Self::TokyoNight,
            "dracula" => Self::Dracula,
            _ => Self::Cerium,
        })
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
        let volume = clamp_float(self.audio.volume, 0.0, self.audio.volume_limit.max(), 100.0);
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

        let opacity = self.subtitles.background_opacity.clamp(0, 100);
        if opacity != self.subtitles.background_opacity {
            warnings.push(format!(
                "subtitles.background_opacity {} clamped to {opacity}",
                self.subtitles.background_opacity
            ));
        }
        self.subtitles.background_opacity = opacity;

        let resume_min_seconds = self.playback.resume_min_seconds.min(3_600);
        if resume_min_seconds != self.playback.resume_min_seconds {
            warnings.push(format!(
                "playback.resume_min_seconds {} clamped to {resume_min_seconds}",
                self.playback.resume_min_seconds
            ));
        }
        self.playback.resume_min_seconds = resume_min_seconds;

        let device = self.audio.device.trim();
        let device = if device.is_empty() {
            "auto".to_string()
        } else if device.chars().count() > 256 {
            device.chars().take(256).collect()
        } else {
            device.to_string()
        };
        if device != self.audio.device {
            warnings.push(format!("audio.device normalized to {device:?}"));
        }
        self.audio.device = device;

        for (name, value) in [
            ("audio_language", &mut self.playback.audio_language),
            ("subtitle_language", &mut self.playback.subtitle_language),
        ] {
            let normalized = normalize_language_list(value);
            if normalized != *value {
                warnings.push(format!("playback.{name} normalized to {normalized:?}"));
                *value = normalized;
            }
        }

        let seek_step = self.playback.seek_step_seconds.clamp(1, 60);
        if seek_step != self.playback.seek_step_seconds {
            warnings.push(format!(
                "playback.seek_step_seconds {} clamped to {seek_step}",
                self.playback.seek_step_seconds
            ));
        }
        self.playback.seek_step_seconds = seek_step;

        let fine_step = self.playback.seek_step_fine_seconds.clamp(1, 10);
        if fine_step != self.playback.seek_step_fine_seconds {
            warnings.push(format!(
                "playback.seek_step_fine_seconds {} clamped to {fine_step}",
                self.playback.seek_step_fine_seconds
            ));
        }
        self.playback.seek_step_fine_seconds = fine_step;

        let volume_step = self.playback.volume_step.clamp(1, 20);
        if volume_step != self.playback.volume_step {
            warnings.push(format!(
                "playback.volume_step {} clamped to {volume_step}",
                self.playback.volume_step
            ));
        }
        self.playback.volume_step = volume_step;

        let interface_scale = clamp_float(self.interface.scale, 0.75, 2.0, 1.0);
        if interface_scale != self.interface.scale {
            warnings.push(format!(
                "interface.scale {} clamped to {interface_scale}",
                self.interface.scale
            ));
        }
        self.interface.scale = interface_scale;

        if let Some(raw) = self.interface.custom_accent.take() {
            match normalize_hex(&raw) {
                Some(color) => self.interface.custom_accent = Some(color),
                None => warnings.push(format!(
                    "interface.custom_accent {raw:?} is not #RRGGBB and was ignored"
                )),
            }
        }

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

/// Uppercase `#RRGGBB`, the only accent format the schema stores.
pub fn normalize_hex(value: &str) -> Option<String> {
    let raw = value.trim().trim_start_matches('#');
    (raw.len() == 6 && raw.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", raw.to_ascii_uppercase()))
}

fn clamp_float(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// `alang`/`slang` want a comma list without blanks; cap it at the documented 64 chars.
fn normalize_language_list(value: &str) -> String {
    let joined = value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(",");
    joined.chars().take(64).collect()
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
            "playback" => &[
                "resume",
                "resume_min_seconds",
                "autoplay_next",
                "keep_open",
                "chapter_skip",
                "audio_language",
                "subtitle_language",
                "seek_step_seconds",
                "seek_step_fine_seconds",
                "volume_step",
            ],
            "video" => &["hwdec"],
            "audio" => &["volume", "mute", "volume_limit", "device"],
            "subtitles" => &["auto", "scale", "position", "background_opacity"],
            "window" => &["remember_geometry"],
            "playlist" => &["restore"],
            "history" => &["recent_limit"],
            "screenshots" => &["directory", "format"],
            "interface" => &[
                "scale",
                "reduced_motion",
                "frame_rate",
                "theme",
                "custom_accent",
            ],
            // Action names inside `[shortcuts]` are validated by the keymap.
            "shortcuts" => continue,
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
    fn interface_scale_clamps_and_reduced_motion_defaults_off() {
        let mut settings = Settings::default();
        assert_eq!(settings.interface.scale, 1.0);
        assert!(!settings.interface.reduced_motion);
        settings.interface.scale = 9.0;
        let warnings = settings.clamp();
        assert_eq!(settings.interface.scale, 2.0);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn frame_rate_parses_known_values_and_falls_back_to_auto() {
        let parse = |value: &str| {
            toml::from_str::<Settings>(&format!("[interface]\nframe_rate = {value}"))
                .unwrap()
                .interface
                .frame_rate
        };
        assert_eq!(parse("\"144\""), FrameRate::Fps144);
        assert_eq!(parse("\"auto\""), FrameRate::Auto);
        assert_eq!(parse("\"999\""), FrameRate::Auto);
        assert_eq!(FrameRate::Auto.interval(), Duration::ZERO);
        assert_eq!(FrameRate::Fps144.interval(), Duration::from_millis(7));
    }

    #[test]
    fn theme_parses_known_values_and_falls_back_to_cerium() {
        let parse = |value: &str| {
            toml::from_str::<Settings>(&format!("[interface]\ntheme = {value}"))
                .unwrap()
                .interface
                .theme
        };
        assert_eq!(parse("\"tokyo-night\""), Theme::TokyoNight);
        assert_eq!(parse("\"unicorn\""), Theme::Cerium);
        assert_eq!(Settings::default().interface.theme, Theme::Cerium);
    }

    #[test]
    fn custom_accent_normalizes_and_ignores_invalid_hex() {
        let mut settings = Settings::default();
        settings.interface.custom_accent = Some("  d9a441 ".into());
        settings.clamp();
        assert_eq!(settings.interface.custom_accent.as_deref(), Some("#D9A441"));

        settings.interface.custom_accent = Some("#GGGGGG".into());
        let warnings = settings.clamp();
        assert_eq!(settings.interface.custom_accent, None);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn audio_device_defaults_and_clamps() {
        assert_eq!(Settings::default().audio.device, "auto");
        let mut settings = Settings::default();
        settings.audio.device = format!("  {}  ", "x".repeat(300));
        let warnings = settings.clamp();
        assert_eq!(settings.audio.device.chars().count(), 256);
        assert!(!settings.audio.device.starts_with(' '));
        assert_eq!(warnings.len(), 1);

        settings.audio.device = "   ".into();
        settings.clamp();
        assert_eq!(settings.audio.device, "auto");
    }

    #[test]
    fn subtitle_background_opacity_defaults_and_clamps() {
        let mut settings = Settings::default();
        assert_eq!(settings.subtitles.background_opacity, 70);
        settings.subtitles.background_opacity = 140;
        let warnings = settings.clamp();
        assert_eq!(settings.subtitles.background_opacity, 100);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn subtitle_style_from_settings_keeps_the_documented_defaults() {
        let settings = Settings::default();
        assert_eq!(settings.subtitles.style(), SubtitleStyle::default());
        let mut settings = Settings::default();
        settings.subtitles.scale = 1.5;
        settings.subtitles.position = 80;
        settings.subtitles.background_opacity = 0;
        assert_eq!(
            settings.subtitles.style(),
            SubtitleStyle {
                scale: 1.5,
                position: 80,
                background_opacity: 0,
            }
        );
    }

    #[test]
    fn hwdec_off_speaks_mpv() {
        // mpv rejects "off"; "no" is its disabled value.
        assert_eq!(Hwdec::Off.as_str(), "no");
    }

    #[test]
    fn volume_limit_clamps_to_100_or_130() {
        let standard = VolumeLimit::default();
        assert_eq!(standard, VolumeLimit::Standard);
        assert_eq!(standard.clamp(120.0), 100.0);
        assert_eq!(standard.clamp(-4.0), 0.0);
        assert_eq!(VolumeLimit::Extended.clamp(120.0), 120.0);
        assert_eq!(VolumeLimit::Extended.clamp(140.0), 130.0);
    }

    #[test]
    fn volume_limit_round_trips_as_a_number() {
        let mut settings = Settings::default();
        settings.audio.volume_limit = VolumeLimit::Extended;
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("volume_limit = 130"), "{text}");
        let loaded: Settings = toml::from_str(&text).unwrap();
        assert_eq!(loaded.audio.volume_limit, VolumeLimit::Extended);
        assert!(
            toml::from_str::<Settings>("schema_version = 1\n\n[audio]\nvolume_limit = 120\n")
                .is_err()
        );
    }

    #[test]
    fn volume_clamps_to_the_selected_limit() {
        let mut settings = Settings::default();
        settings.audio.volume = 120.0;
        let warnings = settings.clamp();
        assert_eq!(settings.audio.volume, 100.0);
        assert_eq!(warnings.len(), 1);

        settings.audio.volume_limit = VolumeLimit::Extended;
        settings.audio.volume = 120.0;
        assert!(settings.clamp().is_empty());
        assert_eq!(settings.audio.volume, 120.0);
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
    fn transport_steps_have_documented_defaults_and_ranges() {
        let settings = Settings::default();
        assert_eq!(settings.playback.seek_step_seconds, 5);
        assert_eq!(settings.playback.seek_step_fine_seconds, 1);
        assert_eq!(settings.playback.volume_step, 5);

        let mut settings = Settings::default();
        settings.playback.seek_step_seconds = 0;
        settings.playback.seek_step_fine_seconds = 40;
        settings.playback.volume_step = 99;
        let warnings = settings.clamp();
        assert_eq!(settings.playback.seek_step_seconds, 1);
        assert_eq!(settings.playback.seek_step_fine_seconds, 10);
        assert_eq!(settings.playback.volume_step, 20);
        assert_eq!(warnings.len(), 3);

        let text = toml::to_string_pretty(&settings).unwrap();
        let loaded: Settings = toml::from_str(&text).unwrap();
        assert_eq!(loaded.playback, settings.playback);
    }

    #[test]
    fn language_lists_are_trimmed_and_bounded() {
        let mut settings = Settings::default();
        settings.playback.audio_language = " eng, en ,, ".into();
        settings.playback.subtitle_language = "x".repeat(70);
        let warnings = settings.clamp();
        assert_eq!(settings.playback.audio_language, "eng,en");
        assert_eq!(settings.playback.subtitle_language.chars().count(), 64);
        assert_eq!(warnings.len(), 2);

        let mut settings = Settings::default();
        settings.playback.audio_language = "eng,en".into();
        settings.playback.subtitle_language = "eng".into();
        assert!(settings.clamp().is_empty());
    }

    #[test]
    fn chapter_skip_defaults_on_and_round_trips() {
        let settings = Settings::default();
        assert!(settings.playback.chapter_skip);

        let mut settings = Settings::default();
        settings.playback.chapter_skip = false;
        let text = toml::to_string_pretty(&settings).unwrap();
        let loaded: Settings = toml::from_str(&text).unwrap();
        assert!(!loaded.playback.chapter_skip);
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
    fn shortcuts_round_trip_under_their_action_names() {
        let settings: Settings =
            toml::from_str("[shortcuts]\nplay_pause = [\"K\"]\nquit = [\"Q\", \"Ctrl+Q\"]\n")
                .unwrap();
        assert_eq!(settings.shortcuts.bindings["play_pause"], vec!["K"]);
        let text = toml::to_string(&settings).unwrap();
        assert!(text.contains("[shortcuts]"), "{text}");
        assert!(text.contains("play_pause = [\"K\"]"), "{text}");
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.shortcuts, settings.shortcuts);
    }

    #[test]
    fn shortcut_action_names_are_not_unknown_schema_keys() {
        let value: toml::Value = toml::from_str("[shortcuts]\nplay_pause = [\"K\"]\n").unwrap();
        assert!(unknown_keys(&value).is_empty());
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
