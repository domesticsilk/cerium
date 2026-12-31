use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crate::state::{
    AssOverride, LoopMode, Picture, SubtitleAlignX, SubtitleBorderStyle, SubtitleFallback,
    SubtitleForcedFallback, SubtitleHinting, SubtitleMatchingAudio, SubtitleShaper, SubtitleStyle,
};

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
    pub updates: UpdateSettings,
    /// Saved playback shapes; not registry rows, but validated like settings.
    pub profiles: Vec<PlaybackProfile>,
    /// Subtitle-only style snapshots.
    pub subtitle_profiles: Vec<SubtitleProfile>,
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
            updates: UpdateSettings::default(),
            profiles: Vec::new(),
            subtitle_profiles: Vec::new(),
        }
    }
}

pub const PROFILE_LIMIT: usize = 20;
pub const PROFILE_NAME_MAX: usize = 40;

/// A named snapshot of the playback state a person wants to reuse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackProfile {
    pub name: String,
    pub speed: f64,
    pub loop_mode: LoopMode,
    pub shuffle: bool,
    pub subtitle_scale: f64,
    pub subtitle_position: i32,
    pub subtitle_background_opacity: i32,
    pub subtitle_font: String,
    pub subtitle_border_size: f64,
    pub subtitle_shadow_offset: f64,
    pub subtitle_margin_x: i32,
    pub subtitle_margin_y: i32,
    pub subtitle_ass_override: AssOverride,
    pub picture: Picture,
}

impl Default for PlaybackProfile {
    fn default() -> Self {
        Self {
            name: String::new(),
            speed: 1.0,
            loop_mode: LoopMode::Off,
            shuffle: false,
            subtitle_scale: 1.0,
            subtitle_position: 95,
            subtitle_background_opacity: 70,
            subtitle_font: "sans-serif".to_string(),
            subtitle_border_size: 1.65,
            subtitle_shadow_offset: 0.0,
            subtitle_margin_x: 19,
            subtitle_margin_y: 34,
            subtitle_ass_override: AssOverride::Scale,
            picture: Picture::default(),
        }
    }
}

/// A named subtitle appearance and position. Playback and track behaviour stay
/// in `[subtitles]`, so applying a profile never changes what gets selected.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleProfile {
    pub name: String,
    #[serde(flatten)]
    pub style: SubtitleStyle,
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
    /// Target of the speed toggle; the popup and settings both edit it.
    pub custom_speed: f64,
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
            custom_speed: 1.5,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    pub auto_check: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self { auto_check: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VideoSettings {
    pub hwdec: Hwdec,
    pub shader_preset: ShaderPreset,
    pub deband: bool,
    pub deband_strength: DebandStrength,
    pub deinterlace: Deinterlace,
    /// CAS sharpening, appended after any shader preset chain.
    pub sharpen: bool,
}

/// How hard mpv's debander works. `Medium` is mpv's own default tuning.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DebandStrength {
    Low,
    #[default]
    Medium,
    High,
}

impl DebandStrength {
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    /// `(deband-threshold, deband-iterations)` for mpv.
    pub const fn mpv_params(self) -> (i64, i64) {
        match self {
            Self::Low => (32, 1),
            Self::Medium => (48, 1),
            Self::High => (64, 2),
        }
    }
}

/// mpv's `deinterlace` choice. The default preserves mpv's own default
/// (off); `Auto` lets mpv decide from the stream's interlacing flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Deinterlace {
    #[default]
    No,
    Auto,
    Yes,
}

impl Deinterlace {
    pub const ALL: [Self; 3] = [Self::No, Self::Auto, Self::Yes];

    pub fn label(self) -> &'static str {
        match self {
            Self::No => "Off",
            Self::Auto => "Auto",
            Self::Yes => "On",
        }
    }

    /// The name mpv expects for `deinterlace`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Auto => "auto",
            Self::Yes => "yes",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShaderPreset {
    #[default]
    Off,
    Anime4kFast,
    Anime4kHq,
    Anime4kUltra,
    Fsrcnnx,
}

impl ShaderPreset {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Anime4kFast,
        Self::Anime4kHq,
        Self::Anime4kUltra,
        Self::Fsrcnnx,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Anime4kFast => "Anime4K · Fast",
            Self::Anime4kHq => "Anime4K · HQ",
            Self::Anime4kUltra => "Anime4K · Ultra",
            Self::Fsrcnnx => "FSRCNNX · Anime",
        }
    }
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
            // A non-finite level (e.g. NaN over D-Bus) must never become
            // full volume.
            0.0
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

/// Centre frequencies of the ten EQ bands, in Hz.
pub const EQ_FREQUENCIES: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// EQ band gains are in dB and clamp to this range either way.
pub const EQ_GAIN_LIMIT: f64 = 12.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EqPreset {
    #[default]
    Flat,
    Voice,
    Bass,
    Treble,
    Classical,
    Rock,
}

impl EqPreset {
    pub const ALL: [Self; 6] = [
        Self::Flat,
        Self::Voice,
        Self::Bass,
        Self::Treble,
        Self::Classical,
        Self::Rock,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::Voice => "Voice",
            Self::Bass => "Bass",
            Self::Treble => "Treble",
            Self::Classical => "Classical",
            Self::Rock => "Rock",
        }
    }

    /// Band gains in dB, in [`EQ_FREQUENCIES`] order. Selecting a preset
    /// copies these into `eq_bands`; the bands stay editable afterwards.
    pub const fn bands(self) -> [f64; 10] {
        match self {
            Self::Flat => [0.0; 10],
            // Cut rumble, lift the speech range.
            Self::Voice => [-4.0, -3.0, -1.0, 0.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0],
            Self::Bass => [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            Self::Treble => [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0],
            // A slight V.
            Self::Classical => [3.0, 2.0, 1.0, 0.0, -1.0, -1.0, 0.0, 1.0, 2.0, 3.0],
            // The same V, stronger.
            Self::Rock => [5.0, 4.0, 2.0, 0.0, -2.0, -1.0, 1.0, 3.0, 4.0, 5.0],
        }
    }
}

/// The mpv `af` value for the EQ: one `lavfi` filter whose graph chains an
/// `equalizer` per non-zero band, so a single `@label:` covers the whole
/// EQ and removing the label removes all of it. Empty when every band is
/// flat (or non-finite). Gains clamp to ±[`EQ_GAIN_LIMIT`] dB.
pub fn build_eq_filter(bands: &[f64; 10]) -> String {
    let parts: Vec<String> = EQ_FREQUENCIES
        .iter()
        .zip(bands)
        .filter_map(|(frequency, gain)| {
            let gain = clamp_float(*gain, -EQ_GAIN_LIMIT, EQ_GAIN_LIMIT, 0.0);
            (gain != 0.0)
                .then(|| format!("equalizer=f={frequency}:t=o:w=1:g={}", format_gain(gain)))
        })
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("lavfi=[{}]", parts.join(","))
    }
}

