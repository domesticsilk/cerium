use std::path::Path;
use std::time::{Duration, Instant};

use libmpv2::events::PropertyData;

use crate::settings::{
    schema::{build_eq_filter, normalize_hex, AudioSettings, VideoSettings},
    ScreenshotFormat, ShaderPreset, SubtitleSettings, VolumeLimit,
};
use crate::state::{
    AspectMode, AudioDevice, CeriumError, Chapter, LoopMode, MediaInfo, Phase, Picture,
    PlaybackState, TrackInfo,
};
use crate::time::clock;

pub type PlayerError = libmpv2::Error;

/// Turn off the mpv features Cerium replaces or never offers: user config and
/// Lua UI scripts, ytdl, and default input bindings. Every core starts quiet.
pub(crate) fn quiet_mpv(init: &libmpv2::MpvInitializer) -> Result<(), libmpv2::Error> {
    for (option, value) in [
        ("config", "no"),
        ("osc", "no"),
        ("ytdl", "no"),
        ("load-scripts", "no"),
        ("load-commands", "no"),
        ("load-console", "no"),
        ("load-context-menu", "no"),
        ("load-positioning", "no"),
        ("load-select", "no"),
        ("load-stats-overlay", "no"),
        ("load-auto-profiles", "no"),
        ("input-default-bindings", "no"),
    ] {
        // Best effort: several of these script toggles only exist on
        // newer libmpv (load-console and friends arrived after 0.37).
        // An unknown option must not stop the player from starting on
        // the libmpv a distro actually ships.
        if let Err(error) = init.set_option(option, value) {
            log::debug!("mpv option {option} unavailable: {error}");
        }
    }
    Ok(())
}

const LOAD_TIMEOUT: Duration = Duration::from_secs(10);
const POSITION_POLL: Duration = Duration::from_millis(100);

struct RawTrack {
    kind: String,
    albumart: bool,
    id: i64,
    title: String,
    lang: String,
    codec: String,
    channels: i64,
    external: bool,
    forced: bool,
    default: bool,
}

struct TrackReport {
    audio: Vec<TrackInfo>,
    subtitles: Vec<TrackInfo>,
    has_video: bool,
    has_cover: bool,
}

enum Value {
    Str(String),
    Flag(bool),
    Int64(i64),
    Double(f64),
    None,
}

impl From<PropertyData<'_>> for Value {
    fn from(change: PropertyData<'_>) -> Self {
        match change {
            PropertyData::Str(value) | PropertyData::OsdStr(value) => Value::Str(value.to_string()),
            PropertyData::Flag(value) => Value::Flag(value),
            PropertyData::Int64(value) => Value::Int64(value),
            PropertyData::Double(value) => Value::Double(value),
            PropertyData::None => Value::None,
        }
    }
}

/// mpv colours are `#AARRGGBB`; opacity is a percentage.
fn subtitle_color(color: &str, opacity: i32) -> String {
    let rgb = normalize_hex(color).unwrap_or_else(|| "#000000".to_string());
    let alpha = (opacity.clamp(0, 100) * 255 + 50) / 100;
    format!("#{alpha:02X}{}", &rgb[1..])
}

fn has_real_video(tracks: &[RawTrack]) -> bool {
    tracks
        .iter()
        .any(|track| track.kind == "video" && !track.albumart)
}

fn has_album_art(tracks: &[RawTrack]) -> bool {
    tracks
        .iter()
        .any(|track| track.kind == "video" && track.albumart)
}

pub struct Player {
    mpv: libmpv2::Mpv,
    paused: bool,
    eof: bool,
    load_started: Option<Instant>,
    /// Loads issued whose `StartFile` has not arrived yet. `EndFile` and
    /// `FileLoaded` events seen while this is non-zero belong to the file
    /// being replaced, not the one loading.
    awaiting_start: u32,
    last_time_poll: Option<Instant>,
    tracks_dirty: bool,
    chapters_dirty: bool,
    media_info_dirty: bool,
    shader_preset: ShaderPreset,
    /// CAS sharpening appended after the preset chain.
    sharpen: bool,
    /// Video height the current shader chain was built for.
    shader_height: Option<u32>,
    /// The EQ `af` value currently installed under `@cerium-eq`, empty
    /// when none is. Compared before touching mpv so re-applying the same
    /// settings never rebuilds the audio chain (an audible pop).
    eq_filter: String,
    /// Whether `@cerium-norm` is currently installed.
    normalizer: bool,
    desired_crop: AspectMode,
    applied_crop: AspectMode,
}

impl Player {
    pub fn new() -> Result<Self, PlayerError> {
        let mpv = libmpv2::Mpv::with_initializer(|init| {
            quiet_mpv(&init)?;
            init.set_option("vo", "libmpv")?;
            init.set_option("force-window", "no")?;
            init.set_option("hwdec", "auto-safe")?;
            init.set_option("audio-pitch-correction", "yes")?;
            // The render API otherwise blocks each frame until the video's due
            // time, pinning the whole UI to the video frame rate.
            init.set_option("video-timing-offset", "0")?;
            Ok(())
        })?;
        let player = Self {
            mpv,
            paused: false,
            eof: false,
            load_started: None,
            awaiting_start: 0,
            last_time_poll: None,
            tracks_dirty: false,
            chapters_dirty: false,
            media_info_dirty: false,
            shader_preset: ShaderPreset::Off,
            sharpen: false,
            shader_height: None,
            eq_filter: String::new(),
            normalizer: false,
            desired_crop: AspectMode::Auto,
            applied_crop: AspectMode::Auto,
        };
        player.observe();
        Ok(player)
    }

    fn observe(&self) {
        let properties = [
            ("pause", libmpv2::Format::Flag),
            ("volume", libmpv2::Format::Double),
            ("mute", libmpv2::Format::Flag),
            ("eof-reached", libmpv2::Format::Flag),
            ("path", libmpv2::Format::String),
            ("duration", libmpv2::Format::Double),
            ("speed", libmpv2::Format::Double),
            // Choice properties: "no", "inf", "force" or a repeat count.
            // Observing them as Flag never delivers a usable value.
            ("loop-file", libmpv2::Format::String),
            ("loop-playlist", libmpv2::Format::String),
            ("video-params/h", libmpv2::Format::Int64),
            ("track-list/count", libmpv2::Format::Int64),
            ("chapters", libmpv2::Format::Int64),
            ("chapter", libmpv2::Format::Int64),
            ("aid", libmpv2::Format::Int64),
            ("sid", libmpv2::Format::Int64),
            ("sub-visibility", libmpv2::Format::Flag),
            ("hwdec-current", libmpv2::Format::String),
            ("hwdec-interop", libmpv2::Format::String),
        ];
        for (index, (name, format)) in properties.into_iter().enumerate() {
            if let Err(error) = self.mpv.observe_property(name, format, index as u64 + 1) {
                log::warn!("could not observe {name}: {error}");
            }
        }
    }

    /// Write a property, logging instead of silently swallowing failures
    /// (wrong names and values differ across libmpv versions).
    fn set_logged(&self, name: &str, result: Result<(), libmpv2::Error>) {
        if let Err(error) = result {
            log::debug!("could not set {name}: {error}");
        }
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

    /// Clear everything that belonged to the previous file. Session state
    /// (volume, loop, shuffle, picture, subtitle style) survives.
    fn clear_file_state(state: &mut PlaybackState) {
        state.position = 0.0;
        state.duration = 0.0;
        // Speed is session state and resets per file (PLY-05); loop survives.
        state.speed = 1.0;
        state.playing = false;
        state.error = None;
        state.notice = None;
        state.track_title.clear();
        state.track_artist.clear();
        state.track_album.clear();
        state.audio_tracks.clear();
        state.subtitle_tracks.clear();
        state.chapters.clear();
        state.chapter = None;
        state.loop_a = None;
        state.loop_b = None;
        state.has_video = false;
        state.has_cover = false;
        state.audio_id = None;
        state.subtitle_id = None;
        state.rotation = 0;
        state.flip_h = false;
        state.flip_v = false;
        state.aspect = AspectMode::Auto;
        state.crop = AspectMode::Auto;
        state.audio_delay = 0.0;
        state.sub_delay = 0.0;
        state.hwdec = None;
        state.hwdec_interop = None;
        state.media_info = MediaInfo::default();
    }

    pub fn load(&mut self, path: &Path, state: &mut PlaybackState) -> Result<(), CeriumError> {
        let metadata = std::fs::metadata(path).map_err(open_error)?;
        if !metadata.is_file() {
            return Err(CeriumError::new(
                crate::state::ErrorKind::Unsupported,
                "That path is not a file.",
            ));
        }
        // libmpv takes C strings; a lossy conversion would open the wrong
        // path or fail with a misleading error.
        let Some(name) = path.to_str() else {
            return Err(CeriumError::new(
                crate::state::ErrorKind::Unsupported,
                "Cerium can't open a file whose name isn't valid UTF-8.",
            ));
        };
        self.mpv
            .command("loadfile", &[name, "replace"])
            .map_err(CeriumError::engine)?;
        self.awaiting_start = self.awaiting_start.saturating_add(1);
        // mpv keeps `pause` across files; the pause it set at EOF would
        // otherwise freeze the next queue entry. A load always plays.
        self.set_logged("pause", self.mpv.set_property("pause", false));

        Self::clear_file_state(state);
        state.phase = Phase::Loading;
        state.pending_path = Some(path.to_path_buf());
        state.path = Some(path.to_path_buf());
        self.set_logged("speed", self.mpv.set_property("speed", 1.0));
        self.set_ab_loop(None, None);
        self.set_rotation(0);
        self.set_flip(false, false);
        self.set_aspect(AspectMode::Auto);
        let _ = self.set_crop(AspectMode::Auto);
        self.set_audio_delay(0.0);
        self.set_sub_delay(0.0);
        self.eof = false;
        self.tracks_dirty = false;
        self.chapters_dirty = false;
        self.media_info_dirty = false;
        self.shader_height = None;
        self.last_time_poll = None;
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
            // With keep-open=no the file may already be unloaded; only
            // unpause when the rewind actually landed.
            match self.mpv.command("seek", &["0", "absolute"]) {
                Ok(()) => self.set_logged("pause", self.mpv.set_property("pause", false)),
                Err(error) => log::debug!("replay seek failed: {error}"),
            }
            return;
        }
        let paused: bool = self.mpv.get_property("pause").unwrap_or(false);
        self.set_logged("pause", self.mpv.set_property("pause", !paused));
    }

