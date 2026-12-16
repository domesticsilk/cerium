use std::path::Path;
use std::time::{Duration, Instant};

use libmpv2::events::PropertyData;

use crate::settings::{
    schema::{normalize_hex, VideoSettings},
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
        init.set_option(option, value)?;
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
    last_time_poll: Option<Instant>,
    tracks_dirty: bool,
    chapters_dirty: bool,
    shader_preset: ShaderPreset,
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
            last_time_poll: None,
            tracks_dirty: false,
            chapters_dirty: false,
            shader_preset: ShaderPreset::Off,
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
            ("loop-file", libmpv2::Format::Flag),
            ("loop-playlist", libmpv2::Format::Flag),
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

    pub fn load(&mut self, path: &Path, state: &mut PlaybackState) -> Result<(), CeriumError> {
        let metadata = std::fs::metadata(path).map_err(open_error)?;
        if !metadata.is_file() {
            return Err(CeriumError::new(
                crate::state::ErrorKind::Unsupported,
                "That path is not a file.",
            ));
        }
        let name = path.to_string_lossy();
        self.mpv
            .command("loadfile", &[&name, "replace"])
            .map_err(CeriumError::engine)?;
        // mpv keeps `pause` across files; the pause it set at EOF would
        // otherwise freeze the next queue entry. A load always plays.
        let _ = self.mpv.set_property("pause", false);

        state.phase = Phase::Loading;
        state.pending_path = Some(path.to_path_buf());
        state.path = Some(path.to_path_buf());
        state.position = 0.0;
        state.duration = 0.0;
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
        // Speed is session state and resets per file (PLY-05); loop survives.
        let _ = self.mpv.set_property("speed", 1.0);
        self.set_ab_loop(None, None);
        state.rotation = 0;
        state.flip_h = false;
        state.flip_v = false;
        state.aspect = AspectMode::Auto;
        state.crop = AspectMode::Auto;
        state.audio_delay = 0.0;
        state.sub_delay = 0.0;
        self.set_rotation(0);
        self.set_flip(false, false);
        self.set_aspect(AspectMode::Auto);
        let _ = self.set_crop(AspectMode::Auto);
        self.set_audio_delay(0.0);
        self.set_sub_delay(0.0);
        self.eof = false;
        self.tracks_dirty = false;
        self.chapters_dirty = false;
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
            let _ = self.mpv.command("seek", &["0", "absolute"]);
            let _ = self.mpv.set_property("pause", false);
            return;
        }
        let paused: bool = self.mpv.get_property("pause").unwrap_or(false);
        let _ = self.mpv.set_property("pause", !paused);
    }

    /// Unload the current file and return to the empty state.
    pub fn stop(&mut self, state: &mut PlaybackState) {
        let _ = self.mpv.command("stop", &[]);
        state.phase = Phase::Empty;
        state.path = None;
        state.pending_path = None;
        state.position = 0.0;
        state.duration = 0.0;
        state.playing = false;
        state.error = None;
        state.notice = None;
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
        self.eof = false;
        self.tracks_dirty = false;
        self.chapters_dirty = false;
        self.last_time_poll = None;
        self.load_started = None;
    }

    pub fn seek_to(&mut self, seconds: f64) {
        let value = seconds.max(0.0).to_string();
        let _ = self.mpv.command("seek", &[&value, "absolute"]);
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
        let volume = limit.clamp(volume);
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

    pub fn set_speed(&mut self, speed: f64) {
        if speed.is_finite() {
            let _ = self.mpv.set_property("speed", speed.clamp(0.25, 4.0));
        }
    }

    /// Step one frame and hold on it; frame stepping is a paused action.
    pub fn frame_step(&mut self, forward: bool) {
        let _ = self.mpv.set_property("pause", true);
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
        let _ = self.mpv.command("seek", &["0", "absolute"]);
        let _ = self.mpv.set_property("pause", true);
        state.position = 0.0;
        state.playing = false;
        self.eof = false;
        if state.phase == Phase::Ended {
            state.phase = Phase::Ready;
        }
    }

    pub fn set_loop(&mut self, mode: LoopMode) {
        let (file, playlist) = match mode {
            LoopMode::Off => ("no", "no"),
            LoopMode::File => ("inf", "no"),
            LoopMode::Playlist => ("no", "inf"),
        };
        let _ = self.mpv.set_property("loop-file", file);
        let _ = self.mpv.set_property("loop-playlist", playlist);
    }

    /// `None` disables the corresponding A–B endpoint.
    pub fn set_ab_loop(&mut self, a: Option<f64>, b: Option<f64>) {
        let a = a.map_or_else(|| "no".to_string(), |seconds| seconds.to_string());
        let b = b.map_or_else(|| "no".to_string(), |seconds| seconds.to_string());
        let _ = self.mpv.set_property("ab-loop-a", a.as_str());
        let _ = self.mpv.set_property("ab-loop-b", b.as_str());
    }

    pub fn set_rotation(&mut self, degrees: i32) {
        let _ = self.mpv.set_property("video-rotate", degrees.to_string());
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
        let _ = self.mpv.set_property("vf", filters.join(",").as_str());
    }

    pub fn set_aspect(&mut self, aspect: AspectMode) {
        let _ = self
            .mpv
            .set_property("video-aspect-override", aspect.property());
    }

    pub fn set_audio_delay(&mut self, seconds: f64) {
        let _ = self.mpv.set_property("audio-delay", seconds);
    }

    pub fn set_sub_delay(&mut self, seconds: f64) {
        let _ = self.mpv.set_property("sub-delay", seconds);
    }

    /// Crop the picture to a centred aspect preset. mpv clears the crop with
    /// an empty value; `no` is rejected.
    pub fn set_crop(&mut self, crop: AspectMode) -> Result<(), String> {
        let Some(ratio) = crop.ratio() else {
            let _ = self.mpv.set_property("video-crop", "");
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
            .map_err(|error| error.to_string())
    }

    pub fn apply_picture(&mut self, picture: Picture) {
        let picture = picture.clamped();
        let _ = self.mpv.set_property("video-zoom", picture.zoom);
        let _ = self.mpv.set_property("brightness", picture.brightness);
        let _ = self.mpv.set_property("contrast", picture.contrast);
        let _ = self.mpv.set_property("saturation", picture.saturation);
        let _ = self.mpv.set_property("gamma", picture.gamma);
        let _ = self.mpv.set_property("hue", picture.hue);
    }

    pub fn set_screenshot_format(&mut self, format: ScreenshotFormat) {
        let _ = self.mpv.set_property("screenshot-format", format.mpv());
    }

    /// Write the current frame, subtitles included, to `path`.
    pub fn screenshot(&mut self, path: &Path, format: ScreenshotFormat) -> Result<(), PlayerError> {
        self.set_screenshot_format(format);
        let path = path.to_string_lossy();
        self.mpv
            .command("screenshot-to-file", &[path.as_ref(), "subtitles"])
    }

    pub fn drain_events(&mut self, state: &mut PlaybackState) {
        while let Some(event) = self.mpv.wait_event(0.0) {
            match event {
                Err(error) => {
                    log::warn!("mpv event error: {error}");
                    let error = if state.phase == Phase::Loading {
                        CeriumError::unsupported()
                    } else {
                        CeriumError::engine(error)
                    };
                    state.fail(error);
                }
                Ok(libmpv2::events::Event::PropertyChange { name, change, .. }) => {
                    let name = name.to_string();
                    let change = Value::from(change);
                    self.apply_property(&name, change, state);
                }
                Ok(libmpv2::events::Event::FileLoaded) => {
                    self.load_started = None;
                    self.eof = false;
                    state.phase = Phase::Ready;
                    state.pending_path = None;
                    state.error = None;
                    if let Ok(path) = self.mpv.get_property::<String>("path") {
                        state.path = Some(path.into());
                    }
                    self.tracks_dirty = true;
                    self.chapters_dirty = true;
                    let hwdec = self
                        .mpv
                        .get_property::<String>("hwdec-current")
                        .unwrap_or_default();
                    log::debug!("file loaded (hwdec {hwdec:?})");
                    if let Err(error) = self.refresh_shaders() {
                        log::warn!("shaders: {error}");
                    }
                    self.refresh_playing(state);
                    self.refresh_tags(state);
                    state.media_info = self.media_info(state);
                }
                Ok(libmpv2::events::Event::EndFile(reason)) => {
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
            ("Artist", "metadata/by-key/Artist"),
            ("Album", "metadata/by-key/Album"),
        ] {
            if let Some(value) = text(key).filter(|value| !value.trim().is_empty()) {
                info.file.push((label.into(), value.trim().to_string()));
            }
        }
        if let Some(format) = text("file-format").filter(|value| !value.is_empty()) {
            info.file.push(("Container".into(), format));
        }
        if let Some(size) = text("file-size").filter(|value| !value.is_empty()) {
            info.file.push(("Size".into(), file_size(&size)));
        }
        if state.duration > 0.0 {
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
                .filter(|fps| *fps > 0.0)
                .or_else(|| {
                    self.mpv
                        .get_property::<f64>("estimated-vf-fps")
                        .ok()
                        .filter(|fps| *fps > 0.0)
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

        if let Some(track) = state
            .audio_tracks
            .iter()
            .find(|track| Some(track.id) == state.audio_id)
            .or_else(|| state.audio_tracks.first())
        {
            info.audio.push(("Track".into(), track.label()));
        }
        if let Some(codec) = text("audio-codec").filter(|value| !value.is_empty()) {
            info.audio.push(("Codec".into(), codec));
        }
        if let Some(rate) = number("audio-params/samplerate").filter(|value| *value > 0) {
            info.audio
                .push(("Sample rate".into(), format!("{rate} Hz")));
        }
        if let Some(channels) = state
            .audio_tracks
            .iter()
            .find(|track| Some(track.id) == state.audio_id)
            .or_else(|| state.audio_tracks.first())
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
        } else if let Some(interop) = state.hwdec_interop.as_deref() {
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
            ("volume", Value::Double(volume)) => state.volume = volume,
            ("mute", Value::Flag(muted)) => state.muted = muted,
            ("path", Value::Str(path)) => state.path = Some(path.into()),
            ("duration", Value::Double(duration)) => state.duration = duration,
            ("speed", Value::Double(speed)) => state.speed = speed,
            ("loop-file", Value::Flag(active)) => {
                state.loop_mode = if active {
                    LoopMode::File
                } else if state.loop_mode == LoopMode::File {
                    LoopMode::Off
                } else {
                    state.loop_mode
                };
            }
            ("loop-playlist", Value::Flag(active)) => {
                state.loop_mode = if active {
                    LoopMode::Playlist
                } else if state.loop_mode == LoopMode::Playlist {
                    LoopMode::Off
                } else {
                    state.loop_mode
                };
            }
            ("track-list/count", Value::Int64(_)) => self.tracks_dirty = true,
            ("chapters", Value::Int64(_)) => self.chapters_dirty = true,
            ("chapter", Value::Int64(index)) => state.chapter = Some(index.max(0) as usize),
            ("chapter", Value::None) => state.chapter = None,
            ("aid", Value::Int64(id)) => state.audio_id = Some(id),
            ("aid", Value::None) => state.audio_id = None,
            ("sid", Value::Int64(id)) => state.subtitle_id = Some(id),
            ("sid", Value::None) => state.subtitle_id = None,
            ("sub-visibility", Value::Flag(visible)) => state.subtitles_visible = visible,
            ("hwdec-current", Value::Str(value)) => {
                state.hwdec = Some(value);
            }
            ("hwdec-interop", Value::Str(value)) => {
                state.hwdec_interop = Some(value);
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
        let now = Instant::now();
        let due = matches!(state.phase, Phase::Ready | Phase::Ended)
            && self
                .last_time_poll
                .is_none_or(|last| now.duration_since(last) >= POSITION_POLL);
        if due {
            self.last_time_poll = Some(now);
            if let Ok(position) = self.mpv.get_property::<f64>("time-pos") {
                state.position = position;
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
                    .get_property(&format!("chapter-list/{index}/time"))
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
        let name = path.to_string_lossy();
        self.mpv
            .command("audio-add", &[&name, "select"])
            .map_err(|error| error.to_string())
    }

    pub fn set_track(&mut self, kind: &str, id: i64) {
        let property = if kind == "sub" { "sid" } else { "aid" };
        let value = if id == 0 {
            "no".to_string()
        } else {
            id.to_string()
        };
        let _ = self.mpv.set_property(property, value);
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
        let _ = self.mpv.set_property("audio-device", "auto");
        Err(format!(
            "The audio device “{name}” is unavailable. Using the system default."
        ))
    }

    /// Language preferences apply to the next file mpv loads.
    pub fn set_languages(&mut self, audio: &str, subtitles: &str) {
        let _ = self.mpv.set_property("alang", audio);
        let _ = self.mpv.set_property("slang", subtitles);
    }

    pub fn apply_video_shaders(&mut self, video: &VideoSettings) -> Result<(), String> {
        self.shader_preset = video.shader_preset;
        self.refresh_shaders()
    }

    fn refresh_shaders(&mut self) -> Result<(), String> {
        let height = self
            .mpv
            .get_property::<i64>("video-params/h")
            .unwrap_or(0)
            .clamp(0, u32::MAX as i64) as u32;
        let paths = crate::shaders::paths(self.shader_preset, height)?;
        log::debug!(
            "shaders: {} for {}p ({} files)",
            self.shader_preset.label(),
            height,
            paths.len()
        );
        self.mpv
            .set_property("glsl-shaders", shader_list(&paths).as_str())
            .map_err(|error| error.to_string())
    }

    pub fn apply_subtitle_settings(&mut self, subtitles: &SubtitleSettings) {
        let style = subtitles.style();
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
            let _ = self.mpv.set_property(name, value);
        }
        for (name, value) in [
            ("sub-scale", style.scale),
            ("sub-pos", style.position as f64),
            ("sub-font-size", style.font_size),
            ("sub-line-spacing", style.line_spacing),
            ("sub-spacing", style.letter_spacing),
            ("sub-outline-size", style.border_size),
            ("sub-shadow-offset", style.shadow_offset),
        ] {
            let _ = self.mpv.set_property(name, value);
        }
        for (name, value) in [
            ("sub-margin-x", style.margin_x as i64),
            ("sub-margin-y", style.margin_y as i64),
        ] {
            let _ = self.mpv.set_property(name, value);
        }
        for (name, value) in [
            ("sub-font", font),
            ("sub-color", text.as_str()),
            ("sub-outline-color", outline.as_str()),
            ("sub-back-color", background.as_str()),
        ] {
            let _ = self.mpv.set_property(name, value);
        }
        let _ = self.mpv.set_property("sub-bold", style.bold);
        let _ = self.mpv.set_property("sub-italic", style.italic);

        let behavior = [
            ("sub-auto", subtitles.auto.as_str()),
            ("subs-fallback", subtitles.fallback.as_str()),
            ("subs-fallback-forced", subtitles.fallback_forced.as_str()),
            (
                "subs-with-matching-audio",
                subtitles.matching_audio.as_str(),
            ),
            ("sub-shaper", subtitles.shaper.as_str()),
            ("sub-hinting", subtitles.hinting.as_str()),
            ("sub-codepage", subtitles.codepage.as_str()),
        ];
        for (name, value) in behavior {
            let _ = self.mpv.set_property(name, value);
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
            let _ = self.mpv.set_property(name, value);
        }

        // List properties take a string; the separators differ in mpv.
        let paths = subtitles.file_paths.trim();
        let _ = self.mpv.set_property("sub-file-paths", paths);
        let overrides = subtitles.ass_style_overrides.trim();
        let _ = self.mpv.set_property("sub-ass-style-overrides", overrides);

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
        let _ = self.mpv.set_property("sub-visibility", !visible);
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

/// mpv separates list values with `;` on Windows and `:` elsewhere.
fn shader_list(paths: &[String]) -> String {
    paths.join(if cfg!(windows) { ";" } else { ":" })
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
    if bytes >= 1024.0 * 1024.0 {
        format!("{:.1} MiB", bytes / (1024.0 * 1024.0))
    } else if bytes >= 1024.0 {
        format!("{:.1} KiB", bytes / 1024.0)
    } else {
        format!("{bytes:.0} B")
    }
}

fn frame_rate(fps: f64) -> String {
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
/// even so chroma planes do not need rounding by the decoder.
fn crop_rect(width: i64, height: i64, ratio: f64) -> (i64, i64, i64, i64) {
    let source = width as f64 / height as f64;
    let (w, h) = if source > ratio {
        (((height as f64 * ratio) as i64).max(2) & !1, height)
    } else {
        (width, ((width as f64 / ratio) as i64).max(2) & !1)
    };
    ((width - w) / 2, (height - h) / 2, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ErrorKind;
    use std::io::Write;

    #[test]
    fn shader_paths_use_the_platform_separator() {
        let paths = vec!["a.glsl".to_string(), "b.glsl".to_string()];
        let expected = if cfg!(windows) {
            "a.glsl;b.glsl"
        } else {
            "a.glsl:b.glsl"
        };
        assert_eq!(shader_list(&paths), expected);
    }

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
        assert_eq!(
            player.handle().get_property::<f64>("audio-delay").unwrap(),
            -0.4
        );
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
        let mut state = PlaybackState {
            phase: Phase::Ready,
            path: Some(std::path::PathBuf::from("/media/a.mkv")),
            position: 42.0,
            duration: 100.0,
            playing: true,
            ..Default::default()
        };
        player.stop_playback(&mut state);
        assert_eq!(state.phase, Phase::Ready);
        assert_eq!(state.path.as_deref(), Some(Path::new("/media/a.mkv")));
        assert_eq!(state.position, 0.0);
        assert!(!state.playing);
        assert!(player.handle().get_property::<bool>("pause").unwrap());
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
            "inf"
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

        player.apply_property("loop-file", Value::Flag(true), &mut state);
        player.apply_property("loop-playlist", Value::Flag(false), &mut state);
        assert_eq!(state.loop_mode, LoopMode::File);
        player.apply_property("loop-file", Value::Flag(false), &mut state);
        player.apply_property("loop-playlist", Value::Flag(true), &mut state);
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
        assert_eq!(
            player.get_option("glsl-shaders").as_deref(),
            Some("/tmp/a.glsl:/tmp/b.glsl")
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