/// `3`, `-2.5`, `0.25`: no trailing zeros for mpv to trip over.
fn format_gain(gain: f64) -> String {
    let mut text = format!("{gain:.2}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

/// A hand-edited band list of the wrong length pads with flat bands or
/// truncates instead of failing the whole audio section.
fn deserialize_eq_bands<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[f64; 10], D::Error> {
    let values = Vec::<f64>::deserialize(deserializer)?;
    let mut bands = [0.0; 10];
    for (band, value) in bands.iter_mut().zip(values) {
        *band = value;
    }
    Ok(bands)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub volume: f64,
    pub mute: bool,
    pub volume_limit: VolumeLimit,
    pub device: String,
    pub eq_enabled: bool,
    pub eq_preset: EqPreset,
    #[serde(deserialize_with = "deserialize_eq_bands")]
    pub eq_bands: [f64; 10],
    /// Dialogue normalizer (`dynaudnorm`): evens out quiet and loud scenes.
    pub normalizer: bool,
    /// mpv's `audio-normalize-downmix`; on is mpv's own default, so the
    /// default here preserves the behaviour Cerium always had.
    pub normalize_downmix: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            volume: 100.0,
            mute: false,
            volume_limit: VolumeLimit::Standard,
            device: "auto".to_string(),
            eq_enabled: false,
            eq_preset: EqPreset::Flat,
            eq_bands: [0.0; 10],
            normalizer: false,
            normalize_downmix: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleSettings {
    pub auto: SubtitleAuto,
    pub fallback: SubtitleFallback,
    pub fallback_forced: SubtitleForcedFallback,
    pub matching_audio: SubtitleMatchingAudio,
    pub match_os_language: bool,
    pub filter_sdh: bool,
    /// Extra folders searched for sidecar subtitles, colon-separated.
    pub file_paths: String,
    pub codepage: String,
    pub fix_timing: bool,
    pub scale: f64,
    pub position: i32,
    pub background_opacity: i32,
    pub font: String,
    pub font_size: f64,
    pub bold: bool,
    pub italic: bool,
    pub line_spacing: f64,
    pub letter_spacing: f64,
    pub text_color: String,
    pub text_opacity: i32,
    pub border_size: f64,
    pub outline_color: String,
    pub background_color: String,
    pub border_style: SubtitleBorderStyle,
    pub shadow_offset: f64,
    pub margin_x: i32,
    pub margin_y: i32,
    pub align_x: SubtitleAlignX,
    pub ass_override: AssOverride,
    pub ass_force_margins: bool,
    pub ass_justify: bool,
    pub embedded_fonts: bool,
    pub ass_scale_with_window: bool,
    pub ass_style_overrides: String,
    pub shaper: SubtitleShaper,
    pub hinting: SubtitleHinting,
    pub use_margins: bool,
    pub scale_with_window: bool,
    pub scale_by_window: bool,
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        Self {
            auto: SubtitleAuto::default(),
            fallback: SubtitleFallback::default(),
            fallback_forced: SubtitleForcedFallback::default(),
            matching_audio: SubtitleMatchingAudio::default(),
            match_os_language: true,
            filter_sdh: false,
            file_paths: String::new(),
            codepage: "auto".to_string(),
            fix_timing: false,
            scale: 1.0,
            position: 95,
            background_opacity: 70,
            font: "sans-serif".to_string(),
            font_size: 38.0,
            bold: false,
            italic: false,
            line_spacing: 0.0,
            letter_spacing: 0.0,
            text_color: "#FFFFFF".to_string(),
            text_opacity: 100,
            border_size: 1.65,
            outline_color: "#000000".to_string(),
            background_color: "#000000".to_string(),
            border_style: SubtitleBorderStyle::BackgroundBox,
            shadow_offset: 0.0,
            margin_x: 19,
            margin_y: 34,
            align_x: SubtitleAlignX::Center,
            ass_override: AssOverride::Scale,
            ass_force_margins: false,
            ass_justify: false,
            embedded_fonts: true,
            ass_scale_with_window: false,
            ass_style_overrides: String::new(),
            shaper: SubtitleShaper::default(),
            hinting: SubtitleHinting::default(),
            use_margins: true,
            scale_with_window: true,
            scale_by_window: true,
        }
    }
}

impl SubtitleSettings {
    pub fn style(&self) -> SubtitleStyle {
        SubtitleStyle {
            scale: self.scale,
            position: self.position,
            background_opacity: self.background_opacity,
            font: self.font.clone(),
            font_size: self.font_size,
            bold: self.bold,
            italic: self.italic,
            line_spacing: self.line_spacing,
            letter_spacing: self.letter_spacing,
            text_color: self.text_color.clone(),
            text_opacity: self.text_opacity,
            border_size: self.border_size,
            outline_color: self.outline_color.clone(),
            background_color: self.background_color.clone(),
            border_style: self.border_style,
            shadow_offset: self.shadow_offset,
            margin_x: self.margin_x,
            margin_y: self.margin_y,
            align_x: self.align_x,
            ass_override: self.ass_override,
        }
    }

    /// Copy appearance and position, leaving track and file behaviour alone.
    pub fn set_style(&mut self, style: &SubtitleStyle) {
        self.scale = style.scale;
        self.position = style.position;
        self.background_opacity = style.background_opacity;
        self.font = style.font.clone();
        self.font_size = style.font_size;
        self.bold = style.bold;
        self.italic = style.italic;
        self.line_spacing = style.line_spacing;
        self.letter_spacing = style.letter_spacing;
        self.text_color = style.text_color.clone();
        self.text_opacity = style.text_opacity;
        self.border_size = style.border_size;
        self.outline_color = style.outline_color.clone();
        self.background_color = style.background_color.clone();
        self.border_style = style.border_style;
        self.shadow_offset = style.shadow_offset;
        self.margin_x = style.margin_x;
        self.margin_y = style.margin_y;
        self.align_x = style.align_x;
        self.ass_override = style.ass_override;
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
    pub audio_backdrop: AudioBackdrop,
    /// Player chrome arrangement; orthogonal to theme and appearance.
    pub layout: PlayerLayout,
    /// Dark or light variant of the selected theme family.
    pub appearance: Appearance,
    /// macOS layout only: traffic-light window buttons instead of – □ ×.
    pub macos_traffic_lights: bool,
}

impl Default for InterfaceSettings {
    fn default() -> Self {
        Self {
            scale: 1.0,
            reduced_motion: false,
            frame_rate: FrameRate::Auto,
            theme: Theme::Cerium,
            custom_accent: None,
            audio_backdrop: AudioBackdrop::Blur,
            layout: PlayerLayout::Classic,
            appearance: Appearance::Dark,
            macos_traffic_lights: true,
        }
    }
}

/// A UI redraw rate while media plays with the chrome visible. The display
/// stays the ceiling, and a hidden chrome is repainted by video frames alone.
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

    /// Repaint interval. `Auto` is zero: while the chrome is visible, repaint
    /// every frame and let vsync pace it. A hidden chrome ignores the timer.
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
        Ok(match raw.trim().to_ascii_lowercase().as_str() {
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
#[serde(rename_all = "kebab-case")]
pub enum AudioBackdrop {
    #[default]
    Blur,
    Color,
    Plain,
}

impl AudioBackdrop {
    pub const ALL: [Self; 3] = [Self::Blur, Self::Color, Self::Plain];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blur => "Cover blur",
            Self::Color => "Cover colour",
            Self::Plain => "Plain",
        }
    }

    pub fn next_mode(self) -> Self {
        match self {
            Self::Blur => Self::Color,
            Self::Color => Self::Plain,
            Self::Plain => Self::Blur,
        }
    }
}

impl<'de> Deserialize<'de> for AudioBackdrop {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.trim().to_ascii_lowercase().as_str() {
            "color" => Self::Color,
            "plain" => Self::Plain,
            _ => Self::Blur,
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
    #[serde(rename = "material")]
    Material,
    #[serde(rename = "rose-pine")]
    RosePine,
    #[serde(rename = "everforest")]
    Everforest,
    #[serde(rename = "kanagawa")]
    Kanagawa,
    #[serde(rename = "one")]
    One,
    #[serde(rename = "solarized")]
    Solarized,
    #[serde(rename = "ayu")]
    Ayu,
    #[serde(rename = "nightfox")]
    Nightfox,
    #[serde(rename = "github")]
    GitHub,
}

impl Theme {
    pub const ALL: [Self; 15] = [
        Self::Cerium,
        Self::Gruvbox,
        Self::Nord,
        Self::CatppuccinMocha,
        Self::TokyoNight,
        Self::Dracula,
        Self::Material,
        Self::RosePine,
        Self::Everforest,
        Self::Kanagawa,
        Self::One,
        Self::Solarized,
        Self::Ayu,
        Self::Nightfox,
        Self::GitHub,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cerium => "Cerium",
            Self::Gruvbox => "Gruvbox",
            Self::Nord => "Nord",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::TokyoNight => "Tokyo Night",
            Self::Dracula => "Dracula",
            Self::Material => "Material",
            Self::RosePine => "Rosé Pine",
            Self::Everforest => "Everforest",
            Self::Kanagawa => "Kanagawa",
            Self::One => "One",
            Self::Solarized => "Solarized",
            Self::Ayu => "Ayu",
            Self::Nightfox => "Nightfox",
            Self::GitHub => "GitHub",
        }
    }
}

impl<'de> Deserialize<'de> for Theme {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.trim().to_ascii_lowercase().as_str() {
            "gruvbox" => Self::Gruvbox,
            "nord" => Self::Nord,
            "catppuccin-mocha" => Self::CatppuccinMocha,
            "tokyo-night" => Self::TokyoNight,
            "dracula" => Self::Dracula,
            "material" => Self::Material,
            "rose-pine" => Self::RosePine,
            "everforest" => Self::Everforest,
            "kanagawa" => Self::Kanagawa,
            "one" => Self::One,
            "solarized" => Self::Solarized,
            "ayu" => Self::Ayu,
            "nightfox" => Self::Nightfox,
            "github" => Self::GitHub,
            _ => Self::Cerium,
        })
    }
}

/// Dark or light variant of the selected theme family. Orthogonal to
/// [`Theme`] and [`PlayerLayout`]: every layout renders in both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Appearance {
    #[default]
    #[serde(rename = "dark")]
    Dark,
    #[serde(rename = "light")]
    Light,
}