    /// Unload the current file and return to the empty state.
    pub fn stop(&mut self, state: &mut PlaybackState) {
        if let Err(error) = self.mpv.command("stop", &[]) {
            log::debug!("stop failed: {error}");
        }
        Self::clear_file_state(state);
        state.phase = Phase::Empty;
        state.path = None;
        state.pending_path = None;
        self.paused = false;
        self.eof = false;
        self.awaiting_start = 0;
        self.tracks_dirty = false;
        self.chapters_dirty = false;
        self.media_info_dirty = false;
        self.shader_height = None;
        self.desired_crop = AspectMode::Auto;
        self.applied_crop = AspectMode::Auto;
        self.last_time_poll = None;
        self.load_started = None;
    }

    pub fn seek_to(&mut self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        let value = seconds.max(0.0).to_string();
        if let Err(error) = self.mpv.command("seek", &[&value, "absolute"]) {
            log::debug!("seek failed: {error}");
        }
    }

    /// Jump to the previous or next chapter; mpv clamps at the ends.
    pub fn seek_chapter(&mut self, delta: i64) {
        let count: i64 = self.mpv.get_property("chapters").unwrap_or(0);
        if count == 0 {
            return;
        }
        let delta = delta.to_string();
        if let Err(error) = self.mpv.command("add", &["chapter", &delta]) {
            log::debug!("chapter skip failed: {error}");
        }
    }

    pub fn set_volume(&mut self, volume: f64, limit: VolumeLimit) {
        if !volume.is_finite() {
            return;
        }
        let volume = limit.clamp(volume);
        self.set_logged("volume", self.mpv.set_property("volume", volume));
        // Turning the level up is an implicit unmute, like every desktop player.
        if volume > 0.0 {
            self.set_logged("mute", self.mpv.set_property("mute", false));
        }
    }

    pub fn toggle_mute(&mut self) {
        let muted: bool = self.mpv.get_property("mute").unwrap_or(false);
        self.set_logged("mute", self.mpv.set_property("mute", !muted));
    }

    pub fn set_speed(&mut self, speed: f64) {
        if speed.is_finite() {
            self.set_logged(
                "speed",
                self.mpv.set_property("speed", speed.clamp(0.25, 4.0)),
            );
        }
    }

    /// Step one frame and hold on it; frame stepping is a paused action.
    pub fn frame_step(&mut self, forward: bool) {
        self.set_logged("pause", self.mpv.set_property("pause", true));
        let command = if forward {
            "frame-step"
        } else {
            "frame-back-step"
        };
        if let Err(error) = self.mpv.command(command, &[]) {
            log::debug!("{command} failed: {error}");
        }
    }

    /// Stop means rewind and hold, not unload: the playlist and the file stay.
    pub fn stop_playback(&mut self, state: &mut PlaybackState) {
        if state.path.is_none() {
            return;
        }
        // With keep-open=no an ended file is already unloaded and the seek
        // fails; claiming Ready then would strand the UI on an empty core.
        let rewound = self.mpv.command("seek", &["0", "absolute"]).is_ok();
        self.set_logged("pause", self.mpv.set_property("pause", true));
        state.playing = false;
        if rewound {
            state.position = 0.0;
            self.eof = false;
            if state.phase == Phase::Ended {
                state.phase = Phase::Ready;
            }
        }
    }

    pub fn set_loop(&mut self, mode: LoopMode) {
        let (file, playlist) = match mode {
            LoopMode::Off => ("no", "no"),
            LoopMode::File => ("inf", "no"),
            // The app owns queue wrapping (mpv holds one entry), so
            // Playlist also leaves both mpv loops off.
            LoopMode::Playlist => ("no", "no"),
        };
        self.set_logged("loop-file", self.mpv.set_property("loop-file", file));
        self.set_logged(
            "loop-playlist",
            self.mpv.set_property("loop-playlist", playlist),
        );
    }

    /// `None` disables the corresponding A–B endpoint. Non-finite or
    /// negative points are dropped, as is a B that does not follow A.
    pub fn set_ab_loop(&mut self, a: Option<f64>, b: Option<f64>) {
        let point =
            |value: Option<f64>| value.filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
        let a = point(a);
        let mut b = point(b);
        if let (Some(start), Some(end)) = (a, b) {
            if end <= start {
                log::debug!("ignoring A-B loop end {end} at or before start {start}");
                b = None;
            }
        }
        let a = a.map_or_else(|| "no".to_string(), |seconds| seconds.to_string());
        let b = b.map_or_else(|| "no".to_string(), |seconds| seconds.to_string());
        self.set_logged("ab-loop-a", self.mpv.set_property("ab-loop-a", a.as_str()));
        self.set_logged("ab-loop-b", self.mpv.set_property("ab-loop-b", b.as_str()));
    }

    pub fn set_rotation(&mut self, degrees: i32) {
        let degrees = degrees.rem_euclid(360);
        self.set_logged(
            "video-rotate",
            self.mpv.set_property("video-rotate", degrees.to_string()),
        );
    }

    /// Rebuilds the whole filter chain; Cerium adds no other video filters.
    pub fn set_flip(&mut self, horizontal: bool, vertical: bool) {
        let mut filters = Vec::new();
        if horizontal {
            filters.push("hflip");
        }
        if vertical {
            filters.push("vflip");
        }
        self.set_logged(
            "vf",
            self.mpv.set_property("vf", filters.join(",").as_str()),
        );
    }

    pub fn set_aspect(&mut self, aspect: AspectMode) {
        self.set_logged(
            "video-aspect-override",
            self.mpv
                .set_property("video-aspect-override", aspect.property()),
        );
    }

    pub fn set_audio_delay(&mut self, seconds: f64) {
        if seconds.is_finite() {
            self.set_logged(
                "audio-delay",
                self.mpv
                    .set_property("audio-delay", seconds.clamp(-10.0, 10.0)),
            );
        }
    }

    pub fn set_sub_delay(&mut self, seconds: f64) {
        if seconds.is_finite() {
            self.set_logged(
                "sub-delay",
                self.mpv
                    .set_property("sub-delay", seconds.clamp(-10.0, 10.0)),
            );
        }
    }

    /// Crop the picture to a centred aspect preset. mpv clears the crop with
    /// an empty value; `no` is rejected. A crop asked for before the video
    /// size is known is remembered and applied by `sync_state` once it is.
    pub fn set_crop(&mut self, crop: AspectMode) -> Result<(), String> {
        self.desired_crop = crop;
        let Some(ratio) = crop.ratio() else {
            self.set_logged("video-crop", self.mpv.set_property("video-crop", ""));
            self.applied_crop = crop;
            return Ok(());
        };
        let width: i64 = self.mpv.get_property("width").unwrap_or(0);
        let height: i64 = self.mpv.get_property("height").unwrap_or(0);
        if width <= 0 || height <= 0 {
            return Err("The video size is not ready yet.".to_string());
        }
        let (x, y, w, h) = crop_rect(width, height, ratio);
        self.mpv
            .set_property("video-crop", format!("{w}x{h}+{x}+{y}").as_str())
            .map_err(|error| error.to_string())?;
        self.applied_crop = crop;
        Ok(())
    }

    pub fn apply_picture(&mut self, picture: Picture) {
        let picture = picture.clamped();
        for (name, value) in [
            ("video-zoom", picture.zoom),
            ("brightness", picture.brightness),
            ("contrast", picture.contrast),
            ("saturation", picture.saturation),
            ("gamma", picture.gamma),
            ("hue", picture.hue),
        ] {
            self.set_logged(name, self.mpv.set_property(name, value));
        }
    }

    pub fn set_screenshot_format(&mut self, format: ScreenshotFormat) {
        self.set_logged(
            "screenshot-format",
            self.mpv.set_property("screenshot-format", format.mpv()),
        );
    }

