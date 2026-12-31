use serde::{Deserialize, Serialize};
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
    EngineInit,
    RenderInit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeriumError {
    pub kind: ErrorKind,
    pub message: String,
    pub detail: Option<String>,
}

impl CeriumError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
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
        Self::new(ErrorKind::Engine, "Cerium could not start playback.")
            .with_detail(detail.to_string())
    }

    pub fn engine_init(detail: impl fmt::Display) -> Self {
        Self::new(
            ErrorKind::EngineInit,
            "Cerium could not start its playback engine.",
        )
        .with_detail(detail.to_string())
    }

    pub fn render_init(detail: impl fmt::Display) -> Self {
        Self::new(
            ErrorKind::RenderInit,
            "Cerium could not create the video renderer.",
        )
        .with_detail(detail.to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub index: usize,
    pub title: String,
    pub time: f64,
}

impl Chapter {
    /// Untitled chapters still get a readable, numbered label.
    pub fn label(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() {
            format!("Chapter {}", self.index + 1)
        } else {
            title.to_string()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackInfo {
    pub id: i64,
    pub title: String,
    pub lang: String,
    pub codec: String,
    pub channels: i64,
    pub external: bool,
    pub forced: bool,
    pub default: bool,
}

impl TrackInfo {
    /// Everything the menu shows comes from mpv's track metadata.
    pub fn label(&self) -> String {
        let mut parts = vec![if self.title.trim().is_empty() {
            format!("Track {}", self.id)
        } else {
            self.title.trim().to_string()
        }];
        if !self.lang.trim().is_empty() {
            parts.push(self.lang.trim().to_string());
        }
        let mut format = self.codec.trim().to_uppercase();
        if let Some(layout) = channel_layout(self.channels) {
            if !format.is_empty() {
                format.push(' ');
            }
            format.push_str(&layout);
        }
        if !format.is_empty() {
            parts.push(format);
        }
        if self.forced {
            parts.push("forced".to_string());
        }
        if self.default {
            parts.push("default".to_string());
        }
        if self.external {
            parts.push("external".to_string());
        }
        parts.join(" · ")
    }
}

fn channel_layout(channels: i64) -> Option<String> {
    match channels {
        1 => Some("mono".to_string()),
        2 => Some("stereo".to_string()),
        6 => Some("5.1".to_string()),
        8 => Some("7.1".to_string()),
        count if count > 0 => Some(format!("{count} ch")),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
}

impl AudioDevice {
    pub fn label(&self) -> &str {
        if self.description.trim().is_empty() {
            &self.name
        } else {
            &self.description
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AssOverride {
    No,
    Yes,
    #[default]
    Scale,
    Force,
    Strip,
}

impl AssOverride {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Yes => "yes",
            Self::Scale => "scale",
            Self::Force => "force",
            Self::Strip => "strip",
        }
    }
}

impl<'de> Deserialize<'de> for AssOverride {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        // Case-insensitive like the hand-edited file it comes from, but an
        // unknown value is an error, not a silent Scale: a typo must not
        // quietly change subtitle behaviour.
        match raw.trim().to_ascii_lowercase().as_str() {
            "no" => Ok(Self::No),
            "yes" => Ok(Self::Yes),
            "scale" => Ok(Self::Scale),
            "force" => Ok(Self::Force),
            "strip" => Ok(Self::Strip),
            _ => Err(serde::de::Error::unknown_variant(
                &raw,
                &["no", "yes", "scale", "force", "strip"],
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubtitleBorderStyle {
    OutlineAndShadow,
    OpaqueBox,
    #[default]
    BackgroundBox,
}

impl SubtitleBorderStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OutlineAndShadow => "outline-and-shadow",
            Self::OpaqueBox => "opaque-box",
            Self::BackgroundBox => "background-box",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleAlignX {
    Left,
    #[default]
    Center,
    Right,
}

impl SubtitleAlignX {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleFallback {
    No,
    #[default]
    Default,
    Yes,
}

impl SubtitleFallback {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Default => "default",
            Self::Yes => "yes",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleForcedFallback {
    No,
    #[default]
    Yes,
    Always,
}

impl SubtitleForcedFallback {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Yes => "yes",
            Self::Always => "always",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleMatchingAudio {
    No,
    Forced,
    #[default]
    Yes,
}

impl SubtitleMatchingAudio {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Forced => "forced",
            Self::Yes => "yes",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleShaper {
    Simple,
    #[default]
    Complex,
}

impl SubtitleShaper {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Complex => "complex",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleHinting {
    #[default]
    None,
    Light,
    Normal,
    Native,
}

impl SubtitleHinting {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Light => "light",
            Self::Normal => "normal",
            Self::Native => "native",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleStyle {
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
}

impl Default for SubtitleStyle {
    fn default() -> Self {
        Self {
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
        }
    }
}

impl SubtitleStyle {
    /// The same ranges the settings schema enforces on load, applied at the
    /// point of use so no path (profile, migration, hand edit) can push
    /// NaN or out-of-range values into mpv.
    pub fn clamped(self) -> Self {
        fn float(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
            if value.is_finite() {
                value.clamp(min, max)
            } else {
                fallback
            }
        }
        Self {
            scale: float(self.scale, 0.5, 2.0, 1.0),
            position: self.position.clamp(0, 100),
            background_opacity: self.background_opacity.clamp(0, 100),
            font: self.font.chars().take(80).collect(),
            font_size: float(self.font_size, 1.0, 9000.0, 38.0),
            line_spacing: float(self.line_spacing, -1000.0, 1000.0, 0.0),
            letter_spacing: float(self.letter_spacing, -10.0, 10.0, 0.0),
            text_opacity: self.text_opacity.clamp(0, 100),
            border_size: float(self.border_size, 0.0, 10.0, 1.65),
            shadow_offset: float(self.shadow_offset, 0.0, 10.0, 0.0),
            margin_x: self.margin_x.clamp(0, 500),
            margin_y: self.margin_y.clamp(0, 500),
            ..self
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaInfo {
    pub file: Vec<(String, String)>,
    pub video: Vec<(String, String)>,
    pub audio: Vec<(String, String)>,
    pub subtitles: Vec<(String, String)>,
    pub playback: Vec<(String, String)>,
}

impl MediaInfo {
    /// Plain text for the Copy button; empty sections are left out.
    pub fn as_text(&self) -> String {
        let sections = [
            ("File", &self.file),
            ("Video", &self.video),
            ("Audio", &self.audio),
            ("Subtitles", &self.subtitles),
            ("Playback", &self.playback),
        ];
        let mut out = String::new();
        for (title, rows) in sections {
            if rows.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(title);
            out.push('\n');
            for (label, value) in rows {
                out.push_str(label);
                out.push_str(": ");
                out.push_str(value);
                out.push('\n');
            }
        }
        out.trim_end().to_string()
    }
}

#[derive(Debug)]
pub struct PlaybackState {
    pub path: Option<PathBuf>,
    pub pending_path: Option<PathBuf>,
    /// Embedded tags for the current file; empty when the file has none.
    pub track_title: String,
    pub track_artist: String,
    pub track_album: String,
    pub phase: Phase,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub speed: f64,
    pub loop_mode: LoopMode,
    /// Session-only random next selection; the visible queue keeps its order.
    pub shuffle: bool,
    pub chapters: Vec<Chapter>,
    /// Bookmark positions (seconds) for the current file, for seek markers.
    pub bookmark_positions: Vec<f64>,
    pub chapter: Option<usize>,
    /// Session-only A and B points for the A–B loop, in seconds.
    pub loop_a: Option<f64>,
    pub loop_b: Option<f64>,
    /// Session-only video transforms, applied to the current file.
    pub rotation: i32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub aspect: AspectMode,
    /// Aspect preset to crop the picture to; `Auto` keeps the whole frame.
    pub crop: AspectMode,
    /// Seconds added to audio and subtitles; positive means later.
    pub audio_delay: f64,
    pub sub_delay: f64,
    /// Session-only picture adjustments; mpv keeps them across files.
    pub picture: Picture,
    pub volume: f64,
    pub volume_max: f64,
    pub muted: bool,
    pub error: Option<CeriumError>,
    pub notice: Option<String>,
    /// Bumps on every notice so the chip's dismiss timer resets even
    /// when the same text is shown twice in a row.
    pub notice_id: u64,
    pub audio_tracks: Vec<TrackInfo>,
    pub subtitle_tracks: Vec<TrackInfo>,
    pub has_video: bool,
    pub has_cover: bool,
    pub audio_id: Option<i64>,
    pub audio_device: String,
    pub subtitle_id: Option<i64>,
    pub subtitles_visible: bool,
    pub subtitle_style: SubtitleStyle,
    pub hwdec: Option<String>,
    pub hwdec_interop: Option<String>,
    pub media_info: MediaInfo,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            path: None,
            pending_path: None,
            track_title: String::new(),
            track_artist: String::new(),
            track_album: String::new(),
            phase: Phase::Empty,
            playing: false,
            position: 0.0,
            duration: 0.0,
            speed: 1.0,
            loop_mode: LoopMode::Off,
            shuffle: false,
            chapters: Vec::new(),
            bookmark_positions: Vec::new(),
            chapter: None,
            loop_a: None,
            loop_b: None,
            rotation: 0,
            flip_h: false,
            flip_v: false,
            aspect: AspectMode::Auto,
            crop: AspectMode::Auto,
            audio_delay: 0.0,
            sub_delay: 0.0,
            picture: Picture::default(),
            volume: 0.0,
            volume_max: 100.0,
            muted: false,
            error: None,
            notice: None,
            notice_id: 0,
            audio_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
            has_video: false,
            has_cover: false,
            audio_id: None,
            audio_device: "auto".to_string(),
            subtitle_id: None,
            subtitles_visible: true,
            subtitle_style: SubtitleStyle::default(),
            hwdec: None,
            hwdec_interop: None,
            media_info: MediaInfo::default(),
        }
    }
}

impl PlaybackState {
    /// The chapter that contains `seconds`; `None` until mpv reports chapters.
    pub fn chapter_at(&self, seconds: f64) -> Option<usize> {
        self.chapters
            .iter()
            .rev()
            .find(|chapter| chapter.time <= seconds)
            .map(|chapter| chapter.index)
    }

    pub fn current_chapter(&self) -> Option<&Chapter> {
        let index = self.chapter?;
        self.chapters.iter().find(|chapter| chapter.index == index)
    }

    /// The CC indicator is lit only for a selected track that is actually visible.
    pub fn subtitles_shown(&self) -> bool {
        self.subtitle_id.is_some() && self.subtitles_visible
    }

    pub fn fail(&mut self, error: CeriumError) {
        self.phase = Phase::Error;
        self.playing = false;
        self.pending_path = None;
        self.error = Some(error);
    }

    /// A failed open while something is still playing stays a notice; the
    /// picture and the engine state survive.
    /// Show a transient notice chip; it auto-dismisses in the UI.
    pub fn set_notice(&mut self, notice: impl Into<String>) {
        self.notice = Some(notice.into());
        self.notice_id = self.notice_id.wrapping_add(1);
    }

    pub fn report_open_error(&mut self, error: CeriumError) {
        if matches!(self.phase, Phase::Ready | Phase::Ended) && self.path.is_some() {
            self.set_notice(error.message);
        } else {
            self.fail(error);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoopMode {
    #[default]
    Off,
    File,
    Playlist,
}

impl LoopMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::File,
            Self::File => Self::Playlist,
            Self::Playlist => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    /// `video-zoom`: log2 of the scale, so 0 is 100 %.
    pub zoom: f64,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub gamma: f64,
    pub hue: f64,
}

impl Picture {
    pub const RANGE: f64 = 100.0;

    pub fn clamped(self) -> Self {
        let color = |value: f64| {
            if value.is_finite() {
                value.clamp(-Self::RANGE, Self::RANGE)
            } else {
                0.0
            }
        };
        Self {
            zoom: if self.zoom.is_finite() {
                self.zoom.clamp(-2.0, 2.0)
            } else {
                0.0
            },
            brightness: color(self.brightness),
            contrast: color(self.contrast),
            saturation: color(self.saturation),
            gamma: color(self.gamma),
            hue: color(self.hue),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AspectMode {
    #[default]
    Auto,
    Wide,
    Standard,
    Square,
    Vertical,
    Cinema,
}

impl AspectMode {
    pub const ALL: &'static [AspectMode] = &[
        Self::Auto,
        Self::Wide,
        Self::Standard,
        Self::Square,
        Self::Vertical,
        Self::Cinema,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Wide => "16:9",
            Self::Standard => "4:3",
            Self::Square => "1:1",
            Self::Vertical => "9:16",
            Self::Cinema => "21:9",
        }
    }

    /// mpv's `video-aspect-override`; `-1` restores the file's own ratio.
    pub fn property(self) -> &'static str {
        match self {
            Self::Auto => "-1",
            Self::Wide => "16:9",
            Self::Standard => "4:3",
            Self::Square => "1:1",
            Self::Vertical => "9:16",
            Self::Cinema => "21:9",
        }
    }

    pub fn ratio(self) -> Option<f64> {
        match self {
            Self::Auto => None,
            Self::Wide => Some(16.0 / 9.0),
            Self::Standard => Some(4.0 / 3.0),
            Self::Square => Some(1.0),
            Self::Vertical => Some(9.0 / 16.0),
            Self::Cinema => Some(21.0 / 9.0),
        }
    }
}

pub const SPEED_STEPS: [f64; 9] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];

/// Normal speed and the configured custom speed, whichever is not current.
pub fn toggle_speed(current: f64, custom: f64) -> f64 {
    if (current - 1.0).abs() < 0.001 {
        if custom.is_finite() {
            custom.clamp(0.25, 4.0)
        } else {
            1.0
        }
    } else {
        1.0
    }
}

/// The neighbouring preset in the direction of `delta`, clamped at the ends.
/// From an off-grid custom speed this moves to the next preset in that
/// direction instead of jumping back toward 1.0.
pub fn speed_step(current: f64, delta: i32) -> f64 {
    if !current.is_finite() {
        return 1.0;
    }
    match delta.signum() {
        1 => SPEED_STEPS
            .iter()
            .copied()
            .find(|speed| *speed > current + 0.001)
            .unwrap_or(4.0),
        -1 => SPEED_STEPS
            .iter()
            .rev()
            .copied()
            .find(|speed| *speed < current - 0.001)
            .unwrap_or(0.25),
        _ => current.clamp(0.25, 4.0),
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
    fn picture_values_are_bounded_and_finite() {
        let picture = Picture {
            zoom: 9.0,
            brightness: 400.0,
            contrast: f64::NAN,
            saturation: -300.0,
            gamma: 12.0,
            hue: -12.0,
        }
        .clamped();
        assert_eq!(picture.zoom, 2.0);
        assert_eq!(picture.brightness, 100.0);
        assert_eq!(picture.contrast, 0.0);
        assert_eq!(picture.saturation, -100.0);
        assert_eq!(picture.gamma, 12.0);
        assert_eq!(picture.hue, -12.0);
    }

    #[test]
    fn aspect_modes_map_to_mpv_ratios() {
        assert_eq!(AspectMode::Auto.property(), "-1");
        assert_eq!(AspectMode::Cinema.property(), "21:9");
        let labels: std::collections::BTreeSet<_> =
            AspectMode::ALL.iter().map(|m| m.label()).collect();
        assert_eq!(labels.len(), AspectMode::ALL.len());
    }

    #[test]
    fn subtitles_are_shown_only_when_selected_and_visible() {
        let mut state = PlaybackState::default();
        assert!(!state.subtitles_shown());
        state.subtitle_id = Some(1);
        assert!(state.subtitles_shown());
        state.subtitles_visible = false;
        assert!(!state.subtitles_shown());
    }

    #[test]
    fn track_labels_use_metadata_without_guessing() {
        let audio = TrackInfo {
            id: 2,
            title: String::new(),
            lang: "eng".into(),
            codec: "aac".into(),
            channels: 6,
            external: false,
            forced: false,
            default: true,
        };
        assert_eq!(audio.label(), "Track 2 · eng · AAC 5.1 · default");

        let subtitle = TrackInfo {
            id: 1,
            title: "English".into(),
            lang: "eng".into(),
            codec: "subrip".into(),
            channels: 0,
            external: true,
            forced: true,
            default: false,
        };
        assert_eq!(
            subtitle.label(),
            "English · eng · SUBRIP · forced · external"
        );

        let mono = TrackInfo {
            id: 3,
            title: "Commentary".into(),
            lang: String::new(),
            codec: "opus".into(),
            channels: 1,
            external: false,
            forced: false,
            default: false,
        };
        assert_eq!(mono.label(), "Commentary · OPUS mono");
    }

    #[test]
    fn chapter_at_maps_seconds_to_the_current_chapter() {
        let state = PlaybackState {
            chapters: vec![
                Chapter {
                    index: 0,
                    title: "Opening".into(),
                    time: 0.0,
                },
                Chapter {
                    index: 1,
                    title: String::new(),
                    time: 10.0,
                },
                Chapter {
                    index: 2,
                    title: "Finale".into(),
                    time: 20.0,
                },
            ],
            chapter: Some(1),
            ..Default::default()
        };
        assert_eq!(state.chapter_at(-1.0), None);
        assert_eq!(state.chapter_at(0.0), Some(0));
        assert_eq!(state.chapter_at(9.99), Some(0));
        assert_eq!(state.chapter_at(10.0), Some(1));
        assert_eq!(state.chapter_at(300.0), Some(2));
        assert_eq!(
            state.current_chapter().map(Chapter::label).as_deref(),
            Some("Chapter 2")
        );
        assert_eq!(PlaybackState::default().chapter_at(5.0), None);
        assert_eq!(PlaybackState::default().current_chapter(), None);
    }

    #[test]
    fn loop_mode_cycles_off_file_playlist() {
        assert_eq!(LoopMode::default(), LoopMode::Off);
        assert_eq!(LoopMode::Off.next(), LoopMode::File);
        assert_eq!(LoopMode::File.next(), LoopMode::Playlist);
        assert_eq!(LoopMode::Playlist.next(), LoopMode::Off);
    }

    #[test]
    fn speed_toggle_returns_to_the_configured_value() {
        assert_eq!(toggle_speed(1.0, 1.75), 1.75);
        assert_eq!(toggle_speed(1.75, 1.75), 1.0);
        assert_eq!(toggle_speed(1.0004, 2.0), 2.0);
    }

    #[test]
    fn speed_steps_stay_inside_the_presets() {
        assert_eq!(speed_step(1.0, 1), 1.25);
        assert_eq!(speed_step(1.0, -1), 0.75);
        assert_eq!(speed_step(0.25, -1), 0.25);
        assert_eq!(speed_step(4.0, 1), 4.0);
        assert_eq!(speed_step(1.13, 1), 1.25);
        // Off-grid custom speeds step in the asked direction.
        assert_eq!(speed_step(1.75, 1), 2.0);
        assert_eq!(speed_step(1.75, -1), 1.5);
        assert_eq!(speed_step(3.5, 1), 4.0);
        assert_eq!(speed_step(0.3, -1), 0.25);
        assert_eq!(speed_step(f64::NAN, 1), 1.0);
        assert_eq!(toggle_speed(1.0, f64::NAN), 1.0);
        assert_eq!(toggle_speed(1.0, 9.0), 4.0);
    }

    #[test]
    fn ass_override_parses_case_insensitively_and_rejects_typos() {
        let parse = |raw: &str| serde_json::from_str::<AssOverride>(&format!("\"{raw}\""));
        assert_eq!(parse("force").unwrap(), AssOverride::Force);
        assert_eq!(parse("Force").unwrap(), AssOverride::Force);
        assert_eq!(parse(" scale ").unwrap(), AssOverride::Scale);
        assert!(parse("forse").is_err());
    }

    #[test]
    fn subtitle_style_clamps_to_schema_ranges() {
        let style = SubtitleStyle {
            scale: f64::NAN,
            position: 140,
            font_size: -10.0,
            border_size: 99.0,
            margin_x: -50,
            text_opacity: 300,
            ..Default::default()
        }
        .clamped();
        assert_eq!(style.scale, 1.0);
        assert_eq!(style.position, 100);
        assert_eq!(style.font_size, 1.0);
        assert_eq!(style.border_size, 10.0);
        assert_eq!(style.margin_x, 0);
        assert_eq!(style.text_opacity, 100);
    }

    #[test]
    fn media_info_text_names_every_row_and_omits_empty_sections() {
        let mut info = MediaInfo::default();
        info.file.push(("Container".into(), "Matroska".into()));
        info.audio.push(("Codec".into(), "AAC".into()));
        info.playback.push(("Renderer".into(), "Mesa Intel".into()));
        let text = info.as_text();
        assert!(text.contains("File"));
        assert!(text.contains("Container: Matroska"));
        assert!(text.contains("Audio"));
        assert!(text.contains("Codec: AAC"));
        assert!(text.contains("Playback"));
        assert!(text.contains("Renderer: Mesa Intel"));
        assert!(!text.contains("Video"));
        assert!(!text.contains("Subtitles"));
    }

    #[test]
    fn no_file_gives_empty_view() {
        assert_eq!(view_for_state(&PlaybackState::default()), View::Empty);
    }

    #[test]
    fn error_gives_error_view() {
        let mut state = PlaybackState::default();
        state.fail(CeriumError::decode());
        assert_eq!(view_for_state(&state), View::Error);
    }

    #[test]
    fn loading_gives_loading_view() {
        let state = PlaybackState {
            phase: Phase::Loading,
            pending_path: Some(PathBuf::from("clip.mkv")),
            ..Default::default()
        };
        assert_eq!(view_for_state(&state), View::Loading);
    }

    #[test]
    fn engine_details_stay_out_of_the_primary_message() {
        let error = CeriumError::engine_init("mpv: option not found");
        assert_eq!(error.kind, ErrorKind::EngineInit);
        assert_eq!(error.message, "Cerium could not start its playback engine.");
        assert_eq!(error.detail.as_deref(), Some("mpv: option not found"));
    }

    #[test]
    fn render_init_has_its_own_kind_and_detail() {
        let error = CeriumError::render_init("no GL context");
        assert_eq!(error.kind, ErrorKind::RenderInit);
        assert_eq!(error.message, "Cerium could not create the video renderer.");
        assert_eq!(error.detail.as_deref(), Some("no GL context"));
    }

    #[test]
    fn view_follows_track_types_not_the_extension() {
        let mut state = PlaybackState {
            phase: Phase::Ready,
            path: Some(PathBuf::from("song.mp3")),
            has_video: true,
            ..Default::default()
        };
        assert_eq!(view_for_state(&state), View::Video);

        state.path = Some(PathBuf::from("clip.mkv"));
        state.has_video = false;
        assert_eq!(view_for_state(&state), View::AudioOnly);

        // A cover is artwork, not a video track.
        state.has_cover = true;
        assert_eq!(view_for_state(&state), View::AudioOnly);
    }

    #[test]
    fn open_error_keeps_ready_playback() {
        let mut state = PlaybackState {
            phase: Phase::Ready,
            path: Some(PathBuf::from("clip.mkv")),
            has_video: true,
            ..Default::default()
        };
        state.report_open_error(CeriumError::file_not_found());
        assert_eq!(view_for_state(&state), View::Video);
        assert!(state.notice.is_some());
        assert!(state.error.is_none());
    }

    #[test]
    fn open_error_without_playback_fails() {
        let mut state = PlaybackState::default();
        state.report_open_error(CeriumError::file_not_found());
        assert_eq!(view_for_state(&state), View::Error);
    }
}