impl Appearance {
    pub const ALL: [Self; 2] = [Self::Dark, Self::Light];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    pub fn is_light(self) -> bool {
        self == Self::Light
    }
}

impl<'de> Deserialize<'de> for Appearance {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            _ => Self::Dark,
        })
    }
}

/// Player chrome arrangement. Every layout exposes the same controls;
/// minimal layouts keep secondary actions in the menu and on the keyboard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum PlayerLayout {
    #[default]
    #[serde(rename = "classic")]
    Classic,
    #[serde(rename = "island")]
    Island,
    #[serde(rename = "cinema")]
    Cinema,
    #[serde(rename = "rail")]
    Rail,
    #[serde(rename = "top-deck")]
    TopDeck,
    #[serde(rename = "center-cluster")]
    CenterCluster,
    #[serde(rename = "chapters")]
    Chapters,
    #[serde(rename = "mini-card")]
    MiniCard,
    #[serde(rename = "glass")]
    Glass,
    #[serde(rename = "macos")]
    Macos,
    #[serde(rename = "fluent")]
    Fluent,
    #[serde(rename = "tv")]
    Tv,
    #[serde(rename = "omarchy")]
    Omarchy,
    #[serde(rename = "vertical")]
    Vertical,
    #[serde(rename = "ambient")]
    Ambient,
}

impl PlayerLayout {
    pub const ALL: [Self; 15] = [
        Self::Classic,
        Self::Island,
        Self::Cinema,
        Self::Rail,
        Self::TopDeck,
        Self::CenterCluster,
        Self::Chapters,
        Self::MiniCard,
        Self::Glass,
        Self::Macos,
        Self::Fluent,
        Self::Tv,
        Self::Omarchy,
        Self::Vertical,
        Self::Ambient,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Island => "Floating island",
            Self::Cinema => "Minimal cinema",
            Self::Rail => "Studio rail",
            Self::TopDeck => "Top deck",
            Self::CenterCluster => "Center cluster",
            Self::Chapters => "Chapter segments",
            Self::MiniCard => "Mini card",
            Self::Glass => "Glass",
            Self::Macos => "macOS",
            Self::Fluent => "Windows 11 Fluent",
            Self::Tv => "TV leanback",
            Self::Omarchy => "Omarchy",
            Self::Vertical => "Vertical timeline",
            Self::Ambient => "Ambient glow",
        }
    }

    /// One-line description for the settings picker.
    pub fn description(self) -> &'static str {
        match self {
            Self::Classic => "Bottom bar over a soft scrim.",
            Self::Island => "Controls in a floating rounded pill.",
            Self::Cinema => "Only a hairline seek bar and the time.",
            Self::Rail => "Vertical toolbar on the right edge.",
            Self::TopDeck => "Controls along the top, picture to the bottom edge.",
            Self::CenterCluster => "Large transport cluster in the middle.",
            Self::Chapters => "Seek bar split into named chapters.",
            Self::MiniCard => "Small control card in the corner.",
            Self::Glass => "Translucent panels over the picture.",
            Self::Macos => "QuickTime-style floating bar and toolbar.",
            Self::Fluent => "Windows 11 mica-style centred bar.",
            Self::Tv => "Large title and leanback controls.",
            Self::Omarchy => "Flat tiling-WM bars in Tokyo Night, sharp corners.",
            Self::Vertical => "Vertical seek bar on the right rail.",
            Self::Ambient => "Colour halo sampled from the picture.",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Island => "island",
            Self::Cinema => "cinema",
            Self::Rail => "rail",
            Self::TopDeck => "top-deck",
            Self::CenterCluster => "center-cluster",
            Self::Chapters => "chapters",
            Self::MiniCard => "mini-card",
            Self::Glass => "glass",
            Self::Macos => "macos",
            Self::Fluent => "fluent",
            Self::Tv => "tv",
            Self::Omarchy => "omarchy",
            Self::Vertical => "vertical",
            Self::Ambient => "ambient",
        }
    }
}