    /// Write the current frame, subtitles included, to `path`.
    pub fn screenshot(&mut self, path: &Path, format: ScreenshotFormat) -> Result<(), PlayerError> {
        self.set_screenshot_format(format);
        if path.to_str().is_none() {
            // PlayerError is libmpv's error type and cannot carry this;
            // the lossy name will simply fail in mpv, so say why in the log.
            log::warn!("screenshot path is not valid UTF-8: {}", path.display());
        }
        let path = path.to_string_lossy();
        self.mpv
            .command("screenshot-to-file", &[path.as_ref(), "subtitles"])
    }

    pub fn drain_events(&mut self, state: &mut PlaybackState) {
        while let Some(event) = self.mpv.wait_event(0.0) {
            match event {
                Err(error) => {
                    // Property and command-reply errors ride this channel
                    // too; they are not fatal. A file that truly fails
                    // reports EndFile(Error), and a stuck load times out.
                    log::warn!("mpv event error (ignored): {error}");
                }
                Ok(libmpv2::events::Event::StartFile) => {
                    self.awaiting_start = self.awaiting_start.saturating_sub(1);
                }
                Ok(libmpv2::events::Event::PropertyChange { name, change, .. }) => {
                    let name = name.to_string();
                    let change = Value::from(change);
                    self.apply_property(&name, change, state);
                }
                Ok(libmpv2::events::Event::FileLoaded) => {
                    if self.awaiting_start > 0 {
                        // The file being replaced finished loading after a
                        // newer load was already issued.
                        log::debug!("ignoring stale FileLoaded");
                        continue;
                    }
                    self.load_started = None;
                    self.eof = false;
                    state.phase = Phase::Ready;
                    state.pending_path = None;
                    state.error = None;
                    if let Ok(path) = self.mpv.get_property::<String>("path") {
                        if !path.is_empty() {
                            state.path = Some(path.into());
                        }
                    }
                    self.tracks_dirty = true;
                    self.chapters_dirty = true;
                    // Built in sync_state, after tracks and has_video sync.
                    self.media_info_dirty = true;
                    let hwdec = self
                        .mpv
                        .get_property::<String>("hwdec-current")
                        .unwrap_or_default();
                    log::debug!("file loaded (hwdec {hwdec:?})");
                    if let Err(error) = self.refresh_shaders() {
                        log::warn!("shaders: {error}");
                        state.notice = Some(format!("Video shaders could not be applied: {error}"));
                    }
                    self.refresh_playing(state);
                    self.refresh_tags(state);
                }
                Ok(libmpv2::events::Event::EndFile(reason)) => {
                    if self.awaiting_start > 0 {
                        // The replaced file ending; the new load has not
                        // started yet, so its timeout and phase stay intact.
                        log::debug!("ignoring stale EndFile");
                        continue;
                    }
                    self.load_started = None;
                    if reason == libmpv2::mpv_end_file_reason::Error {
                        let error = end_file_error(state.phase);
                        log::warn!("file ended with an error: {}", error.message);
                        state.fail(error);
                    } else if reason == libmpv2::mpv_end_file_reason::Eof
                        && state.phase != Phase::Error
                    {
                        self.eof = true;
                        state.phase = Phase::Ended;
                        state.playing = false;
                        state.pending_path = None;
                    }
                }
                Ok(_) => {}
            }
        }
    }

    fn refresh_tags(&self, state: &mut PlaybackState) {
        let text = |key: &str| {
            self.mpv
                .get_property::<String>(key)
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        };
        state.track_title = text("metadata/by-key/Title").unwrap_or_default();
        state.track_artist = text("metadata/by-key/Artist")
            .or_else(|| text("metadata/by-key/Album_Artist"))
            .unwrap_or_default();
        state.track_album = text("metadata/by-key/Album").unwrap_or_default();
    }

    /// What mpv actually decoded; the app adds the renderer before showing it.
    pub fn media_info(&self, state: &PlaybackState) -> MediaInfo {
        let mut info = MediaInfo::default();
        let text = |name: &str| self.mpv.get_property::<String>(name).ok();
        let number = |name: &str| self.mpv.get_property::<i64>(name).ok();

        if let Some(name) = text("filename").filter(|value| !value.is_empty()) {
            info.file.push(("Name".into(), name));
        }
        for (label, key) in [
            ("Title", "metadata/by-key/Title"),
            ("Album", "metadata/by-key/Album"),
        ] {
            if let Some(value) = text(key).filter(|value| !value.trim().is_empty()) {
                info.file.push((label.into(), value.trim().to_string()));
            }
        }
        // Same Album_Artist fallback as refresh_tags.
        if let Some(artist) = text("metadata/by-key/Artist")
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                text("metadata/by-key/Album_Artist").filter(|value| !value.trim().is_empty())
            })
        {
            info.file.push(("Artist".into(), artist.trim().to_string()));
        }
        if let Some(format) = text("file-format").filter(|value| !value.is_empty()) {
            info.file.push(("Container".into(), format));
        }
        if let Some(size) = text("file-size").filter(|value| !value.is_empty()) {
            info.file.push(("Size".into(), file_size(&size)));
        }
        if state.duration.is_finite() && state.duration > 0.0 {
            info.file.push(("Duration".into(), clock(state.duration)));
        }

        if state.has_video {
            if let Some(codec) = text("video-codec").filter(|value| !value.is_empty()) {
                info.video.push(("Codec".into(), codec));
            }
            let width = number("video-params/w").or_else(|| number("width"));
            let height = number("video-params/h").or_else(|| number("height"));
            if let (Some(width), Some(height)) = (width, height) {
                if width > 0 && height > 0 {
                    info.video
                        .push(("Resolution".into(), format!("{width} × {height}")));
                }
            }
            if let Some(fps) = self
                .mpv
                .get_property::<f64>("container-fps")
                .ok()
                .filter(|fps| fps.is_finite() && *fps > 0.0)
                .or_else(|| {
                    self.mpv
                        .get_property::<f64>("estimated-vf-fps")
                        .ok()
                        .filter(|fps| fps.is_finite() && *fps > 0.0)
                })
            {
                info.video.push(("Frame rate".into(), frame_rate(fps)));
            }
            if let Some(format) = text("video-params/pixelformat").filter(|value| !value.is_empty())
            {
                info.video.push(("Pixel format".into(), format));
            }
            if let Some(bitrate) = number("video-bitrate").filter(|value| *value > 0) {
                info.video
                    .push(("Bitrate".into(), format!("{} kbps", bitrate / 1000)));
            }
        }

        // Only the selected track is "the" track; a disabled selection
        // must not silently report track 1.
        let selected_audio = state
            .audio_tracks
            .iter()
            .find(|track| Some(track.id) == state.audio_id);
        if let Some(track) = selected_audio {
            info.audio.push(("Track".into(), track.label()));
        } else if !state.audio_tracks.is_empty() {
            info.audio.push(("Track".into(), "Off".into()));
        }
        if let Some(codec) = text("audio-codec").filter(|value| !value.is_empty()) {
            info.audio.push(("Codec".into(), codec));
        }
        if let Some(rate) = number("audio-params/samplerate").filter(|value| *value > 0) {
            info.audio
                .push(("Sample rate".into(), format!("{rate} Hz")));
        }
        if let Some(channels) = selected_audio
            .map(|track| track.channels)
            .filter(|channels| *channels > 0)
        {
            info.audio.push(("Channels".into(), channels.to_string()));
        }
        if let Some(bitrate) = number("audio-bitrate").filter(|value| *value > 0) {
            info.audio
                .push(("Bitrate".into(), format!("{} kbps", bitrate / 1000)));
        }

        for (index, track) in state.subtitle_tracks.iter().enumerate() {
            info.subtitles
                .push((format!("Track {}", index + 1), track.label()));
        }

        let hwdec = state.hwdec.as_deref().unwrap_or("no");
        let decoding = if hwdec.is_empty() || hwdec == "no" {
            "software".to_string()
        } else if let Some(interop) = state
            .hwdec_interop
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            format!("{hwdec} ({interop})")
        } else {
            hwdec.to_string()
        };
        info.playback.push(("Hardware decoding".into(), decoding));
        let version = self.version();
        if !version.is_empty() {
            info.playback.push(("mpv".into(), version));
        }
        if let Some(ffmpeg) = text("ffmpeg-version").filter(|value| !value.is_empty()) {
            info.playback.push(("FFmpeg".into(), ffmpeg));
        }
        info
    }

    fn apply_property(&mut self, name: &str, change: Value, state: &mut PlaybackState) {
        match (name, change) {
            ("pause", Value::Flag(paused)) => {
                self.paused = paused;
                self.refresh_playing(state);
            }
            ("eof-reached", Value::Flag(eof)) => {
                self.eof = eof;
                self.refresh_playing(state);
            }
            ("volume", Value::Double(volume)) => {
                if volume.is_finite() {
                    state.volume = volume.clamp(0.0, 130.0);
                }
            }
            ("mute", Value::Flag(muted)) => state.muted = muted,
            ("path", Value::Str(path)) => {
                if !path.is_empty() {
                    state.path = Some(path.into());
                }
            }
            ("duration", Value::Double(duration)) => {
                state.duration = if duration.is_finite() && duration > 0.0 {
                    duration
                } else {
                    0.0
                };
            }
            ("speed", Value::Double(speed)) => {
                if speed.is_finite() && speed > 0.0 {
                    state.speed = speed.clamp(0.25, 4.0);
                }
            }
            ("loop-file", Value::Str(value)) => {
                state.loop_mode = loop_mode_after(state.loop_mode, LoopMode::File, &value);
            }
            ("loop-playlist", Value::Str(value)) => {
                state.loop_mode = loop_mode_after(state.loop_mode, LoopMode::Playlist, &value);
            }
            ("video-params/h", Value::Int64(height)) => {
                let height = height.clamp(0, u32::MAX as i64) as u32;
                if height > 0
                    && (self.shader_preset != ShaderPreset::Off || self.sharpen)
                    && self.shader_height != Some(height)
                {
                    // The height was unknown at FileLoaded, or the stream
                    // changed tier; (re)build the chain for it now.
                    if let Err(error) = self.refresh_shaders() {
                        log::warn!("shaders: {error}");
                        state.notice = Some(format!("Video shaders could not be applied: {error}"));
                    }
                }
            }
            ("track-list/count", Value::Int64(_)) => self.tracks_dirty = true,
            ("chapters", Value::Int64(_)) => self.chapters_dirty = true,
            // mpv reports -1 before the first chapter starts.
            ("chapter", Value::Int64(index)) => {
                state.chapter = (index >= 0).then_some(index as usize)
            }
            ("chapter", Value::None) => state.chapter = None,
            ("aid", Value::Int64(id)) => state.audio_id = (id > 0).then_some(id),
            ("aid", Value::None) => state.audio_id = None,
            ("sid", Value::Int64(id)) => state.subtitle_id = (id > 0).then_some(id),
            ("sid", Value::None) => state.subtitle_id = None,
            ("sub-visibility", Value::Flag(visible)) => state.subtitles_visible = visible,
            ("hwdec-current", Value::Str(value)) => {
                state.hwdec = (!value.is_empty()).then_some(value);
                self.media_info_dirty = true;
            }
            ("hwdec-interop", Value::Str(value)) => {
                state.hwdec_interop = (!value.is_empty()).then_some(value);
            }
            _ => {}
        }
    }

    fn refresh_playing(&self, state: &mut PlaybackState) {
        // Ended stays playable: seeking back clears eof and resumes the file.
        state.playing =
            matches!(state.phase, Phase::Ready | Phase::Ended) && !self.paused && !self.eof;
    }

    pub fn sync_state(&mut self, state: &mut PlaybackState) {
        if state.phase == Phase::Loading {
            if let Some(started) = self.load_started {
                if started.elapsed() >= LOAD_TIMEOUT {
                    self.load_started = None;
                    self.awaiting_start = 0;
                    // Cancel the stuck load so it cannot revive the error
                    // screen with a late FileLoaded.
                    if let Err(error) = self.mpv.command("stop", &[]) {
                        log::debug!("stopping timed-out load failed: {error}");
                    }
                    let error = CeriumError::load_timeout();
                    log::warn!("{}", error.message);
                    state.fail(error);
                }
            }
        }
        if self.tracks_dirty && matches!(state.phase, Phase::Ready | Phase::Ended) {
            self.tracks_dirty = false;
            // keep-open=no unloads the file at EOF and reports an empty track
            // list; keep the last known tracks so a finished video stays a video.
            let count: i64 = self.mpv.get_property("track-list/count").unwrap_or(0);
            if state.phase != Phase::Ended || count > 0 {
                let tracks = self.track_lists();
                state.audio_tracks = tracks.audio;
                state.subtitle_tracks = tracks.subtitles;
                state.has_video = tracks.has_video;
                state.has_cover = tracks.has_cover;
                self.media_info_dirty = true;
                log::debug!(
                    "tracks: video={} cover={} audio={} subtitles={}",
                    tracks.has_video,
                    tracks.has_cover,
                    state.audio_tracks.len(),
                    state.subtitle_tracks.len()
                );
            }
        }
        if self.chapters_dirty && matches!(state.phase, Phase::Ready | Phase::Ended) {
            self.chapters_dirty = false;
            // Same keep-open=no guard as tracks: an unloaded ended file
            // reports no chapters, which must not erase the known list.
            let count: i64 = self.mpv.get_property("chapters").unwrap_or(0);
            if state.phase != Phase::Ended || count > 0 {
                state.chapters = self.chapter_list();
                state.chapter = self
                    .mpv
                    .get_property::<i64>("chapter")
                    .ok()
                    .filter(|index| *index >= 0)
                    .map(|index| index as usize);
                log::debug!(
                    "chapters: {} current={:?}",
                    state.chapters.len(),
                    state.chapter
                );
            }
        }
        if self.media_info_dirty && matches!(state.phase, Phase::Ready | Phase::Ended) {
            self.media_info_dirty = false;
            state.media_info = self.media_info(state);
        }
        if self.desired_crop != self.applied_crop
            && matches!(state.phase, Phase::Ready | Phase::Ended)
        {
            // A crop requested during loading, now that the size is known.
            let width: i64 = self.mpv.get_property("width").unwrap_or(0);
            let height: i64 = self.mpv.get_property("height").unwrap_or(0);
            if width > 0 && height > 0 {
                if let Err(error) = self.set_crop(self.desired_crop) {
                    log::debug!("deferred crop failed: {error}");
                    self.applied_crop = self.desired_crop;
                }
            }
        }
        let now = Instant::now();
        let due = matches!(state.phase, Phase::Ready | Phase::Ended)
            && self
                .last_time_poll
                .is_none_or(|last| now.duration_since(last) >= POSITION_POLL);
        if due {
            self.last_time_poll = Some(now);
            if let Ok(position) = self.mpv.get_property::<f64>("time-pos") {
                if position.is_finite() {
                    state.position = position.max(0.0);
                }
            }
        }
    }

    fn chapter_list(&self) -> Vec<Chapter> {
        let count: i64 = self.mpv.get_property("chapters").unwrap_or(0);
        (0..count.max(0) as usize)
            .map(|index| Chapter {
                index,
                title: self
                    .mpv
                    .get_property(&format!("chapter-list/{index}/title"))
                    .unwrap_or_default(),
                time: self
                    .mpv
                    .get_property::<f64>(&format!("chapter-list/{index}/time"))
                    .ok()
                    .filter(|time| time.is_finite() && *time >= 0.0)
                    .unwrap_or(0.0),
            })
            .collect()
    }

    fn track_lists(&self) -> TrackReport {
        let count: i64 = self.mpv.get_property("track-list/count").unwrap_or(0);
        let raw: Vec<RawTrack> = (0..count)
            .map(|index| {
                let prefix = format!("track-list/{index}");
                RawTrack {
                    kind: self
                        .mpv
                        .get_property(&format!("{prefix}/type"))
                        .unwrap_or_default(),
                    albumart: self
                        .mpv
                        .get_property(&format!("{prefix}/albumart"))
                        .unwrap_or(false),
                    id: self
                        .mpv
                        .get_property(&format!("{prefix}/id"))
                        .unwrap_or_default(),
                    title: self
                        .mpv
                        .get_property(&format!("{prefix}/title"))
                        .unwrap_or_default(),
                    lang: self
                        .mpv
                        .get_property(&format!("{prefix}/lang"))
                        .unwrap_or_default(),
                    codec: self
                        .mpv
                        .get_property(&format!("{prefix}/codec"))
                        .unwrap_or_default(),
                    channels: self
                        .mpv
                        .get_property(&format!("{prefix}/demux-channel-count"))
                        .unwrap_or(0),
                    external: self
                        .mpv
                        .get_property(&format!("{prefix}/external"))
                        .unwrap_or(false),
                    forced: self
                        .mpv
                        .get_property(&format!("{prefix}/forced"))
                        .unwrap_or(false),
                    default: self
                        .mpv
                        .get_property(&format!("{prefix}/default"))
                        .unwrap_or(false),
                }
            })
            .collect();
        let has_video = has_real_video(&raw);
        let has_cover = has_album_art(&raw);
        let mut audio = Vec::new();
        let mut subtitles = Vec::new();
        for track in raw {
            let info = TrackInfo {
                id: track.id,
                title: track.title,
                lang: track.lang,
                codec: track.codec,
                channels: track.channels,
                external: track.external,
                forced: track.forced,
                default: track.default,
            };
            match track.kind.as_str() {
                "audio" => audio.push(info),
                "sub" => subtitles.push(info),
                _ => {}
            }
        }
        TrackReport {
            audio,
            subtitles,
            has_video,
            has_cover,
        }
    }

    /// Adds an external audio file and selects it. mpv drops external tracks
    /// when the next file loads.
    pub fn add_external_audio(&mut self, path: &Path) -> Result<(), String> {
        let Some(name) = path.to_str() else {
            return Err("Cerium can't add an audio file whose name isn't valid UTF-8.".to_string());
        };
        self.mpv
            .command("audio-add", &[name, "select"])
            .map_err(|error| error.to_string())
    }

    pub fn set_track(&mut self, kind: &str, id: i64) {
        let property = match kind {
            "sub" => "sid",
            "audio" => "aid",
            other => {
                log::warn!("unknown track kind {other:?}; ignoring");
                return;
            }
        };
        let value = if id <= 0 {
            "no".to_string()
        } else {
            id.to_string()
        };
        self.set_logged(property, self.mpv.set_property(property, value));
    }

    pub fn audio_devices(&self) -> Vec<AudioDevice> {
        let count = self
            .mpv
            .get_property::<i64>("audio-device-list/count")
            .unwrap_or(0);
        let mut devices = Vec::new();
        for index in 0..count {
            let name = self
                .mpv
                .get_property::<String>(&format!("audio-device-list/{index}/name"))
                .unwrap_or_default();
            let description = self
                .mpv
                .get_property::<String>(&format!("audio-device-list/{index}/description"))
                .unwrap_or_default();
            if !name.is_empty() {
                devices.push(AudioDevice { name, description });
            }
        }
        if let Some(position) = devices.iter().position(|device| device.name == "auto") {
            let auto = devices.remove(position);
            devices.insert(0, auto);
        }
        devices
    }

    /// Sets a listed device, verifies it, and falls back to `auto` on failure.
    pub fn set_audio_device(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        let name = if name.is_empty() { "auto" } else { name };
        let known = name == "auto"
            || self
                .audio_devices()
                .iter()
                .any(|device| device.name == name);
        if known && self.mpv.set_property("audio-device", name).is_ok() {
            let effective: String = self
                .mpv
                .get_property("audio-device")
                .unwrap_or_else(|_| "auto".to_string());
            if effective == name {
                log::debug!("audio device: {effective}");
                return Ok(effective);
            }
        }
        log::warn!("audio device {name:?} unavailable; using auto");
        self.set_logged(
            "audio-device",
            self.mpv.set_property("audio-device", "auto"),
        );
        Err(format!(
            "The audio device “{name}” is unavailable. Using the system default."
        ))
    }

    /// Language preferences apply to the next file mpv loads.
    pub fn set_languages(&mut self, audio: &str, subtitles: &str) {
        self.set_logged("alang", self.mpv.set_property("alang", audio));
        self.set_logged("slang", self.mpv.set_property("slang", subtitles));
    }

    /// Install the EQ and dialogue normalizer as labeled `af` filters, so
    /// each can be replaced or removed without disturbing the other (or
    /// anything else in the chain). Idempotent: applying the settings
    /// already in force touches nothing, so the audio chain is never
    /// rebuilt — and never pops — for an unrelated settings change.
    pub fn apply_audio_filters(&mut self, audio: &AudioSettings) {
        let eq = if audio.eq_enabled {
            build_eq_filter(&audio.eq_bands)
        } else {
            String::new()
        };
        if eq != self.eq_filter {
            if self.replace_af("cerium-eq", &eq) {
                self.eq_filter = eq;
            } else {
                // Leave the record empty so the next apply retries instead
                // of believing a filter that mpv rejected is installed.
                self.eq_filter = String::new();
            }
        }
        if audio.normalizer != self.normalizer {
            let chain = if audio.normalizer {
                "lavfi=[dynaudnorm=f=150:g=15]"
            } else {
                ""
            };
            if self.replace_af("cerium-norm", chain) {
                self.normalizer = audio.normalizer;
            }
        }
        self.set_logged(
            "audio-normalize-downmix",
            self.mpv
                .set_property("audio-normalize-downmix", audio.normalize_downmix),
        );
    }

    /// Replace the filter installed under `@label` with `chain`, or remove
    /// it when `chain` is empty. Returns whether mpv accepted the result.
    fn replace_af(&self, label: &str, chain: &str) -> bool {
        let labeled = format!("@{label}");
        // Removing a label that was never installed is an error in mpv;
        // that is the expected first-apply case, not a failure.
        if let Err(error) = self.mpv.command("af", &["remove", labeled.as_str()]) {
            log::debug!("af remove {labeled}: {error}");
        }
        if chain.is_empty() {
            return true;
        }
        let filter = format!("{labeled}:{chain}");
        match self.mpv.command("af", &["add", filter.as_str()]) {
            Ok(()) => {
                log::debug!("af add {filter}");
                true
            }
            Err(error) => {
                log::warn!("could not add audio filter {filter}: {error}");
                false
            }
        }
    }

    /// Deband, deinterlace, and CAS sharpening. Sharpening rides the
    /// shader chain (appended after the preset), so it only rebuilds
    /// that chain when it actually toggles.
    pub fn apply_video_filters(&mut self, video: &VideoSettings) -> Result<(), String> {
        let (threshold, iterations) = video.deband_strength.mpv_params();
        self.set_logged("deband", self.mpv.set_property("deband", video.deband));
        self.set_logged(
            "deband-threshold",
            self.mpv.set_property("deband-threshold", threshold),
        );
        self.set_logged(
            "deband-iterations",
            self.mpv.set_property("deband-iterations", iterations),
        );
        // Older libmpv (0.37) only accepts yes/no; "auto" is rejected.
        // Fall back to on rather than silently leaving it off.
        if self
            .mpv
            .set_property("deinterlace", video.deinterlace.as_str())
            .is_err()
            && video.deinterlace.as_str() == "auto"
        {
            log::warn!("deinterlace=auto unsupported by this libmpv; using on");
            self.set_logged("deinterlace", self.mpv.set_property("deinterlace", "yes"));
        }
        if video.sharpen != self.sharpen {
            self.sharpen = video.sharpen;
            self.refresh_shaders()?;
        }
        Ok(())
    }

    pub fn apply_video_shaders(&mut self, video: &VideoSettings) -> Result<(), String> {
        self.shader_preset = video.shader_preset;
        self.sharpen = video.sharpen;
        self.refresh_shaders()
    }

    fn refresh_shaders(&mut self) -> Result<(), String> {
        let height = self
            .mpv
            .get_property::<i64>("video-params/h")
            .unwrap_or(0)
            .clamp(0, u32::MAX as i64) as u32;
        if (self.shader_preset != ShaderPreset::Off || self.sharpen) && height == 0 {
            // At FileLoaded the first frame may not be decoded yet; clearing
            // here would drop the preset for the whole file. The
            // video-params/h observer re-runs this once the height is known.
            log::debug!(
                "shaders: deferring {} until video height is known",
                self.shader_preset.label()
            );
            return Ok(());
        }
        let paths = crate::shaders::paths(self.shader_preset, height, self.sharpen)?;
        log::debug!(
            "shaders: {}{} for {}p ({} files)",
            self.shader_preset.label(),
            if self.sharpen { " + CAS" } else { "" },
            height,
            paths.len()
        );
        // Append one path at a time: joining with ':' or ';' corrupts paths
        // that contain the separator.
        self.mpv
            .set_property("glsl-shaders", "")
            .map_err(|error| error.to_string())?;
        for path in &paths {
            self.mpv
                .command("change-list", &["glsl-shaders", "append", path.as_str()])
                .map_err(|error| error.to_string())?;
        }
        self.shader_height = Some(height);
        Ok(())
    }

    pub fn apply_subtitle_settings(&mut self, subtitles: &SubtitleSettings) {
        let style = subtitles.style().clamped();
        let font = style.font.trim();
        let font = if font.is_empty() { "sans-serif" } else { font };
        let text = subtitle_color(&style.text_color, style.text_opacity);
        let outline = subtitle_color(&style.outline_color, 100);
        let background = subtitle_color(&style.background_color, style.background_opacity);
        for (name, value) in [
            ("sub-border-style", style.border_style.as_str()),
            ("sub-ass-override", style.ass_override.as_str()),
            ("sub-align-x", style.align_x.as_str()),
        ] {
            self.set_logged(name, self.mpv.set_property(name, value));
        }
        for (name, value) in [
            ("sub-scale", style.scale),
            ("sub-pos", style.position as f64),
            ("sub-font-size", style.font_size),
            ("sub-line-spacing", style.line_spacing),
            ("sub-spacing", style.letter_spacing),
            ("sub-shadow-offset", style.shadow_offset),
        ] {
            self.set_logged(name, self.mpv.set_property(name, value));
        }
        for (name, value) in [
            ("sub-margin-x", style.margin_x as i64),
            ("sub-margin-y", style.margin_y as i64),
        ] {
            self.set_logged(name, self.mpv.set_property(name, value));
        }
        for (name, value) in [
            ("sub-font", font),
            ("sub-color", text.as_str()),
            ("sub-back-color", background.as_str()),
        ] {
            self.set_logged(name, self.mpv.set_property(name, value));
        }
        self.set_logged("sub-bold", self.mpv.set_property("sub-bold", style.bold));
        self.set_logged(
            "sub-italic",
            self.mpv.set_property("sub-italic", style.italic),
        );
        // sub-outline-* arrived in mpv 0.38; older libmpv only knows the
        // sub-border-* names, so fall back instead of failing silently.
        if self
            .mpv
            .set_property("sub-outline-size", style.border_size)
            .is_err()
        {
            self.set_logged(
                "sub-border-size",
                self.mpv.set_property("sub-border-size", style.border_size),
            );
        }
        if self
            .mpv
            .set_property("sub-outline-color", outline.as_str())
            .is_err()
        {
            self.set_logged(
                "sub-border-color",
                self.mpv.set_property("sub-border-color", outline.as_str()),
            );
        }

        let behavior = [
            ("sub-auto", subtitles.auto.as_str()),
            ("subs-fallback", subtitles.fallback.as_str()),
            ("subs-fallback-forced", subtitles.fallback_forced.as_str()),
            ("sub-shaper", subtitles.shaper.as_str()),
            ("sub-hinting", subtitles.hinting.as_str()),
            ("sub-codepage", subtitles.codepage.as_str()),
        ];
        for (name, value) in behavior {
            self.set_logged(name, self.mpv.set_property(name, value));
        }
        // "forced" arrived after libmpv 0.37, which only knows yes/no;
        // fall back to yes instead of leaving the previous value.
        if self
            .mpv
            .set_property(
                "subs-with-matching-audio",
                subtitles.matching_audio.as_str(),
            )
            .is_err()
            && subtitles.matching_audio.as_str() == "forced"
        {
            self.set_logged(
                "subs-with-matching-audio",
                self.mpv.set_property("subs-with-matching-audio", "yes"),
            );
        }
        for (name, value) in [
            ("subs-match-os-language", subtitles.match_os_language),
            ("sub-filter-sdh", subtitles.filter_sdh),
            ("sub-fix-timing", subtitles.fix_timing),
            ("sub-ass-force-margins", subtitles.ass_force_margins),
            ("sub-ass-justify", subtitles.ass_justify),
            ("embeddedfonts", subtitles.embedded_fonts),
            ("sub-ass-scale-with-window", subtitles.ass_scale_with_window),
            ("sub-use-margins", subtitles.use_margins),
            ("sub-scale-with-window", subtitles.scale_with_window),
            ("sub-scale-by-window", subtitles.scale_by_window),
        ] {
            self.set_logged(name, self.mpv.set_property(name, value));
        }

        // List properties take a string; the separators differ in mpv.
        let paths = subtitles.file_paths.trim();
        self.set_logged(
            "sub-file-paths",
            self.mpv.set_property("sub-file-paths", paths),
        );
        let overrides = subtitles.ass_style_overrides.trim();
        self.set_logged(
            "sub-ass-style-overrides",
            self.mpv.set_property("sub-ass-style-overrides", overrides),
        );

        log::debug!(
            "subtitles: scale {} position {} background {}x{} font {:?} {}px outline {} shadow {} margins {}x{} align {} ass {} fallback {} forced {} audio {}",
            style.scale,
            style.position,
            style.background_color,
            style.background_opacity,
            font,
            style.font_size,
            style.border_size,
            style.shadow_offset,
            style.margin_x,
            style.margin_y,
            style.align_x.as_str(),
            style.ass_override.as_str(),
            subtitles.fallback.as_str(),
            subtitles.fallback_forced.as_str(),
            subtitles.matching_audio.as_str()
        );
    }

    pub fn toggle_subtitles(&mut self) {
        let visible: bool = self.mpv.get_property("sub-visibility").unwrap_or(true);
        self.set_logged(
            "sub-visibility",
            self.mpv.set_property("sub-visibility", !visible),
        );
    }
}