impl<'de> Deserialize<'de> for PlayerLayout {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.trim().to_ascii_lowercase().as_str() {
            "island" => Self::Island,
            "cinema" => Self::Cinema,
            "rail" => Self::Rail,
            "top-deck" => Self::TopDeck,
            "center-cluster" => Self::CenterCluster,
            "chapters" => Self::Chapters,
            "mini-card" => Self::MiniCard,
            "glass" => Self::Glass,
            "macos" => Self::Macos,
            "fluent" => Self::Fluent,
            "tv" => Self::Tv,
            "omarchy" | "terminal" => Self::Omarchy,
            "vertical" => Self::Vertical,
            "ambient" => Self::Ambient,
            _ => Self::Classic,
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

        for (index, band) in self.audio.eq_bands.iter_mut().enumerate() {
            let clamped = clamp_float(*band, -EQ_GAIN_LIMIT, EQ_GAIN_LIMIT, 0.0);
            if clamped != *band {
                warnings.push(format!(
                    "audio.eq_bands[{index}] {} clamped to {clamped}",
                    *band
                ));
            }
            *band = clamped;
        }

        let mut style = self.subtitles.style();
        clamp_subtitle_style(&mut style, &mut warnings, "subtitles");
        self.subtitles.set_style(&style);

        let file_paths = normalize_path_list(&self.subtitles.file_paths);
        if file_paths != self.subtitles.file_paths {
            warnings.push(format!("subtitles.file_paths normalized to {file_paths:?}"));
        }
        self.subtitles.file_paths = file_paths;

        let codepage = clamp_text(&self.subtitles.codepage, 64, "auto");
        if codepage != self.subtitles.codepage {
            warnings.push(format!("subtitles.codepage normalized to {codepage:?}"));
        }
        self.subtitles.codepage = codepage;

        let overrides = clamp_text(&self.subtitles.ass_style_overrides, 512, "");
        if overrides != self.subtitles.ass_style_overrides {
            warnings.push("subtitles.ass_style_overrides was trimmed".to_string());
        }
        self.subtitles.ass_style_overrides = overrides;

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

        let custom_speed = clamp_float(self.playback.custom_speed, 0.25, 4.0, 1.5);
        if custom_speed != self.playback.custom_speed {
            warnings.push(format!(
                "playback.custom_speed {} clamped to {custom_speed}",
                self.playback.custom_speed
            ));
        }
        self.playback.custom_speed = custom_speed;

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
        warnings.append(&mut clamp_profiles(&mut self.profiles));
        warnings.append(&mut clamp_subtitle_profiles(&mut self.subtitle_profiles));
        warnings
    }
}

const SUBTITLE_FONT_MAX: usize = 80;

fn clamp_font(font: &str) -> String {
    // Keep the text exactly as typed: trimming here would eat the space in
    // "DejaVu Sans" as it is typed. `apply_subtitle_settings` trims before mpv.
    font.chars().take(SUBTITLE_FONT_MAX).collect()
}

fn clamp_subtitle_style(style: &mut SubtitleStyle, warnings: &mut Vec<String>, path: &str) {
    let scale = clamp_float(style.scale, 0.5, 2.0, 1.0);
    if scale != style.scale {
        warnings.push(format!("{path}.scale {} clamped to {scale}", style.scale));
    }
    style.scale = scale;

    let position = style.position.clamp(0, 100);
    if position != style.position {
        warnings.push(format!(
            "{path}.position {} clamped to {position}",
            style.position
        ));
    }
    style.position = position;

    let opacity = style.background_opacity.clamp(0, 100);
    if opacity != style.background_opacity {
        warnings.push(format!(
            "{path}.background_opacity {} clamped to {opacity}",
            style.background_opacity
        ));
    }
    style.background_opacity = opacity;

    let font = clamp_font(&style.font);
    if font != style.font {
        warnings.push(format!(
            "{path}.font {:?} replaced with {font:?}",
            style.font
        ));
    }
    style.font = font;

    let font_size = clamp_float(style.font_size, 1.0, 9000.0, 38.0);
    if font_size != style.font_size {
        warnings.push(format!(
            "{path}.font_size {} clamped to {font_size}",
            style.font_size
        ));
    }
    style.font_size = font_size;

    let line_spacing = clamp_float(style.line_spacing, -1000.0, 1000.0, 0.0);
    if line_spacing != style.line_spacing {
        warnings.push(format!(
            "{path}.line_spacing {} clamped to {line_spacing}",
            style.line_spacing
        ));
    }
    style.line_spacing = line_spacing;

    let letter_spacing = clamp_float(style.letter_spacing, -10.0, 10.0, 0.0);
    if letter_spacing != style.letter_spacing {
        warnings.push(format!(
            "{path}.letter_spacing {} clamped to {letter_spacing}",
            style.letter_spacing
        ));
    }
    style.letter_spacing = letter_spacing;

    let text_opacity = style.text_opacity.clamp(0, 100);
    if text_opacity != style.text_opacity {
        warnings.push(format!(
            "{path}.text_opacity {} clamped to {text_opacity}",
            style.text_opacity
        ));
    }
    style.text_opacity = text_opacity;

    let border = clamp_float(style.border_size, 0.0, 10.0, 1.65);
    if border != style.border_size {
        warnings.push(format!(
            "{path}.border_size {} clamped to {border}",
            style.border_size
        ));
    }
    style.border_size = border;

    let shadow = clamp_float(style.shadow_offset, 0.0, 10.0, 0.0);
    if shadow != style.shadow_offset {
        warnings.push(format!(
            "{path}.shadow_offset {} clamped to {shadow}",
            style.shadow_offset
        ));
    }
    style.shadow_offset = shadow;

    let margin_x = style.margin_x.clamp(0, 500);
    if margin_x != style.margin_x {
        warnings.push(format!(
            "{path}.margin_x {} clamped to {margin_x}",
            style.margin_x
        ));
    }
    style.margin_x = margin_x;

    let margin_y = style.margin_y.clamp(0, 500);
    if margin_y != style.margin_y {
        warnings.push(format!(
            "{path}.margin_y {} clamped to {margin_y}",
            style.margin_y
        ));
    }
    style.margin_y = margin_y;

    clamp_color(
        &mut style.text_color,
        "#FFFFFF",
        warnings,
        &format!("{path}.text_color"),
    );
    clamp_color(
        &mut style.outline_color,
        "#000000",
        warnings,
        &format!("{path}.outline_color"),
    );
    clamp_color(
        &mut style.background_color,
        "#000000",
        warnings,
        &format!("{path}.background_color"),
    );
}

fn clamp_color(value: &mut String, fallback: &str, warnings: &mut Vec<String>, path: &str) {
    match normalize_hex(value) {
        Some(color) => *value = color,
        None => {
            warnings.push(format!("{path} {value:?} is not #RRGGBB; using {fallback}"));
            *value = fallback.to_string();
        }
    }
}

/// Extra folders are an mpv path list: colon-separated on Unix,
/// semicolon-separated on Windows (where `:` is the drive letter).
fn normalize_path_list(value: &str) -> String {
    normalize_path_list_for(value, cfg!(windows))
}

fn normalize_path_list_for(value: &str, windows: bool) -> String {
    let parts: Vec<String> = if windows {
        value
            .split(';')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .take(8)
            .map(|part| part.chars().take(256).collect())
            .collect()
    } else {
        value
            .split([':', ';'])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .take(8)
            .map(|part| part.chars().take(256).collect())
            .collect()
    };
    parts.join(if windows { ";" } else { ":" })
}

fn clamp_text(value: &str, max: usize, fallback: &str) -> String {
    let trimmed: String = value.trim().chars().take(max).collect();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

fn clamp_subtitle_profiles(profiles: &mut Vec<SubtitleProfile>) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut kept: Vec<SubtitleProfile> = Vec::with_capacity(profiles.len().min(PROFILE_LIMIT));
    for mut profile in std::mem::take(profiles) {
        profile.name = profile.name.trim().chars().take(PROFILE_NAME_MAX).collect();
        if profile.name.is_empty() {
            warnings.push("subtitle profile with an empty name was dropped".to_string());
            continue;
        }
        if kept
            .iter()
            .any(|other| other.name.eq_ignore_ascii_case(&profile.name))
        {
            warnings.push(format!(
                "duplicate subtitle profile {:?} was dropped",
                profile.name
            ));
            continue;
        }
        if kept.len() == PROFILE_LIMIT {
            warnings.push(format!(
                "more than {PROFILE_LIMIT} subtitle profiles; extra entries were dropped"
            ));
            break;
        }
        clamp_subtitle_style(
            &mut profile.style,
            &mut warnings,
            &format!("subtitle_profiles[{:?}]", profile.name),
        );
        kept.push(profile);
    }
    *profiles = kept;
    warnings
}

fn clamp_profiles(profiles: &mut Vec<PlaybackProfile>) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut kept: Vec<PlaybackProfile> = Vec::with_capacity(profiles.len().min(PROFILE_LIMIT));
    for mut profile in std::mem::take(profiles) {
        profile.name = profile.name.trim().chars().take(PROFILE_NAME_MAX).collect();
        if profile.name.is_empty() {
            warnings.push("profile with an empty name was dropped".to_string());
            continue;
        }
        if kept
            .iter()
            .any(|other| other.name.eq_ignore_ascii_case(&profile.name))
        {
            warnings.push(format!("duplicate profile {:?} was dropped", profile.name));
            continue;
        }
        if kept.len() == PROFILE_LIMIT {
            warnings.push(format!(
                "more than {PROFILE_LIMIT} profiles; extra entries were dropped"
            ));
            break;
        }
        profile.speed = clamp_float(profile.speed, 0.25, 4.0, 1.0);
        profile.subtitle_scale = clamp_float(profile.subtitle_scale, 0.5, 2.0, 1.0);
        profile.subtitle_position = profile.subtitle_position.clamp(0, 100);
        profile.subtitle_background_opacity = profile.subtitle_background_opacity.clamp(0, 100);
        profile.subtitle_font = clamp_font(&profile.subtitle_font);
        if profile.subtitle_font.trim().is_empty() {
            profile.subtitle_font = "sans-serif".to_string();
        }
        profile.subtitle_border_size = clamp_float(profile.subtitle_border_size, 0.0, 10.0, 1.65);
        profile.subtitle_shadow_offset =
            clamp_float(profile.subtitle_shadow_offset, 0.0, 10.0, 0.0);
        profile.subtitle_margin_x = profile.subtitle_margin_x.clamp(0, 500);
        profile.subtitle_margin_y = profile.subtitle_margin_y.clamp(0, 500);
        profile.picture = profile.picture.clamped();
        kept.push(profile);
    }
    *profiles = kept;
    warnings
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

const PROFILE_KEYS: &[&str] = &[
    "name",
    "speed",
    "loop_mode",
    "shuffle",
    "subtitle_scale",
    "subtitle_position",
    "subtitle_background_opacity",
    "subtitle_font",
    "subtitle_border_size",
    "subtitle_shadow_offset",
    "subtitle_margin_x",
    "subtitle_margin_y",
    "subtitle_ass_override",
    "picture",
];

const PICTURE_KEYS: &[&str] = &[
    "zoom",
    "brightness",
    "contrast",
    "saturation",
    "gamma",
    "hue",
];