/// Whether an mpv loop choice value ("no", "inf", "force", a repeat
/// count) means looping is on.
fn loop_value_active(value: &str) -> bool {
    match value.trim() {
        "inf" | "yes" | "force" => true,
        other => other.parse::<i64>().is_ok_and(|count| count > 0),
    }
}

/// Fold one loop property change into the combined mode: turning a loop
/// on selects it, turning the selected one off returns to Off, and
/// turning the other one off changes nothing.
fn loop_mode_after(current: LoopMode, changed: LoopMode, value: &str) -> LoopMode {
    if loop_value_active(value) {
        changed
    } else if changed == LoopMode::Playlist {
        // Playlist looping is app-owned; mpv always reports it off.
        current
    } else if current == changed {
        LoopMode::Off
    } else {
        current
    }
}

fn open_error(error: std::io::Error) -> CeriumError {
    match error.kind() {
        std::io::ErrorKind::NotFound => CeriumError::file_not_found(),
        std::io::ErrorKind::PermissionDenied => CeriumError::permission(),
        _ => CeriumError::new(
            crate::state::ErrorKind::Unsupported,
            "Cerium could not open this file.",
        ),
    }
}

fn end_file_error(phase: Phase) -> CeriumError {
    if phase == Phase::Loading {
        CeriumError::unsupported()
    } else {
        CeriumError::decode()
    }
}