const SUBTITLE_PROFILE_KEYS: &[&str] = &[
    "name",
    "scale",
    "position",
    "background_opacity",
    "font",
    "font_size",
    "bold",
    "italic",
    "line_spacing",
    "letter_spacing",
    "text_color",
    "text_opacity",
    "border_size",
    "outline_color",
    "background_color",
    "border_style",
    "shadow_offset",
    "margin_x",
    "margin_y",
    "align_x",
    "ass_override",
];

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
                "custom_speed",
            ],
            "video" => &[
                "hwdec",
                "shader_preset",
                "deband",
                "deband_strength",
                "deinterlace",
                "sharpen",
            ],
            "audio" => &[
                "volume",
                "mute",
                "volume_limit",
                "device",
                "eq_enabled",
                "eq_preset",
                "eq_bands",
                "normalizer",
                "normalize_downmix",
            ],
            "subtitles" => &[
                "auto",
                "fallback",
                "fallback_forced",
                "matching_audio",
                "match_os_language",
                "filter_sdh",
                "file_paths",
                "codepage",
                "fix_timing",
                "scale",
                "position",
                "background_opacity",
                "font",
                "font_size",
                "bold",
                "italic",
                "line_spacing",
                "letter_spacing",
                "text_color",
                "text_opacity",
                "border_size",
                "outline_color",
                "background_color",
                "border_style",
                "shadow_offset",
                "margin_x",
                "margin_y",
                "align_x",
                "ass_override",
                "ass_force_margins",
                "ass_justify",
                "embedded_fonts",
                "ass_scale_with_window",
                "ass_style_overrides",
                "shaper",
                "hinting",
                "use_margins",
                "scale_with_window",
                "scale_by_window",
            ],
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
                "audio_backdrop",
                "layout",
                "appearance",
                "macos_traffic_lights",
            ],
            "updates" => &["auto_check"],
            // Action names inside `[shortcuts]` are validated by the keymap.
            "shortcuts" => continue,
            // Profile entries are checked key by key below.
            "profiles" | "subtitle_profiles" => {
                let known: &[&str] = if key == "profiles" {
                    PROFILE_KEYS
                } else {
                    SUBTITLE_PROFILE_KEYS
                };
                if let Some(entries) = child.as_array() {
                    for entry in entries {
                        if let Some(table) = entry.as_table() {
                            for entry_key in table.keys() {
                                if entry_key == "picture" && key == "profiles" {
                                    if let Some(picture) =
                                        table.get("picture").and_then(toml::Value::as_table)
                                    {
                                        for picture_key in picture.keys() {
                                            if !PICTURE_KEYS.contains(&picture_key.as_str()) {
                                                unknown.push(format!(
                                                    "profiles.picture.{picture_key}"
                                                ));
                                            }
                                        }
                                    }
                                } else if !known.contains(&entry_key.as_str()) {
                                    unknown.push(format!("{key}.{entry_key}"));
                                }
                            }
                        }
                    }
                }
                continue;
            }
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
    fn subtitle_advanced_fields_clamp_and_fall_back() {
        // A bogus ass_override is a parse error, not a silent fallback;
        // the settings store recovers by dropping only this section.
        assert!(toml::from_str::<Settings>("[subtitles]\nass_override = \"bogus\"\n").is_err());
        let mut settings: Settings = toml::from_str(
            "[subtitles]\nfont = \"  \"\nborder_size = 99.0\nshadow_offset = -2.0\nmargin_x = 900\nmargin_y = -1\n",
        )
        .unwrap();
        let warnings = settings.clamp();
        assert_eq!(settings.subtitles.font, "  ");
        assert_eq!(settings.subtitles.border_size, 10.0);
        assert_eq!(settings.subtitles.shadow_offset, 0.0);
        assert_eq!(settings.subtitles.margin_x, 500);
        assert_eq!(settings.subtitles.margin_y, 0);
        assert!(warnings.len() >= 4, "{warnings:?}");
    }

    #[test]
    fn profiles_round_trip_and_clamp() {
        let mut settings = Settings::default();
        settings.profiles.push(PlaybackProfile {
            name: "  Anime  ".into(),
            speed: 9.0,
            loop_mode: LoopMode::File,
            shuffle: true,
            subtitle_scale: 3.0,
            subtitle_position: -4,
            subtitle_background_opacity: 200,
            subtitle_font: "  ".into(),
            subtitle_border_size: 99.0,
            subtitle_shadow_offset: -3.0,
            subtitle_margin_x: 900,
            subtitle_margin_y: -1,
            subtitle_ass_override: AssOverride::Force,
            picture: Picture {
                zoom: 9.0,
                brightness: -200.0,
                ..Default::default()
            },
        });
        settings.profiles.push(PlaybackProfile {
            name: "anime".into(),
            ..Default::default()
        });
        let warnings = settings.clamp();
        assert_eq!(settings.profiles.len(), 1);
        assert_eq!(settings.profiles[0].name, "Anime");
        assert_eq!(settings.profiles[0].speed, 4.0);
        assert_eq!(settings.profiles[0].subtitle_scale, 2.0);
        assert_eq!(settings.profiles[0].subtitle_position, 0);
        assert_eq!(settings.profiles[0].subtitle_background_opacity, 100);
        assert_eq!(settings.profiles[0].subtitle_font, "sans-serif");
        assert_eq!(settings.profiles[0].subtitle_border_size, 10.0);
        assert_eq!(settings.profiles[0].subtitle_shadow_offset, 0.0);
        assert_eq!(settings.profiles[0].subtitle_margin_x, 500);
        assert_eq!(settings.profiles[0].subtitle_margin_y, 0);
        assert_eq!(
            settings.profiles[0].subtitle_ass_override,
            AssOverride::Force
        );
        assert_eq!(settings.profiles[0].picture.zoom, 2.0);
        assert_eq!(settings.profiles[0].picture.brightness, -100.0);
        assert!(warnings.iter().any(|w| w.contains("duplicate profile")));

        let text = toml::to_string_pretty(&settings).unwrap();
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.profiles, settings.profiles);
    }

    #[test]
    fn subtitle_profiles_round_trip_and_clamp() {
        let mut settings = Settings::default();
        settings.subtitles.font = "Noto Sans".into();
        settings.subtitles.text_color = "#ffcc00".into();
        settings.subtitles.position = 80;
        let style = settings.subtitles.style();
        settings.subtitle_profiles.push(SubtitleProfile {
            name: "  Cinema ".into(),
            style: style.clone(),
        });
        settings.subtitle_profiles.push(SubtitleProfile {
            name: "cinema".into(),
            ..Default::default()
        });
        settings.subtitle_profiles.push(SubtitleProfile {
            name: "  ".into(),
            ..Default::default()
        });
        let warnings = settings.clamp();
        assert_eq!(settings.subtitle_profiles.len(), 1);
        assert_eq!(settings.subtitle_profiles[0].name, "Cinema");
        assert_eq!(settings.subtitle_profiles[0].style.text_color, "#FFCC00");
        assert_eq!(settings.subtitle_profiles[0].style.position, 80);
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("duplicate subtitle profile")),
            "{warnings:?}"
        );

        settings.subtitle_profiles[0].style.background_color = "red".into();
        settings.subtitle_profiles[0].style.align_x = SubtitleAlignX::Right;
        settings.clamp();
        assert_eq!(
            settings.subtitle_profiles[0].style.background_color,
            "#000000"
        );

        let text = toml::to_string_pretty(&settings).unwrap();
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.subtitle_profiles, settings.subtitle_profiles);
    }

    #[test]
    fn subtitle_style_round_trips_without_touching_behaviour() {
        let style = SubtitleStyle {
            font: "Noto Sans".into(),
            text_color: "#ffcc00".into(),
            bold: true,
            align_x: SubtitleAlignX::Right,
            border_style: SubtitleBorderStyle::OpaqueBox,
            ass_override: AssOverride::No,
            ..Default::default()
        };
        let mut subtitles = SubtitleSettings {
            auto: SubtitleAuto::All,
            fix_timing: true,
            ..Default::default()
        };
        subtitles.set_style(&style);
        assert_eq!(subtitles.style(), style);
        assert_eq!(subtitles.auto, SubtitleAuto::All);
        assert!(subtitles.fix_timing);
    }

    #[test]
    fn subtitle_behavior_round_trips_through_toml() {
        let mut settings = Settings::default();
        settings.subtitles.file_paths = "/media/subs:/tv/subs".into();
        settings.subtitles.ass_style_overrides = "FontName=Noto Sans,Outline=2".into();
        settings.subtitles.fallback = SubtitleFallback::Yes;
        settings.subtitles.fallback_forced = SubtitleForcedFallback::Always;
        settings.subtitles.matching_audio = SubtitleMatchingAudio::Forced;
        settings.subtitles.shaper = SubtitleShaper::Simple;
        settings.subtitles.hinting = SubtitleHinting::Light;
        let text = toml::to_string_pretty(&settings).unwrap();
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.subtitles, settings.subtitles);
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
        // The Material palette family stays; only its layout was removed.
        assert_eq!(parse("\"material\""), Theme::Material);
        assert_eq!(parse("\"rose-pine\""), Theme::RosePine);
        assert_eq!(parse("\"github\""), Theme::GitHub);
        assert_eq!(parse("\"unicorn\""), Theme::Cerium);
        assert_eq!(Settings::default().interface.theme, Theme::Cerium);
    }

    #[test]
    fn layout_and_appearance_parse_and_fall_back() {
        let settings: Settings =
            toml::from_str("[interface]\nlayout = \"ambient\"\nappearance = \"light\"\n").unwrap();
        assert_eq!(settings.interface.layout, PlayerLayout::Ambient);
        assert_eq!(settings.interface.appearance, Appearance::Light);
        assert!(settings.interface.macos_traffic_lights);

        // The removed Material layout falls back to Classic like any
        // unknown value, so old settings files keep working.
        let settings: Settings = toml::from_str("[interface]\nlayout = \"material\"\n").unwrap();
        assert_eq!(settings.interface.layout, PlayerLayout::Classic);
        assert_eq!(PlayerLayout::ALL.len(), 15);

        // The Terminal layout was renamed Omarchy; the old value still
        // parses, and the new one is what gets written back.
        let settings: Settings = toml::from_str("[interface]\nlayout = \"terminal\"\n").unwrap();
        assert_eq!(settings.interface.layout, PlayerLayout::Omarchy);
        assert_eq!(PlayerLayout::Omarchy.as_str(), "omarchy");
        assert_eq!(PlayerLayout::Omarchy.label(), "Omarchy");

        let settings: Settings =
            toml::from_str("[interface]\nlayout = \"unicorn\"\nappearance = \"sepia\"\n").unwrap();
        assert_eq!(settings.interface.layout, PlayerLayout::Classic);
        assert_eq!(settings.interface.appearance, Appearance::Dark);

        // Old settings files without the new keys keep working.
        let settings: Settings = toml::from_str("[interface]\ntheme = \"nord\"\n").unwrap();
        assert_eq!(settings.interface.layout, PlayerLayout::Classic);
        assert_eq!(settings.interface.appearance, Appearance::Dark);
    }

    #[test]
    fn every_layout_round_trips_through_toml() {
        for layout in PlayerLayout::ALL {
            let mut settings = Settings::default();
            settings.interface.layout = layout;
            settings.interface.appearance = Appearance::Light;
            settings.interface.macos_traffic_lights = false;
            let text = toml::to_string(&settings).unwrap();
            let back: Settings = toml::from_str(&text).unwrap();
            assert_eq!(back.interface.layout, layout, "{}", layout.label());
            assert_eq!(back.interface.appearance, Appearance::Light);
            assert!(!back.interface.macos_traffic_lights);
            let value: toml::Value = toml::from_str(&text).unwrap();
            assert!(unknown_keys(&value).is_empty(), "{}", layout.label());
        }
    }

    #[test]
    fn audio_backdrop_defaults_to_blur_and_cycles() {
        assert_eq!(AudioBackdrop::default(), AudioBackdrop::Blur);
        assert_eq!(AudioBackdrop::Blur.next_mode(), AudioBackdrop::Color);
        assert_eq!(AudioBackdrop::Color.next_mode(), AudioBackdrop::Plain);
        assert_eq!(AudioBackdrop::Plain.next_mode(), AudioBackdrop::Blur);
    }

    #[test]
    fn audio_backdrop_parses_kebab_case_and_falls_back_to_blur() {
        let parse = |value: &str| {
            toml::from_str::<Settings>(&format!("[interface]\naudio_backdrop = {value}"))
                .unwrap()
                .interface
                .audio_backdrop
        };
        assert_eq!(parse("\"blur\""), AudioBackdrop::Blur);
        assert_eq!(parse("\"color\""), AudioBackdrop::Color);
        assert_eq!(parse("\"plain\""), AudioBackdrop::Plain);
        assert_eq!(parse("\"unicorn\""), AudioBackdrop::Blur);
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
                ..Default::default()
            }
        );
    }

    #[test]
    fn shader_preset_round_trips() {
        let mut settings = Settings::default();
        assert_eq!(settings.video.shader_preset, ShaderPreset::Off);
        settings.video.shader_preset = ShaderPreset::Anime4kHq;
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("shader_preset = \"anime4k-hq\""), "{text}");
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.video.shader_preset, ShaderPreset::Anime4kHq);
    }

    #[test]
    fn shader_preset_is_a_known_video_key() {
        let value: toml::Value = toml::from_str("[video]\nshader_preset = \"off\"\n").unwrap();
        assert!(unknown_keys(&value).is_empty());
    }

    #[test]
    fn eq_filter_skips_flat_bands_and_formats_gains() {
        assert_eq!(build_eq_filter(&[0.0; 10]), "");
        assert_eq!(build_eq_filter(&[f64::NAN; 10]), "");
        let mut bands = [0.0; 10];
        bands[0] = 3.0;
        bands[5] = -2.5;
        bands[9] = 0.25;
        assert_eq!(
            build_eq_filter(&bands),
            "lavfi=[equalizer=f=31:t=o:w=1:g=3,\
             equalizer=f=1000:t=o:w=1:g=-2.5,\
             equalizer=f=16000:t=o:w=1:g=0.25]"
        );
        // Out-of-range gains clamp instead of reaching mpv raw.
        bands[0] = 99.0;
        assert!(build_eq_filter(&bands).contains("g=12"));
    }

    #[test]
    fn eq_presets_are_flat_or_shaped_and_in_range() {
        assert_eq!(EqPreset::Flat.bands(), [0.0; 10]);
        for preset in EqPreset::ALL {
            let bands = preset.bands();
            assert_eq!(bands.len(), EQ_FREQUENCIES.len());
            assert!(
                bands
                    .iter()
                    .all(|gain| gain.is_finite() && gain.abs() <= EQ_GAIN_LIMIT),
                "{}",
                preset.label()
            );
            if preset != EqPreset::Flat {
                assert!(!build_eq_filter(&bands).is_empty(), "{}", preset.label());
            }
        }
        // Voice lifts speech and cuts rumble; Bass and Treble lean their way.
        assert!(EqPreset::Voice.bands()[0] < 0.0 && EqPreset::Voice.bands()[6] > 0.0);
        assert!(EqPreset::Bass.bands()[0] > EqPreset::Bass.bands()[9]);
        assert!(EqPreset::Treble.bands()[9] > EqPreset::Treble.bands()[0]);
    }

    #[test]
    fn audio_filters_default_off_and_round_trip() {
        let settings = Settings::default();
        assert!(!settings.audio.eq_enabled);
        assert_eq!(settings.audio.eq_preset, EqPreset::Flat);
        assert_eq!(settings.audio.eq_bands, [0.0; 10]);
        assert!(!settings.audio.normalizer);
        // mpv's own default; turning it off must be a choice, not a surprise.
        assert!(settings.audio.normalize_downmix);

        let mut settings = Settings::default();
        settings.audio.eq_enabled = true;
        settings.audio.eq_preset = EqPreset::Voice;
        settings.audio.eq_bands = EqPreset::Voice.bands();
        settings.audio.normalizer = true;
        settings.audio.normalize_downmix = false;
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("eq_preset = \"voice\""), "{text}");
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.audio, settings.audio);

        let value: toml::Value = toml::from_str(
            "[audio]\neq_enabled = true\neq_preset = \"rock\"\neq_bands = [1.0]\n\
             normalizer = true\nnormalize_downmix = false\n",
        )
        .unwrap();
        assert!(unknown_keys(&value).is_empty());
    }

    #[test]
    fn eq_bands_clamp_and_tolerate_the_wrong_length() {
        let mut settings: Settings =
            toml::from_str("[audio]\neq_bands = [99.0, -99.0, 2.0]\n").unwrap();
        // Short lists pad flat; the clamp then bounds what was given.
        assert_eq!(settings.audio.eq_bands[3], 0.0);
        let warnings = settings.clamp();
        assert_eq!(settings.audio.eq_bands[0], EQ_GAIN_LIMIT);
        assert_eq!(settings.audio.eq_bands[1], -EQ_GAIN_LIMIT);
        assert_eq!(settings.audio.eq_bands[2], 2.0);
        assert_eq!(warnings.len(), 2);

        let settings: Settings = toml::from_str(
            "[audio]\neq_bands = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 9.0]\n",
        )
        .unwrap();
        assert_eq!(settings.audio.eq_bands, [1.0; 10]);
    }

    #[test]
    fn video_filters_default_to_mpv_behaviour_and_round_trip() {
        let settings = Settings::default();
        assert!(!settings.video.deband);
        assert_eq!(settings.video.deband_strength, DebandStrength::Medium);
        // mpv deinterlaces only when told to; Auto is opt-in.
        assert_eq!(settings.video.deinterlace, Deinterlace::No);
        assert!(!settings.video.sharpen);

        let mut settings = Settings::default();
        settings.video.deband = true;
        settings.video.deband_strength = DebandStrength::High;
        settings.video.deinterlace = Deinterlace::Auto;
        settings.video.sharpen = true;
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("deband_strength = \"high\""), "{text}");
        assert!(text.contains("deinterlace = \"auto\""), "{text}");
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.video, settings.video);

        let value: toml::Value = toml::from_str(
            "[video]\ndeband = true\ndeband_strength = \"low\"\n\
             deinterlace = \"yes\"\nsharpen = true\n",
        )
        .unwrap();
        assert!(unknown_keys(&value).is_empty());
    }

    #[test]
    fn deband_strength_maps_to_mpv_params() {
        // Medium is mpv's default tuning; the others step either side.
        assert_eq!(DebandStrength::Medium.mpv_params(), (48, 1));
        assert!(DebandStrength::Low.mpv_params().0 < DebandStrength::Medium.mpv_params().0);
        assert!(DebandStrength::High.mpv_params().0 > DebandStrength::Medium.mpv_params().0);
        assert!(DebandStrength::High.mpv_params().1 > DebandStrength::Medium.mpv_params().1);
        assert_eq!(Deinterlace::No.as_str(), "no");
        assert_eq!(Deinterlace::Auto.as_str(), "auto");
        assert_eq!(Deinterlace::Yes.as_str(), "yes");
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
        assert_eq!(standard.clamp(f64::NAN), 0.0);
        assert_eq!(standard.clamp(f64::INFINITY), 0.0);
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
        assert_eq!(settings.playback.custom_speed, 1.5);

        let mut settings = Settings::default();
        settings.playback.seek_step_seconds = 0;
        settings.playback.seek_step_fine_seconds = 40;
        settings.playback.volume_step = 99;
        settings.playback.custom_speed = 9.0;
        let warnings = settings.clamp();
        assert_eq!(settings.playback.seek_step_seconds, 1);
        assert_eq!(settings.playback.seek_step_fine_seconds, 10);
        assert_eq!(settings.playback.volume_step, 20);
        assert_eq!(settings.playback.custom_speed, 4.0);
        assert_eq!(warnings.len(), 4);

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
    fn updates_round_trip_and_auto_check_is_a_known_key() {
        let mut settings = Settings::default();
        assert!(settings.updates.auto_check);
        settings.updates.auto_check = false;
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("[updates]"), "{text}");
        assert!(text.contains("auto_check = false"), "{text}");
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert!(!parsed.updates.auto_check);
        let value: toml::Value = toml::from_str("[updates]\nauto_check = false\n").unwrap();
        assert!(unknown_keys(&value).is_empty());
    }

    #[test]
    fn path_list_keeps_windows_drive_letters() {
        assert_eq!(
            normalize_path_list_for(r"C:\Subs;D:\More Subs", true),
            r"C:\Subs;D:\More Subs"
        );
        assert_eq!(
            normalize_path_list_for("/media/subs;/tv/subs", false),
            "/media/subs:/tv/subs"
        );
    }

    #[test]
    fn enum_values_are_case_insensitive() {
        let settings: Settings =
            toml::from_str("[interface]\ntheme = \"Dracula\"\naudio_backdrop = \"PLAIN\"\n")
                .unwrap();
        assert_eq!(settings.interface.theme, Theme::Dracula);
        assert_eq!(settings.interface.audio_backdrop, AudioBackdrop::Plain);
    }

    #[test]
    fn unknown_keys_inside_profiles_are_reported() {
        let value: toml::Value = toml::from_str(
            "[[profiles]]\nname = \"a\"\nspeed = 1.0\nmystery = 1\n[profiles.picture]\nzoom = 0.0\nwat = 2\n[[subtitle_profiles]]\nname = \"b\"\nscale = 1.0\nnope = 3\n",
        )
        .unwrap();
        assert_eq!(
            unknown_keys(&value),
            vec![
                "profiles.mystery".to_string(),
                "profiles.picture.wat".to_string(),
                "subtitle_profiles.nope".to_string(),
            ]
        );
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