fn file_size(value: &str) -> String {
    let Ok(bytes) = value.parse::<f64>() else {
        return value.to_string();
    };
    if !bytes.is_finite() || bytes < 0.0 {
        return value.to_string();
    }
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    const TIB: f64 = GIB * 1024.0;
    if bytes >= TIB {
        format!("{:.1} TiB", bytes / TIB)
    } else if bytes >= GIB {
        format!("{:.1} GiB", bytes / GIB)
    } else if bytes >= MIB {
        format!("{:.1} MiB", bytes / MIB)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes / KIB)
    } else {
        format!("{bytes:.0} B")
    }
}

fn frame_rate(fps: f64) -> String {
    if !fps.is_finite() || fps <= 0.0 {
        return "0 fps".to_string();
    }
    let mut value = format!("{fps:.3}");
    while value.ends_with('0') {
        value.pop();
    }
    if value.ends_with('.') {
        value.pop();
    }
    format!("{value} fps")
}

/// Centre crop `(x, y, width, height)` for a target ratio. Dimensions stay
/// even (where the source allows) so chroma planes do not need rounding by
/// the decoder, and never exceed the source.
fn crop_rect(width: i64, height: i64, ratio: f64) -> (i64, i64, i64, i64) {
    if width <= 0 || height <= 0 {
        return (0, 0, width.max(0), height.max(0));
    }
    if !ratio.is_finite() || ratio <= 0.0 {
        return (0, 0, width, height);
    }
    let source = width as f64 / height as f64;
    let (mut w, mut h) = if source > ratio {
        ((height as f64 * ratio) as i64, height)
    } else {
        (width, (width as f64 / ratio) as i64)
    };
    w = w.clamp(1, width);
    h = h.clamp(1, height);
    // Even dimensions where possible, without growing past the source.
    if w >= 2 {
        w &= !1;
    }
    if h >= 2 {
        h &= !1;
    }
    ((width - w) / 2, (height - h) / 2, w, h)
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
    fn set_volume_respects_the_limit() {
        let mut player = Player::new().unwrap();
        player.set_volume(120.0, VolumeLimit::Standard);
        assert_eq!(
            player.handle().get_property::<f64>("volume").unwrap(),
            100.0
        );
        player.set_volume(120.0, VolumeLimit::Extended);
        assert_eq!(
            player.handle().get_property::<f64>("volume").unwrap(),
            120.0
        );
        player.set_volume(-4.0, VolumeLimit::Extended);
        assert_eq!(player.handle().get_property::<f64>("volume").unwrap(), 0.0);
    }

    #[test]
    fn delays_are_written_to_mpv() {
        let mut player = Player::new().unwrap();
        player.set_audio_delay(-0.4);
        player.set_sub_delay(0.25);
        let audio_delay = player.handle().get_property::<f64>("audio-delay").unwrap();
        assert!((audio_delay + 0.4).abs() < 0.001, "{audio_delay}");
        assert_eq!(
            player.handle().get_property::<f64>("sub-delay").unwrap(),
            0.25
        );
    }

    #[test]
    fn crop_rect_centres_and_keeps_dimensions_even() {
        assert_eq!(crop_rect(640, 360, 1.0), (140, 0, 360, 360));
        assert_eq!(crop_rect(1920, 800, 16.0 / 9.0), (249, 0, 1422, 800));
        // Narrow sources are cropped vertically instead.
        assert_eq!(crop_rect(360, 640, 16.0 / 9.0), (0, 219, 360, 202));
        // Odd sources stay inside the frame with even dimensions.
        assert_eq!(crop_rect(641, 361, 1.0), (140, 0, 360, 360));
        // Tiny sources are never grown past their bounds.
        assert_eq!(crop_rect(1, 1, 16.0 / 9.0), (0, 0, 1, 1));
        assert_eq!(crop_rect(3, 100, 16.0 / 9.0), (0, 49, 2, 1));
    }

    #[test]
    fn loop_choice_values_parse() {
        assert!(loop_value_active("inf"));
        assert!(loop_value_active("force"));
        assert!(loop_value_active("3"));
        assert!(!loop_value_active("no"));
        assert!(!loop_value_active("0"));
        assert!(!loop_value_active(""));
    }

    #[test]
    fn file_sizes_and_frame_rates_are_sane() {
        assert_eq!(file_size("512"), "512 B");
        assert_eq!(file_size("2048"), "2.0 KiB");
        assert_eq!(file_size("5368709120"), "5.0 GiB");
        assert_eq!(file_size("inf"), "inf");
        assert_eq!(file_size("-5"), "-5");
        assert_eq!(frame_rate(23.976), "23.976 fps");
        assert_eq!(frame_rate(f64::INFINITY), "0 fps");
        assert_eq!(frame_rate(f64::NAN), "0 fps");
    }

    #[test]
    fn picture_adjustments_are_written_to_mpv() {
        let mut player = Player::new().unwrap();
        player.apply_picture(Picture {
            zoom: 0.5,
            brightness: 20.0,
            contrast: -10.0,
            saturation: 30.0,
            gamma: 5.0,
            hue: -15.0,
        });
        assert_eq!(
            player.handle().get_property::<f64>("video-zoom").unwrap(),
            0.5
        );
        assert_eq!(
            player.handle().get_property::<f64>("brightness").unwrap(),
            20.0
        );
        assert_eq!(player.handle().get_property::<f64>("hue").unwrap(), -15.0);
    }

    #[test]
    fn screenshot_format_is_applied_before_capture() {
        let mut player = Player::new().unwrap();
        player.set_screenshot_format(ScreenshotFormat::Webp);
        assert_eq!(
            player
                .handle()
                .get_property::<String>("screenshot-format")
                .unwrap(),
            "webp"
        );
        player.set_screenshot_format(ScreenshotFormat::Jpeg);
        assert_eq!(
            player
                .handle()
                .get_property::<String>("screenshot-format")
                .unwrap(),
            "jpg"
        );
    }

    #[test]
    fn idle_player_has_no_chapters() {
        let player = Player::new().unwrap();
        assert!(player.chapter_list().is_empty());
    }

    #[test]
    fn speed_clamps_and_resets_when_a_file_loads() {
        let mut player = Player::new().unwrap();
        player.set_speed(9.0);
        assert_eq!(player.handle().get_property::<f64>("speed").unwrap(), 4.0);
        player.set_speed(0.1);
        assert_eq!(player.handle().get_property::<f64>("speed").unwrap(), 0.25);

        player.set_speed(1.5);
        let wav = silent_wav();
        let mut state = PlaybackState::default();
        player.load(&wav, &mut state).unwrap();
        assert_eq!(player.handle().get_property::<f64>("speed").unwrap(), 1.0);
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn loading_a_file_clears_the_end_of_file_pause() {
        let mut player = Player::new().unwrap();
        player.handle_mut().set_property("pause", true).unwrap();
        let wav = silent_wav();
        let mut state = PlaybackState::default();
        player.load(&wav, &mut state).unwrap();
        assert!(!player.handle().get_property::<bool>("pause").unwrap());
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn frame_step_pauses_before_stepping() {
        let mut player = Player::new().unwrap();
        player.handle_mut().set_property("pause", false).unwrap();
        player.frame_step(true);
        assert!(player.handle().get_property::<bool>("pause").unwrap());
    }

    #[test]
    fn stop_playback_rewinds_and_pauses_without_unloading() {
        let mut player = Player::new().unwrap();
        let wav = silent_wav();
        // The app applies keep-open from settings; without it the 0.2s
        // fixture ends and unloads before the rewind can seek.
        player.handle_mut().set_property("keep-open", true).unwrap();
        // No audio device on the test machine; a failing AO ends the
        // file before the rewind can seek.
        player.handle_mut().set_property("ao", "null").unwrap();
        let mut state = PlaybackState::default();
        player.load(&wav, &mut state).unwrap();
        // Pause at once: the 0.2s fixture would otherwise end and unload
        // before the rewind seek.
        player.handle_mut().set_property("pause", true).unwrap();
        // Wait for the async load: seeking an unloaded core fails, which
        // is exactly the keep-open=no case stop_playback must not fake.
        let deadline = Instant::now() + Duration::from_secs(5);
        while state.phase == Phase::Loading && Instant::now() < deadline {
            player.drain_events(&mut state);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(state.phase, Phase::Ready);
        state.position = 42.0;
        state.duration = 100.0;
        state.playing = true;
        player.stop_playback(&mut state);
        assert_eq!(state.phase, Phase::Ready);
        assert_eq!(state.path.as_deref(), Some(wav.as_path()));
        assert_eq!(state.position, 0.0);
        assert!(!state.playing);
        assert!(player.handle().get_property::<bool>("pause").unwrap());
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn loop_modes_set_the_matching_properties() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState::default();

        player.set_loop(LoopMode::File);
        assert_eq!(
            player.handle().get_property::<String>("loop-file").unwrap(),
            "inf"
        );
        assert_eq!(
            player
                .handle()
                .get_property::<String>("loop-playlist")
                .unwrap(),
            "no"
        );

        // Playlist looping is app-owned: mpv holds a single entry, so
        // both mpv loops stay off and the app wraps its own queue.
        player.set_loop(LoopMode::Playlist);
        assert_eq!(
            player.handle().get_property::<String>("loop-file").unwrap(),
            "no"
        );
        assert_eq!(
            player
                .handle()
                .get_property::<String>("loop-playlist")
                .unwrap(),
            "no"
        );

        player.set_loop(LoopMode::Off);
        assert_eq!(
            player.handle().get_property::<String>("loop-file").unwrap(),
            "no"
        );
        assert_eq!(
            player
                .handle()
                .get_property::<String>("loop-playlist")
                .unwrap(),
            "no"
        );

        // Observed as strings, the way mpv actually reports them.
        player.apply_property("loop-file", Value::Str("inf".into()), &mut state);
        player.apply_property("loop-playlist", Value::Str("no".into()), &mut state);
        assert_eq!(state.loop_mode, LoopMode::File);
        player.apply_property("loop-file", Value::Str("no".into()), &mut state);
        player.apply_property("loop-playlist", Value::Str("inf".into()), &mut state);
        assert_eq!(state.loop_mode, LoopMode::Playlist);
        // mpv reporting loop-playlist=no must not downgrade the
        // app-owned Playlist mode.
        player.apply_property("loop-playlist", Value::Str("no".into()), &mut state);
        assert_eq!(state.loop_mode, LoopMode::Playlist);
    }

    #[test]
    fn stop_clears_the_playback_state() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState {
            phase: Phase::Ready,
            path: Some(std::path::PathBuf::from("/media/a.mkv")),
            pending_path: Some(std::path::PathBuf::from("/media/a.mkv")),
            position: 42.0,
            duration: 100.0,
            playing: true,
            audio_tracks: vec![TrackInfo {
                id: 1,
                title: "audio".into(),
                lang: String::new(),
                codec: String::new(),
                channels: 0,
                external: false,
                forced: false,
                default: false,
            }],
            subtitle_tracks: vec![TrackInfo {
                id: 1,
                title: "subs".into(),
                lang: String::new(),
                codec: String::new(),
                channels: 0,
                external: false,
                forced: false,
                default: false,
            }],
            has_video: true,
            track_title: "title".into(),
            hwdec: Some("vaapi".into()),
            speed: 2.0,
            rotation: 90,
            audio_delay: 1.5,
            ..Default::default()
        };
        player.stop(&mut state);
        assert_eq!(state.phase, Phase::Empty);
        assert_eq!(state.path, None);
        assert_eq!(state.pending_path, None);
        assert_eq!(state.position, 0.0);
        assert_eq!(state.duration, 0.0);
        assert!(!state.playing);
        assert!(state.audio_tracks.is_empty());
        assert!(state.subtitle_tracks.is_empty());
        assert!(!state.has_video);
        assert!(state.track_title.is_empty());
        assert_eq!(state.hwdec, None);
        assert_eq!(state.speed, 1.0);
        assert_eq!(state.rotation, 0);
        assert_eq!(state.audio_delay, 0.0);
        assert_eq!(state.media_info, MediaInfo::default());
    }

    #[test]
    fn end_file_error_kind_depends_on_load_progress() {
        assert_eq!(end_file_error(Phase::Loading).kind, ErrorKind::Unsupported);
        assert_eq!(end_file_error(Phase::Ready).kind, ErrorKind::Decode);
        assert_eq!(end_file_error(Phase::Ended).kind, ErrorKind::Decode);
    }

    fn raw(kind: &str, albumart: bool) -> RawTrack {
        RawTrack {
            kind: kind.to_string(),
            albumart,
            id: 1,
            title: String::new(),
            lang: String::new(),
            codec: String::new(),
            channels: 0,
            external: false,
            forced: false,
            default: false,
        }
    }

    #[test]
    fn subtitle_color_maps_rgb_and_opacity_to_argb() {
        assert_eq!(subtitle_color("#000000", 0), "#00000000");
        assert_eq!(subtitle_color("#000000", 70), "#B3000000");
        assert_eq!(subtitle_color("#000000", 100), "#FF000000");
        assert_eq!(subtitle_color("#000000", 140), "#FF000000");
        assert_eq!(subtitle_color("#ffcc00", 80), "#CCFFCC00");
        assert_eq!(subtitle_color("not a color", 100), "#FF000000");
    }

    #[test]
    fn has_real_video_ignores_album_art() {
        assert!(has_real_video(&[raw("video", false)]));
        assert!(!has_real_video(&[raw("audio", false)]));
        assert!(!has_real_video(&[raw("video", true), raw("audio", false)]));
        assert!(!has_real_video(&[]));
    }

    #[test]
    fn album_art_is_reported_as_a_cover() {
        assert!(has_album_art(&[raw("video", true), raw("audio", false)]));
        assert!(!has_album_art(&[raw("video", false), raw("audio", false)]));
        assert!(!has_album_art(&[raw("audio", false)]));
    }

    #[test]
    fn ended_with_unloaded_file_keeps_the_last_track_list() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState {
            phase: Phase::Ended,
            has_video: true,
            ..Default::default()
        };
        player.tracks_dirty = true;
        player.sync_state(&mut state);
        assert!(state.has_video);
    }

    #[test]
    fn ended_with_unloaded_file_keeps_the_last_chapter_list() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState {
            phase: Phase::Ended,
            chapters: vec![Chapter {
                index: 0,
                title: "Opening".into(),
                time: 0.0,
            }],
            chapter: Some(0),
            ..Default::default()
        };
        player.chapters_dirty = true;
        player.sync_state(&mut state);
        assert_eq!(state.chapters.len(), 1);
        assert_eq!(state.chapter, Some(0));
    }

    #[test]
    fn media_info_reports_disabled_audio_as_off() {
        let player = Player::new().unwrap();
        let state = PlaybackState {
            audio_tracks: vec![TrackInfo {
                id: 1,
                title: "audio".into(),
                lang: String::new(),
                codec: String::new(),
                channels: 2,
                external: false,
                forced: false,
                default: false,
            }],
            audio_id: None,
            ..Default::default()
        };
        let info = player.media_info(&state);
        assert!(info.audio.contains(&("Track".into(), "Off".into())));
        assert!(!info.audio.iter().any(|(label, _)| label == "Channels"));
    }

    #[test]
    fn subtitle_settings_apply_to_a_live_core() {
        let mut player = Player::new().unwrap();
        player.apply_subtitle_settings(&SubtitleSettings::default());
        // Whatever name this libmpv uses, one of them must hold the value.
        let size = player
            .handle()
            .get_property::<f64>("sub-outline-size")
            .or_else(|_| player.handle().get_property::<f64>("sub-border-size"))
            .unwrap();
        assert!((size - 1.65).abs() < 0.001);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_path_is_rejected_with_a_clear_error() {
        use std::os::unix::ffi::OsStrExt;
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState::default();
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/cerium-\xff.mkv"));
        // The file does not exist, so this may fail as not-found first;
        // create it to reach the UTF-8 check.
        std::fs::write(path, b"x").unwrap();
        let error = player.load(path, &mut state).unwrap_err();
        let _ = std::fs::remove_file(path);
        assert_eq!(error.kind, ErrorKind::Unsupported);
        assert!(error.message.contains("UTF-8"));
    }

    #[test]
    fn paused_and_eof_properties_gate_playing() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState {
            phase: Phase::Ready,
            ..Default::default()
        };
        player.apply_property("pause", Value::Flag(false), &mut state);
        assert!(state.playing);
        player.apply_property("pause", Value::Flag(true), &mut state);
        assert!(!state.playing);
        player.apply_property("pause", Value::Flag(false), &mut state);
        player.apply_property("eof-reached", Value::Flag(true), &mut state);
        assert!(!state.playing);
        state.phase = Phase::Ended;
        player.apply_property("eof-reached", Value::Flag(false), &mut state);
        assert!(state.playing);
    }

    #[test]
    fn discrete_properties_reach_state_without_polling() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState::default();
        player.apply_property("volume", Value::Double(55.0), &mut state);
        player.apply_property("mute", Value::Flag(true), &mut state);
        player.apply_property("duration", Value::Double(123.5), &mut state);
        player.apply_property("aid", Value::Int64(2), &mut state);
        player.apply_property("sid", Value::None, &mut state);
        player.apply_property("track-list/count", Value::Int64(3), &mut state);
        assert_eq!(state.volume, 55.0);
        assert!(state.muted);
        assert_eq!(state.duration, 123.5);
        assert_eq!(state.audio_id, Some(2));
        assert_eq!(state.subtitle_id, None);
        assert!(player.tracks_dirty);

        // Non-finite and out-of-range reports never reach state.
        player.apply_property("volume", Value::Double(f64::NAN), &mut state);
        assert_eq!(state.volume, 55.0);
        player.apply_property("duration", Value::Double(f64::INFINITY), &mut state);
        assert_eq!(state.duration, 0.0);
        player.apply_property("speed", Value::Double(f64::NAN), &mut state);
        assert_eq!(state.speed, 1.0);
        // mpv reports chapter -1 before the first chapter starts.
        player.apply_property("chapter", Value::Int64(-1), &mut state);
        assert_eq!(state.chapter, None);
        player.apply_property("chapter", Value::Int64(2), &mut state);
        assert_eq!(state.chapter, Some(2));
    }

    #[test]
    fn position_poll_is_throttled_to_ten_hertz() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState {
            phase: Phase::Ready,
            ..Default::default()
        };
        let recent = Instant::now();
        player.last_time_poll = Some(recent);
        player.sync_state(&mut state);
        assert_eq!(player.last_time_poll, Some(recent));

        let stale = Instant::now() - POSITION_POLL - Duration::from_millis(1);
        player.last_time_poll = Some(stale);
        player.sync_state(&mut state);
        assert_ne!(player.last_time_poll, Some(stale));
    }

    #[test]
    fn loading_that_outlives_the_deadline_fails() {
        let mut player = Player::new().unwrap();
        let mut state = PlaybackState {
            phase: Phase::Loading,
            ..Default::default()
        };
        player.load_started = Some(Instant::now() - LOAD_TIMEOUT - Duration::from_millis(1));
        player.sync_state(&mut state);
        assert_eq!(state.phase, Phase::Error);
        assert_eq!(
            state.error.as_ref().map(|error| error.kind),
            Some(ErrorKind::LoadTimeout)
        );
    }

    #[test]
    fn glsl_shaders_accepts_a_path_list() {
        let player = Player::new().unwrap();
        player
            .handle()
            .set_property("glsl-shaders", "/tmp/a.glsl:/tmp/b.glsl")
            .unwrap();
        // mpv normalises the list separator to commas when reporting.
        assert_eq!(
            player.get_option("glsl-shaders").as_deref(),
            Some("/tmp/a.glsl,/tmp/b.glsl")
        );
    }

    #[test]
    fn audio_filters_install_replace_and_remove_by_label() {
        let mut player = Player::new().unwrap();
        let mut audio = AudioSettings {
            eq_enabled: true,
            normalizer: true,
            normalize_downmix: false,
            ..Default::default()
        };
        audio.eq_bands[0] = 4.0;
        audio.eq_bands[6] = -2.0;
        player.apply_audio_filters(&audio);
        let chain = player.get_option("af").unwrap_or_default();
        assert!(chain.contains("@cerium-eq"), "{chain}");
        assert!(chain.contains("equalizer=f=31"), "{chain}");
        assert!(chain.contains("@cerium-norm"), "{chain}");
        assert!(chain.contains("dynaudnorm"), "{chain}");
        assert!(!player
            .handle()
            .get_property::<bool>("audio-normalize-downmix")
            .unwrap());

        // Re-applying the same settings is a no-op, and changing one
        // filter leaves the other installed.
        player.apply_audio_filters(&audio);
        audio.eq_bands[0] = 0.0;
        player.apply_audio_filters(&audio);
        let chain = player.get_option("af").unwrap_or_default();
        assert!(!chain.contains("equalizer=f=31"), "{chain}");
        assert!(chain.contains("equalizer=f=2000"), "{chain}");
        assert!(chain.contains("@cerium-norm"), "{chain}");

        // Flat bands install nothing; disabling removes both labels.
        audio.eq_bands = [0.0; 10];
        player.apply_audio_filters(&audio);
        let chain = player.get_option("af").unwrap_or_default();
        assert!(!chain.contains("@cerium-eq"), "{chain}");
        assert!(chain.contains("@cerium-norm"), "{chain}");
        audio.normalizer = false;
        audio.normalize_downmix = true;
        player.apply_audio_filters(&audio);
        let chain = player.get_option("af").unwrap_or_default();
        assert!(!chain.contains("cerium"), "{chain}");
        assert!(player
            .handle()
            .get_property::<bool>("audio-normalize-downmix")
            .unwrap());
    }

    #[test]
    fn video_filters_reach_a_live_core() {
        use crate::settings::schema::{DebandStrength, Deinterlace};

        let mut player = Player::new().unwrap();
        let video = VideoSettings {
            deband: true,
            deband_strength: DebandStrength::High,
            deinterlace: Deinterlace::Auto,
            sharpen: true,
            ..Default::default()
        };
        player.apply_video_filters(&video).unwrap();
        assert!(player.handle().get_property::<bool>("deband").unwrap());
        assert_eq!(
            player
                .handle()
                .get_property::<i64>("deband-threshold")
                .unwrap(),
            64
        );
        assert_eq!(
            player
                .handle()
                .get_property::<i64>("deband-iterations")
                .unwrap(),
            2
        );
        // libmpv 0.37 rejects "auto" and the fallback turns it on.
        assert!(matches!(
            player
                .handle()
                .get_property::<String>("deinterlace")
                .unwrap()
                .as_str(),
            "auto" | "yes"
        ));
        // No video yet: CAS defers like a preset instead of clearing.
        assert_eq!(player.get_option("glsl-shaders").as_deref(), Some(""));

        player
            .apply_video_filters(&VideoSettings::default())
            .unwrap();
        assert!(!player.handle().get_property::<bool>("deband").unwrap());
        assert_eq!(
            player
                .handle()
                .get_property::<String>("deinterlace")
                .unwrap(),
            "no"
        );
    }

    #[test]
    fn video_shaders_clear_without_a_video() {
        let mut player = Player::new().unwrap();
        player
            .apply_video_shaders(&VideoSettings {
                shader_preset: ShaderPreset::Anime4kFast,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(player.get_option("glsl-shaders").as_deref(), Some(""));
    }
}
