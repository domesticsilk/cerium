#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(unix)]
use guth_wayland_dnd::{DndEvent, DropCompletion, FileDnd};
use raw_window_handle::HasDisplayHandle;
#[cfg(windows)]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use cerium::brand;
use cerium::inhibit::Inhibitor;
use cerium::input::{handle_dropped_files, Action, Args, Keymap, Outcome, USAGE};
use cerium::instance;
use cerium::mpris;
use cerium::player::Player;
use cerium::playlist::Playlist;
use cerium::probe::Media;
use cerium::render::{display_kind_from_raw, DisplayKind, RenderSession};
use cerium::session::{
    format_delay, geometry_from, SaveDebounce, Session, WindowGeometry, MAX_SYNC_DELAY,
};
use cerium::settings::schema::{PROFILE_LIMIT, PROFILE_NAME_MAX};
use cerium::settings::{store, FrameRate, Hwdec, PlaybackProfile, Settings, ShaderPreset};
use cerium::state::{
    speed_step, toggle_speed, view_for_state, AspectMode, CeriumError, LoopMode, Phase, Picture,
    PlaybackState, SubtitleStyle, View,
};
use cerium::thumbs::Thumbnailer;
use cerium::ui::settings::SettingsEditor;
use cerium::ui::shortcuts::{ShortcutEdit, ShortcutEditor};
use cerium::ui::{
    about_panel, bookmarks_panel, default_player_panel, display_text, gallery, media_info_panel,
    picture_panel, profiles_panel, root_ui, set_reduced_motion, settings_page, theme,
    BookmarkAction, ProfileAction, UiCallbacks,
};
use cerium::update::{self, InstallAction, UpdateInfo, UpdateState, UpdateStatus};

enum Command {
    TogglePlay,
    Next,
    Previous,
    Stop,
    Seek(f64),
    /// Relative seek, resolved against the latest seek target so rapid
    /// same-frame key presses accumulate instead of collapsing.
    SeekBy(f64),
    Volume(f64),
    VolumeBy(f64),
    Speed(f64),
    SpeedStep(i32),
    SpeedToggle,
    /// A speed chosen from the speed popup; also becomes the toggle target.
    CustomSpeed(f64),
    Loop(LoopMode),
    LoopNext,
    Shuffle(bool),
    ShuffleToggle,
    MovePlaylist(isize),
    MovePlaylistTo(usize, usize),
    Rotate,
    FlipH,
    FlipV,
    Aspect(AspectMode),
    Crop(AspectMode),
    PicturePanel,
    ApplyPicture(Picture),
    NudgeAudioDelay(f64),
    NudgeSubtitleDelay(f64),
    ResetAudioDelay,
    ResetSubtitleDelay,
    LoopABStart,
    LoopABEnd,
    LoopABClear,
    FrameStep(bool),
    Chapter(i64),
    Fullscreen,
    Pin,
    Select(usize),
    Remove(usize),
    Mute,
    Track(String, i64),
    AudioDevice(String),
    ExternalAudio,
    ToggleSubtitles,
    MediaInfo,
    Shortcuts,
    Settings,
    About,
    OpenConfig,
    SetDefaultPlayer,
    ApplyDefaultPlayer,
    Profiles,
    BookmarkAdd(String),
    Bookmarks,
    BookmarkJump(usize),
    BookmarkDelete(usize),
    SaveProfile(String),
    ApplyProfile(usize),
    DeleteProfile(usize),
    Retry,
    SubtitleStyle(SubtitleStyle),
    ShaderPreset(ShaderPreset),
    Maximize,
    Minimize,
    Close,
    CopyDetails,
    OpenFile,
    OpenRecent(usize),
    ClearHistory,
    Screenshot,
    ExportPlaylist,
    InstallUpdate,
}

enum UpdateEvent {
    CheckFinished(Result<Option<UpdateInfo>, String>),
    Progress {
        version: String,
        received: u64,
        total: Option<u64>,
    },
    InstallFinished(Result<InstallAction, String>),
}

/// Results from native file dialogs, which run on a worker thread so the
/// UI (and D-Bus polling) never freezes behind a portal dialog.
enum DialogEvent {
    OpenFiles(Option<Vec<PathBuf>>),
    ExternalAudio(Option<PathBuf>),
    ExportPlaylist(Option<PathBuf>, Vec<PathBuf>),
    ExportSettings(Option<PathBuf>),
    ImportSettings(Option<PathBuf>),
}

/// Memoized MPRIS strings so publishing every frame does not re-normalize
/// paths or re-derive the title.
#[derive(Default)]
struct MprisCache {
    path: Option<PathBuf>,
    url: Option<String>,
    art_path: Option<PathBuf>,
    art_url: Option<String>,
    title_key: Option<(Option<PathBuf>, String)>,
    title: String,
}

#[derive(Clone, Default)]
struct CommandQueue(Rc<RefCell<Vec<Command>>>);

impl CommandQueue {
    fn push(&self, command: Command) {
        self.0.borrow_mut().push(command);
    }

    fn drain(&self) -> Vec<Command> {
        self.0.borrow_mut().drain(..).collect()
    }
}

/// (path, audio track, subtitle track, phase) the media-info panel
/// was last built for; rebuilt when any of them changes.
type MediaInfoKey = (Option<PathBuf>, Option<i64>, Option<i64>, Phase);

struct CeriumApp {
    session: Option<Arc<RenderSession>>,
    state: PlaybackState,
    playlist: Playlist,
    callbacks: UiCallbacks,
    queue: CommandQueue,
    fullscreen: bool,
    sent_fullscreen: bool,
    pinned: bool,
    settings_was_open: bool,
    /// The current file's end has been handled; reset on every load.
    advanced: bool,
    /// Edge trigger for `Phase::Ended` so auto-advance fires once per EOF,
    /// never from a position threshold (PLY-02).
    was_ended: bool,
    /// Paths already played in this shuffle cycle; shuffle with loop off
    /// terminates when every entry has played.
    shuffle_played: Vec<PathBuf>,
    /// App-owned loop truth. mpv only loops the file (see `mpv_loop_mode`),
    /// so its `loop-playlist=no` report must not downgrade Playlist mode.
    loop_mode: LoopMode,
    /// Latest seek target, so relative seeks accumulate while mpv catches up.
    pending_seek: Option<(f64, Instant)>,
    /// Monotonic per-load id for MPRIS track ids.
    track_generation: u64,
    mpris_cache: MprisCache,
    /// The settings file existed but could not be loaded; never overwrite it.
    settings_load_failed: bool,
    settings_save_warned: bool,
    dialog_open: bool,
    dialog_tx: Sender<DialogEvent>,
    dialog_rx: Receiver<DialogEvent>,
    media_info_key: Option<MediaInfoKey>,
    restart_args: Vec<std::ffi::OsString>,
    window_title: String,
    gl_info: String,
    display: DisplayKind,
    settings: Settings,
    settings_warnings: Vec<String>,
    session_store: Session,
    resume_at: Option<f64>,
    session_debounce: SaveDebounce,
    settings_debounce: SaveDebounce,
    last_resume_update: Instant,
    last_resume_save: Instant,
    last_recent: Option<(PathBuf, Option<f64>)>,
    last_playing: bool,
    geometry: Option<WindowGeometry>,
    geometry_applied: bool,
    started: Instant,
    frames: u64,
    last_stats: Instant,
    last_stats_frames: u64,
    logged_playback: bool,
    allow_resume: bool,
    media_open: bool,
    picture_open: bool,
    keymap: Keymap,
    shortcuts: ShortcutEditor,
    settings_editor: SettingsEditor,
    gallery: bool,
    about_open: bool,
    about_text: String,
    confirm_default: bool,
    profiles_open: bool,
    profile_name: String,
    bookmarks_open: bool,
    bookmark_note: String,
    bookmark_path: Option<PathBuf>,
    restart_requested: bool,
    restart_exe: Option<PathBuf>,
    update_handoff: bool,
    auto_update_checked: bool,
    update_state: UpdateState,
    update_tx: Sender<UpdateEvent>,
    update_rx: Receiver<UpdateEvent>,
    thumbnails: Thumbnailer,
    media: Media,
    inhibitor: Inhibitor,
    instance: Option<instance::Server>,
    mpris: Option<mpris::Service>,
    /// Wayland delivers file drops outside winit 0.30, which eframe still uses.
    #[cfg(unix)]
    dnd: Option<FileDnd>,
}

impl CeriumApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        started: Instant,
        args: Args,
        instance: Option<instance::Server>,
    ) -> Self {
        theme::install_fonts(&cc.egui_ctx);

        let opened_from_args = !args.files.is_empty();
        let mut restart_args = Vec::new();
        if args.fullscreen {
            restart_args.push("--fullscreen".into());
        }
        if args.no_resume {
            restart_args.push("--no-resume".into());
        }
        if args.gallery {
            restart_args.push("--gallery".into());
        }
        if args.x11 {
            restart_args.push("--x11".into());
        }
        let mut playlist = Playlist::new();
        let mut startup_notices: Vec<String> = Vec::new();
        match cerium::playlist::resolve_open_paths(args.files) {
            Ok((files, index)) => playlist.restore(files, index),
            Err(error) => startup_notices.push(format!("Could not read the playlist: {error}")),
        }
        let allow_resume = !args.no_resume;

        let mut state = PlaybackState::default();
        let loaded = store::load_settings(&store::settings_path());
        let settings_load_failed = loaded.failed;
        if loaded.failed {
            startup_notices.push(
                "Settings could not be loaded. Defaults are in use and the file will not be overwritten."
                    .to_string(),
            );
        }
        let mut settings_warnings = loaded.warnings;
        let mut settings = loaded.settings;
        let (keymap, shortcut_warnings) = Keymap::from_settings(&settings.shortcuts.bindings);
        settings_warnings.extend(shortcut_warnings);
        for warning in &settings_warnings {
            log::warn!("settings: {warning}");
        }
        settings.shortcuts.bindings = keymap.to_settings();
        theme::set_theme(
            settings.interface.theme,
            settings.interface.appearance,
            settings.interface.custom_accent.as_deref(),
        );
        theme::set_layout(settings.interface.layout);
        theme::apply(&cc.egui_ctx);
        cc.egui_ctx.set_zoom_factor(settings.interface.scale as f32);
        state.volume_max = settings.audio.volume_limit.max();
        state.subtitle_style = settings.subtitles.style();
        let session_store = Session::load(&store::session_path());
        if playlist.is_empty() && settings.playlist.restore {
            let stored = session_store.playlist_paths();
            let mut survivors = Vec::new();
            let mut selected = None;
            for (position, path) in stored.iter().enumerate() {
                if path.is_file() {
                    if position == session_store.playlist_index {
                        selected = Some(survivors.len());
                    }
                    survivors.push(path.clone());
                }
            }
            if !survivors.is_empty() {
                let index = selected.unwrap_or(0);
                log::info!(
                    "restored playlist: {} items, index {index}",
                    survivors.len()
                );
                playlist.restore(survivors, index);
            }
        }
        let resume_at = if allow_resume && settings.playback.resume {
            playlist
                .current()
                .and_then(|path| session_store.resume_position(path))
        } else {
            None
        };
        let now = Instant::now();
        let mut startup_error: Option<CeriumError> = None;
        let has_gl = cc.gl.is_some();
        let gl_info = cc
            .gl
            .as_ref()
            .map(|gl| {
                use eframe::glow::HasContext;
                // SAFETY: eframe hands the app creator a current GL context.
                unsafe {
                    format!(
                        "{} | {} | {}",
                        gl.get_parameter_string(eframe::glow::VENDOR),
                        gl.get_parameter_string(eframe::glow::RENDERER),
                        gl.get_parameter_string(eframe::glow::VERSION)
                    )
                }
            })
            .unwrap_or_else(|| "unavailable".to_string());
        let proc = cc.get_proc_address.clone();
        let display = cc
            .display_handle()
            .map(|handle| display_kind_from_raw(&handle.as_raw()))
            .unwrap_or(DisplayKind::None);
        #[cfg(unix)]
        let dnd = FileDnd::attach(cc, {
            let ctx = cc.egui_ctx.clone();
            move || ctx.request_repaint()
        });
        #[cfg(unix)]
        if dnd.is_some() {
            log::info!("native Wayland file drops attached");
        }

        let session = match proc {
            Some(proc) if has_gl => match Player::new() {
                Ok(mut player) => {
                    let limit = settings.audio.volume_limit;
                    let _ = player.handle_mut().set_property("volume-max", limit.max());
                    player.set_volume(settings.audio.volume, limit);
                    let _ = player
                        .handle_mut()
                        .set_property("mute", settings.audio.mute);
                    let _ = player
                        .handle_mut()
                        .set_property("hwdec", hwdec_value(settings.video.hwdec));
                    let _ = player
                        .handle_mut()
                        .set_property("keep-open", settings.playback.keep_open);
                    player.set_languages(
                        &settings.playback.audio_language,
                        &settings.playback.subtitle_language,
                    );
                    player.apply_subtitle_settings(&settings.subtitles);
                    player.apply_audio_filters(&settings.audio);
                    if let Err(error) = player.apply_video_filters(&settings.video) {
                        log::warn!("video filters: {error}");
                        startup_notices.push(format!("Video filters: {error}"));
                    }
                    if let Err(error) = player.apply_video_shaders(&settings.video) {
                        log::warn!("shaders: {error}");
                        startup_notices.push(format!("Shaders: {error}"));
                    }
                    match player.set_audio_device(&settings.audio.device) {
                        Ok(device) => state.audio_device = device,
                        Err(message) => {
                            log::warn!("{message}");
                            state.audio_device = "auto".to_string();
                            // Do not keep retrying (and re-warning about) a
                            // device that does not work.
                            settings.audio.device = "auto".to_string();
                            startup_notices.push(message);
                        }
                    }
                    let ctx = cc.egui_ctx.clone();
                    let wake_ctx = ctx.clone();
                    // mpv wakes the event loop at audio-buffer rate; video
                    // frames already repaint through the render callback. The
                    // 1 ms delay avoids egui's double pass per zero-delay request.
                    player.handle_mut().set_wakeup_callback(move || {
                        wake_ctx.request_repaint_after(Duration::from_millis(1));
                    });
                    match RenderSession::new(player, proc, display) {
                        Ok(session) => {
                            session.set_update_callback(ctx);
                            Some(session)
                        }
                        Err(error) => {
                            startup_error = Some(CeriumError::render_init(error));
                            None
                        }
                    }
                }
                Err(error) => {
                    startup_error = Some(CeriumError::engine_init(error));
                    None
                }
            },
            _ => {
                startup_error = Some(CeriumError::render_init(
                    "This window has no OpenGL context.",
                ));
                None
            }
        };

        if let Some(session) = &session {
            if let Some(first) = playlist.current().map(PathBuf::from) {
                if let Some(Err(error)) =
                    session.with_player(|player| player.load(&first, &mut state))
                {
                    state.report_open_error(error);
                }
            }
        }
        if let Some(error) = startup_error {
            log::error!("startup failed: {}", error.message);
            state.fail(error);
        }
        if !startup_notices.is_empty() {
            state.set_notice(startup_notices.join("; "));
        }

        let queue = CommandQueue::default();
        let devices_session = session.clone();
        let callbacks = UiCallbacks {
            on_toggle_play: Box::new({
                let q = queue.clone();
                move || q.push(Command::TogglePlay)
            }),
            on_next: Box::new({
                let q = queue.clone();
                move || q.push(Command::Next)
            }),
            on_previous: Box::new({
                let q = queue.clone();
                move || q.push(Command::Previous)
            }),
            on_seek: Box::new({
                let q = queue.clone();
                move |seconds| q.push(Command::Seek(seconds))
            }),
            on_volume: Box::new({
                let q = queue.clone();
                move |volume| q.push(Command::Volume(volume))
            }),
            on_speed: Box::new({
                let q = queue.clone();
                move |speed| q.push(Command::Speed(speed))
            }),
            on_custom_speed: Box::new({
                let q = queue.clone();
                move |speed| q.push(Command::CustomSpeed(speed))
            }),
            on_loop: Box::new({
                let q = queue.clone();
                move |mode| q.push(Command::Loop(mode))
            }),
            on_shuffle: Box::new({
                let q = queue.clone();
                move |on| q.push(Command::Shuffle(on))
            }),
            on_rotate: Box::new({
                let q = queue.clone();
                move || q.push(Command::Rotate)
            }),
            on_flip_h: Box::new({
                let q = queue.clone();
                move || q.push(Command::FlipH)
            }),
            on_flip_v: Box::new({
                let q = queue.clone();
                move || q.push(Command::FlipV)
            }),
            on_aspect: Box::new({
                let q = queue.clone();
                move |aspect| q.push(Command::Aspect(aspect))
            }),
            on_crop: Box::new({
                let q = queue.clone();
                move |crop| q.push(Command::Crop(crop))
            }),
            on_audio_delay: Box::new({
                let q = queue.clone();
                move |delta| q.push(Command::NudgeAudioDelay(delta))
            }),
            on_subtitle_delay: Box::new({
                let q = queue.clone();
                move |delta| q.push(Command::NudgeSubtitleDelay(delta))
            }),
            on_audio_delay_reset: Box::new({
                let q = queue.clone();
                move || q.push(Command::ResetAudioDelay)
            }),
            on_subtitle_delay_reset: Box::new({
                let q = queue.clone();
                move || q.push(Command::ResetSubtitleDelay)
            }),
            on_loop_ab_start: Box::new({
                let q = queue.clone();
                move || q.push(Command::LoopABStart)
            }),
            on_loop_ab_end: Box::new({
                let q = queue.clone();
                move || q.push(Command::LoopABEnd)
            }),
            on_loop_ab_clear: Box::new({
                let q = queue.clone();
                move || q.push(Command::LoopABClear)
            }),
            on_fullscreen: Box::new({
                let q = queue.clone();
                move || q.push(Command::Fullscreen)
            }),
            on_stop: Box::new({
                let q = queue.clone();
                move || q.push(Command::Stop)
            }),
            on_screenshot: Box::new({
                let q = queue.clone();
                move || q.push(Command::Screenshot)
            }),
            on_media_info: Box::new({
                let q = queue.clone();
                move || q.push(Command::MediaInfo)
            }),
            on_picture: Box::new({
                let q = queue.clone();
                move || q.push(Command::PicturePanel)
            }),
            on_picture_change: Box::new({
                let q = queue.clone();
                move |picture| q.push(Command::ApplyPicture(picture))
            }),
            on_pin: Box::new({
                let q = queue.clone();
                move || q.push(Command::Pin)
            }),
            on_playlist_select: Box::new({
                let q = queue.clone();
                move |index| q.push(Command::Select(index))
            }),
            on_playlist_remove: Box::new({
                let q = queue.clone();
                move |index| q.push(Command::Remove(index))
            }),
            on_playlist_move: Box::new({
                let q = queue.clone();
                move |from, to| q.push(Command::MovePlaylistTo(from, to))
            }),
            on_playlist_export: Box::new({
                let q = queue.clone();
                move || q.push(Command::ExportPlaylist)
            }),
            on_mute: Box::new({
                let q = queue.clone();
                move || q.push(Command::Mute)
            }),
            on_track: Box::new({
                let q = queue.clone();
                move |kind: &str, id| q.push(Command::Track(kind.to_string(), id))
            }),
            on_audio_devices: Box::new(move || {
                devices_session
                    .as_ref()
                    .and_then(|session| session.with_player(|player| player.audio_devices()))
                    .unwrap_or_default()
            }),
            on_audio_device: Box::new({
                let q = queue.clone();
                move |device| q.push(Command::AudioDevice(device))
            }),
            on_external_audio: Box::new({
                let q = queue.clone();
                move || q.push(Command::ExternalAudio)
            }),
            on_subtitle_style: Box::new({
                let q = queue.clone();
                move |style: SubtitleStyle| q.push(Command::SubtitleStyle(style))
            }),
            on_shader_preset: Box::new({
                let q = queue.clone();
                move |preset: ShaderPreset| q.push(Command::ShaderPreset(preset))
            }),
            on_maximize: Box::new({
                let q = queue.clone();
                move || q.push(Command::Maximize)
            }),
            on_minimize: Box::new({
                let q = queue.clone();
                move || q.push(Command::Minimize)
            }),
            on_close: Box::new({
                let q = queue.clone();
                move || q.push(Command::Close)
            }),
            on_copy_details: Box::new({
                let q = queue.clone();
                move || q.push(Command::CopyDetails)
            }),
            on_open_file: Box::new({
                let q = queue.clone();
                move || q.push(Command::OpenFile)
            }),
            on_recent: Box::new({
                let q = queue.clone();
                move |index| q.push(Command::OpenRecent(index))
            }),
            on_clear_history: Box::new({
                let q = queue.clone();
                move || q.push(Command::ClearHistory)
            }),
            on_shortcuts: Box::new({
                let q = queue.clone();
                move || q.push(Command::Shortcuts)
            }),
            on_settings: Box::new({
                let q = queue.clone();
                move || q.push(Command::Settings)
            }),
            on_about: Box::new({
                let q = queue.clone();
                move || q.push(Command::About)
            }),
            on_open_config: Box::new({
                let q = queue.clone();
                move || q.push(Command::OpenConfig)
            }),
            on_set_default: Box::new({
                let q = queue.clone();
                move || q.push(Command::SetDefaultPlayer)
            }),
            on_profiles: Box::new({
                let q = queue.clone();
                move || q.push(Command::Profiles)
            }),
            on_bookmark_add: Box::new({
                let q = queue.clone();
                move || q.push(Command::BookmarkAdd(String::new()))
            }),
            on_bookmarks: Box::new({
                let q = queue.clone();
                move || q.push(Command::Bookmarks)
            }),
            on_retry: Box::new({
                let q = queue.clone();
                move || q.push(Command::Retry)
            }),
            on_install_update: Box::new({
                let q = queue.clone();
                move || q.push(Command::InstallUpdate)
            }),
        };
        let geometry = session_store.window.clone();
        let (update_tx, update_rx) = mpsc::channel();
        let (dialog_tx, dialog_rx) = mpsc::channel();

        let mut app = Self {
            session,
            state,
            playlist,
            callbacks,
            queue,
            fullscreen: args.fullscreen,
            sent_fullscreen: false,
            pinned: false,
            settings_was_open: false,
            advanced: false,
            was_ended: false,
            shuffle_played: Vec::new(),
            loop_mode: LoopMode::Off,
            pending_seek: None,
            track_generation: 0,
            mpris_cache: MprisCache::default(),
            settings_load_failed,
            settings_save_warned: false,
            dialog_open: false,
            dialog_tx,
            dialog_rx,
            media_info_key: None,
            restart_args,
            window_title: "cerium".to_string(),
            gl_info,
            display,
            settings,
            settings_warnings,
            session_store,
            resume_at,
            session_debounce: SaveDebounce::default(),
            settings_debounce: SaveDebounce::default(),
            last_resume_update: now,
            last_resume_save: now,
            last_recent: None,
            last_playing: false,
            geometry,
            geometry_applied: false,
            started,
            frames: 0,
            last_stats: started,
            last_stats_frames: 0,
            logged_playback: false,
            allow_resume,
            media_open: false,
            picture_open: false,
            keymap,
            shortcuts: ShortcutEditor::default(),
            settings_editor: SettingsEditor::default(),
            gallery: args.gallery,
            about_open: false,
            about_text: String::new(),
            confirm_default: false,
            profiles_open: false,
            bookmarks_open: false,
            bookmark_note: String::new(),
            bookmark_path: None,
            profile_name: String::new(),
            restart_requested: false,
            restart_exe: None,
            update_handoff: false,
            auto_update_checked: false,
            update_state: UpdateState::default(),
            update_tx,
            update_rx,
            thumbnails: Thumbnailer::new(),
            media: Media::new(),
            inhibitor: Inhibitor::start(),
            instance,
            // MPRIS on Linux, SMTC on Windows; neither probes the other
            // platform's desktop protocol.
            mpris: {
                #[cfg(unix)]
                {
                    mpris::Service::start()
                }
                #[cfg(windows)]
                {
                    match cc.window_handle().map(|handle| handle.as_raw()) {
                        Ok(RawWindowHandle::Win32(handle)) => {
                            mpris::Service::start_with_hwnd(handle.hwnd.get(), None)
                        }
                        _ => {
                            log::warn!("smtc: no Win32 window handle; media controls are off");
                            None
                        }
                    }
                }
                #[cfg(not(any(unix, windows)))]
                {
                    None
                }
            },
            #[cfg(unix)]
            dnd,
        };
        // D-Bus requests must wake an idle UI, or media keys and second
        // launches sit in the queue until unrelated input arrives.
        let wake_ctx = cc.egui_ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || wake_ctx.request_repaint());
        if let Some(service) = &app.mpris {
            service.set_wake(wake.clone());
        }
        if let Some(server) = &app.instance {
            server.set_wake(wake);
        }
        // A restored queue is already what session.toml holds; only a queue
        // replaced from the command line needs writing back.
        if opened_from_args && !app.playlist.is_empty() {
            app.sync_playlist();
        }
        app.apply_file_sync();
        app
    }

    fn resume_target(&self, path: &Path) -> Option<f64> {
        if self.allow_resume && self.settings.playback.resume {
            self.session_store.resume_position(path)
        } else {
            None
        }
    }

    /// Apply the audio and subtitle delays remembered for the loaded file.
    fn apply_file_sync(&mut self) {
        let Some(path) = self.state.path.clone() else {
            return;
        };
        let (audio, subtitles) = self.session_store.sync_for(&path);
        self.state.audio_delay = audio;
        self.state.sub_delay = subtitles;
        if let Some(session) = &self.session {
            session.with_player(|player| {
                player.set_audio_delay(audio);
                player.set_sub_delay(subtitles);
            });
        }
    }

    /// Load `path` and run the bookkeeping every load needs, exactly once:
    /// resume target, per-file sync delays, end-of-file state, MPRIS track id.
    /// Returns false when there is no player or the load failed.
    fn load_path(&mut self, path: &Path, resume: Option<f64>, sync: bool) -> bool {
        let Some(session) = self.session.clone() else {
            return false;
        };
        self.resume_at = resume;
        self.advanced = false;
        self.was_ended = false;
        self.pending_seek = None;
        self.track_generation = self.track_generation.wrapping_add(1);
        let result = session.with_player(|player| player.load(path, &mut self.state));
        match result {
            Some(Ok(())) => {}
            Some(Err(error)) => {
                self.resume_at = None;
                self.state.report_open_error(error);
                return false;
            }
            None => {
                self.resume_at = None;
                return false;
            }
        }
        self.apply_file_sync();
        if sync {
            self.sync_playlist();
        }
        true
    }

    /// Select a playlist entry and play it (with its resume point).
    fn select_index(&mut self, index: usize) -> bool {
        if index >= self.playlist.len() {
            return false;
        }
        self.playlist.select(index);
        let Some(path) = self.playlist.current().map(PathBuf::from) else {
            return false;
        };
        let resume = self.resume_target(&path);
        self.load_path(&path, resume, true)
    }

    /// Start a fresh shuffle cycle from the current entry.
    fn reset_shuffle_cycle(&mut self) {
        self.shuffle_played.clear();
        if self.state.shuffle {
            if let Some(path) = self.playlist.current().map(PathBuf::from) {
                self.shuffle_played.push(path);
            }
        }
    }

    fn seek_to(&mut self, seconds: f64) {
        let Some(target) = seek_target(seconds, self.state.duration) else {
            return;
        };
        self.pending_seek = Some((target, Instant::now()));
        if let Some(session) = &self.session {
            session.with_player(|player| player.seek_to(target));
        }
    }

    fn seek_by(&mut self, delta: f64) {
        if !delta.is_finite() {
            return;
        }
        // mpv reports the new position asynchronously; accumulate rapid
        // relative seeks on the last target instead of the stale position.
        let base = match self.pending_seek {
            Some((target, at)) if at.elapsed() < Duration::from_secs(2) => target,
            _ => self.state.position,
        };
        self.seek_to(base + delta);
    }

    fn nudge_delay(&mut self, audio: bool, delta: f64) {
        if !delta.is_finite() {
            return;
        }
        let value = if audio {
            &mut self.state.audio_delay
        } else {
            &mut self.state.sub_delay
        };
        *value = sanitize_delay(*value + delta);
        let value = *value;
        if let Some(session) = &self.session {
            session.with_player(|player| {
                if audio {
                    player.set_audio_delay(value);
                } else {
                    player.set_sub_delay(value);
                }
            });
        }
        if let Some(path) = self.state.path.clone() {
            self.session_store
                .update_sync(&path, self.state.audio_delay, self.state.sub_delay);
            self.session_debounce.mark(Instant::now());
        }
        self.state.set_notice(format!(
            "{} delay {}",
            if audio { "Audio" } else { "Subtitle" },
            format_delay(value)
        ));
    }

    fn open_files(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() || self.session.is_none() {
            return;
        }
        // Resolve first: the resume point and last folder belong to the
        // selected playable entry, not to a `.m3u` wrapper, and a failed
        // resolution must not mutate any state.
        let (resolved, index) = match cerium::playlist::resolve_open_paths(paths) {
            Ok(resolved) => resolved,
            Err(detail) => {
                self.state.report_open_error(
                    CeriumError::new(
                        cerium::state::ErrorKind::Unsupported,
                        "The playlist could not be read.",
                    )
                    .with_detail(detail),
                );
                return;
            }
        };
        let Some(selected) = resolved.get(index).cloned() else {
            return;
        };
        self.session_store.set_last_dir(&selected);
        let resume = self.resume_target(&selected);
        self.playlist.restore(resolved, index);
        self.shuffle_played.clear();
        if self.load_path(&selected, resume, true) && self.state.shuffle {
            self.shuffle_played.push(selected);
        }
    }

    fn sync_playlist(&mut self) {
        self.session_store
            .set_playlist(self.playlist.entries(), self.playlist.index());
        self.session_debounce.mark(Instant::now());
    }

    fn track_session(&mut self) {
        if !matches!(self.state.phase, Phase::Ready | Phase::Ended) {
            return;
        }
        let now = Instant::now();
        if let Some(target) = self.resume_at.take() {
            let seekable = self.state.duration <= 0.0 || target < self.state.duration - 1.0;
            if seekable {
                log::info!("resuming at {target:.1} s");
                if let Some(session) = &self.session {
                    session.with_player(|player| player.seek_to(target));
                }
            }
            // The first poll still reports position 0, and saving that would
            // erase the resume point; wait out the update interval.
            self.last_resume_update = now;
            return;
        }
        let Some(path) = self.state.path.clone() else {
            return;
        };
        if let Some((target, _)) = self.pending_seek {
            if (self.state.position - target).abs() < 0.5 {
                self.pending_seek = None;
            }
        }
        // Recording is gated exactly like reading: with resume off (or
        // --no-resume) nothing is written to session.toml either.
        let record_resume = self.allow_resume && self.settings.playback.resume;
        if self.last_playing != self.state.playing {
            self.last_playing = self.state.playing;
            if record_resume {
                self.session_store.update_resume(
                    &path,
                    self.state.position,
                    self.state.duration,
                    self.settings.playback.resume_min_seconds,
                );
                self.session_debounce.mark(now);
            }
        }
        let duration = (self.state.duration > 0.0).then_some(self.state.duration);
        let recent_changed = match &self.last_recent {
            Some((last_path, last_duration)) => last_path != &path || *last_duration != duration,
            None => true,
        };
        if recent_changed {
            if let Err(error) = self.session_store.record_recent(
                &path,
                duration,
                self.settings.history.recent_limit,
            ) {
                log::debug!("could not record recent {}: {error}", path.display());
            } else {
                self.last_recent = Some((path.clone(), duration));
                self.session_debounce.mark(now);
            }
        }
        if now.duration_since(self.last_resume_update) >= Duration::from_secs(2) {
            self.last_resume_update = now;
            if record_resume {
                self.session_store.update_resume(
                    &path,
                    self.state.position,
                    self.state.duration,
                    self.settings.playback.resume_min_seconds,
                );
            }
            if now.duration_since(self.last_resume_save) >= Duration::from_secs(10) {
                self.last_resume_save = now;
                self.session_debounce.mark(now);
            }
        }
    }

    /// Write settings unless the on-disk file failed to load: overwriting a
    /// corrupt or newer-version file with defaults (then its `.bak` too)
    /// would destroy the user's only copy.
    fn save_settings_guarded(&mut self) {
        if self.settings_load_failed {
            if !self.settings_save_warned {
                self.settings_save_warned = true;
                log::warn!("settings file could not be loaded; not overwriting it");
                self.state.set_notice(
                    "Settings could not be loaded, so changes are not being saved.".to_string(),
                );
            }
            return;
        }
        if let Err(error) = store::save_settings(&store::settings_path(), &self.settings) {
            log::warn!("could not save settings: {error}");
        }
    }

    /// Profile actions are one-shot; write them now instead of waiting for a frame.
    fn save_settings_now(&mut self) {
        self.save_settings_guarded();
        self.settings_debounce.clear();
    }

    fn start_update_check(&mut self, ctx: &egui::Context) {
        if self.update_state.status.busy() {
            return;
        }
        self.update_state.info = None;
        self.update_state.status = UpdateStatus::Checking;
        ctx.request_repaint();
        let tx = self.update_tx.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("cerium-update-check".to_string())
            .spawn(move || {
                let result = update::check_for_update();
                let _ = tx.send(UpdateEvent::CheckFinished(result));
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            self.update_state.status =
                UpdateStatus::Failed(format!("Could not start the update check: {error}"));
        }
    }

    fn start_update_install(&mut self, ctx: &egui::Context) {
        if self.update_state.status.busy() {
            return;
        }
        let Some(info) = self.update_state.info.clone() else {
            return;
        };
        // The Linux installer renames a new binary over the running one, after which
        // /proc/self/exe points at "... (deleted)"; keep the real path for the restart.
        self.restart_exe = std::env::current_exe().ok();
        let version = info.version.clone();
        self.update_state.status = UpdateStatus::Downloading {
            version: version.clone(),
            received: 0,
            total: info.size,
        };
        ctx.request_repaint();
        let tx = self.update_tx.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("cerium-update-install".to_string())
            .spawn(move || {
                let result = {
                    let mut progress = |received, total| {
                        let _ = tx.send(UpdateEvent::Progress {
                            version: version.clone(),
                            received,
                            total,
                        });
                        ctx.request_repaint();
                    };
                    update::download_and_install(&info, &mut progress)
                };
                let _ = tx.send(UpdateEvent::InstallFinished(result));
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            self.restart_exe = None;
            self.update_state.status =
                UpdateStatus::Failed(format!("Could not start the update: {error}"));
        }
    }

    fn poll_update_events(&mut self, ctx: &egui::Context) {
        let mut close = false;
        while let Ok(event) = self.update_rx.try_recv() {
            match event {
                UpdateEvent::Progress {
                    version,
                    received,
                    total,
                } => {
                    if matches!(self.update_state.status, UpdateStatus::Downloading { .. }) {
                        self.update_state.status = UpdateStatus::Downloading {
                            version,
                            received,
                            total,
                        };
                    }
                }
                UpdateEvent::CheckFinished(result) => match result {
                    Ok(Some(info)) => {
                        let version = info.version.clone();
                        self.update_state.info = Some(info);
                        self.update_state.status = UpdateStatus::Available { version };
                    }
                    Ok(None) => {
                        self.update_state.info = None;
                        self.update_state.status = UpdateStatus::UpToDate;
                    }
                    Err(message) => self.update_state.status = UpdateStatus::Failed(message),
                },
                UpdateEvent::InstallFinished(result) => match result {
                    Ok(action) => {
                        self.update_handoff = matches!(action, InstallAction::Handoff);
                        self.restart_requested = true;
                        close = true;
                    }
                    Err(message) => self.update_state.status = UpdateStatus::Failed(message),
                },
            }
        }
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn flush_saves(&mut self) {
        let now = Instant::now();
        if self.session_debounce.ready(now) {
            if let Err(error) = self.session_store.save(&store::session_path()) {
                log::warn!("could not save session: {error}");
            }
            self.session_debounce.clear();
        }
        if self.settings_debounce.ready(now) {
            self.save_settings_guarded();
            self.settings_debounce.clear();
        }
    }

    fn diagnostics(&self, ctx: &egui::Context) -> String {
        let mut lines = vec![
            format!(
                "Cerium {} ({})",
                env!("CARGO_PKG_VERSION"),
                if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                }
            ),
            format!("OS: {} {}", std::env::consts::OS, std::env::consts::ARCH),
            format!(
                "Display: {} @ {:.2}x",
                self.display.label(),
                ctx.pixels_per_point()
            ),
            format!("GL: {}", self.gl_info),
        ];
        if let Some(session) = &self.session {
            session.with_player(|player| {
                let mpv = player.version();
                let ffmpeg = player
                    .handle()
                    .get_property::<String>("ffmpeg-version")
                    .unwrap_or_default();
                let drops: i64 = player
                    .handle()
                    .get_property("frame-drop-count")
                    .unwrap_or(0);
                let video_codec: String = player
                    .handle()
                    .get_property("video-codec")
                    .unwrap_or_default();
                let audio_codec: String = player
                    .handle()
                    .get_property("audio-codec-name")
                    .unwrap_or_default();
                let placebo: String = player
                    .handle()
                    .get_property("libplacebo-version")
                    .unwrap_or_default();
                lines.push(format!("mpv: {mpv}"));
                lines.push(format!("FFmpeg: {ffmpeg}"));
                if !placebo.is_empty() {
                    lines.push(format!("libplacebo: {placebo}"));
                }
                if !video_codec.is_empty() {
                    lines.push(format!("Video codec: {video_codec}"));
                }
                if !audio_codec.is_empty() {
                    lines.push(format!("Audio codec: {audio_codec}"));
                }
                lines.push(format!("Dropped frames: {drops}"));
            });
        }
        lines.push(format!(
            "Hardware decoding: {} ({})",
            self.state.hwdec.as_deref().unwrap_or("unknown"),
            self.state.hwdec_interop.as_deref().unwrap_or("none")
        ));
        if !self.settings_warnings.is_empty() {
            lines.push(format!(
                "Settings warnings: {}",
                self.settings_warnings.join("; ")
            ));
        }
        if !self.allow_resume {
            lines.push("Resume: disabled for this run".to_string());
        }
        if let Some(error) = &self.state.error {
            lines.push(format!("Error: {:?}: {}", error.kind, error.message));
            if let Some(detail) = &error.detail {
                lines.push(format!("Detail: {detail}"));
            }
        }
        lines.join("\n")
    }

    fn log_stats(&self, ui_fps: f64) {
        let Some(session) = &self.session else {
            return;
        };
        let render_frames = session.stats().frames;
        let paint_millis = session.stats().paint_micros / 1000;
        session.with_player(|player| {
            let drops: i64 = player
                .handle()
                .get_property("frame-drop-count")
                .unwrap_or(-1);
            let decoder_drops: i64 = player
                .handle()
                .get_property("decoder-frame-drop-count")
                .unwrap_or(-1);
            let mistimed: i64 = player
                .handle()
                .get_property("mistimed-frame-count")
                .unwrap_or(-1);
            let vf_fps: f64 = player
                .handle()
                .get_property("estimated-vf-fps")
                .unwrap_or(0.0);
            log::info!(
                "stats: pos {:.1} s, drops {drops} (decoder {decoder_drops}, mistimed {mistimed}), vf-fps {vf_fps:.2}, hwdec {}, ui-fps {ui_fps:.1}, render-frames {render_frames}, paint-ms {paint_millis}",
                self.state.position,
                self.state.hwdec.as_deref().unwrap_or("unknown")
            );
        });
    }

    fn apply_settings_live(&mut self, before: &Settings, ctx: &egui::Context) {
        let after = self.settings.clone();
        if after.interface.scale != before.interface.scale {
            ctx.set_zoom_factor(after.interface.scale as f32);
        }
        if after.interface.theme != before.interface.theme
            || after.interface.appearance != before.interface.appearance
            || after.interface.custom_accent != before.interface.custom_accent
            || after.interface.layout != before.interface.layout
        {
            theme::set_theme(
                after.interface.theme,
                after.interface.appearance,
                after.interface.custom_accent.as_deref(),
            );
            theme::set_layout(after.interface.layout);
            theme::apply(ctx);
        }
        self.state.volume_max = after.audio.volume_limit.max();
        if self.settings.audio.volume > self.state.volume_max {
            // The limit was lowered under the current level.
            self.settings.audio.volume = self.state.volume_max;
            self.settings_debounce.mark(Instant::now());
        }
        self.state.subtitle_style = after.subtitles.style();
        if let Some(session) = &self.session {
            session.with_player(|player| {
                if after.audio.volume != before.audio.volume
                    || after.audio.volume_limit != before.audio.volume_limit
                    || after.audio.mute != before.audio.mute
                {
                    let _ = player
                        .handle_mut()
                        .set_property("volume-max", after.audio.volume_limit.max());
                    player.set_volume(after.audio.volume, after.audio.volume_limit);
                    let _ = player.handle_mut().set_property("mute", after.audio.mute);
                }
                if after.video.hwdec != before.video.hwdec {
                    let _ = player
                        .handle_mut()
                        .set_property("hwdec", hwdec_value(after.video.hwdec));
                }
                if after.playback.keep_open != before.playback.keep_open {
                    let _ = player
                        .handle_mut()
                        .set_property("keep-open", after.playback.keep_open);
                }
                if after.playback.audio_language != before.playback.audio_language
                    || after.playback.subtitle_language != before.playback.subtitle_language
                {
                    player.set_languages(
                        &after.playback.audio_language,
                        &after.playback.subtitle_language,
                    );
                }
                if after.subtitles != before.subtitles {
                    player.apply_subtitle_settings(&after.subtitles);
                }
                if after.audio.eq_enabled != before.audio.eq_enabled
                    || after.audio.eq_bands != before.audio.eq_bands
                    || after.audio.normalizer != before.audio.normalizer
                    || after.audio.normalize_downmix != before.audio.normalize_downmix
                {
                    player.apply_audio_filters(&after.audio);
                }
            });
            if after.video.deband != before.video.deband
                || after.video.deband_strength != before.video.deband_strength
                || after.video.deinterlace != before.video.deinterlace
                || after.video.sharpen != before.video.sharpen
            {
                if let Some(Err(error)) =
                    session.with_player(|player| player.apply_video_filters(&after.video))
                {
                    self.state.set_notice(format!("Video filters: {error}"));
                }
            }
            if after.video.shader_preset != before.video.shader_preset {
                if let Some(Err(error)) =
                    session.with_player(|player| player.apply_video_shaders(&after.video))
                {
                    self.state.set_notice(format!("Shaders: {error}"));
                }
            }
            if after.audio.device != before.audio.device {
                match session.with_player(|player| player.set_audio_device(&after.audio.device)) {
                    Some(Ok(effective)) => self.state.audio_device = effective,
                    Some(Err(message)) => {
                        self.state.audio_device = "auto".to_string();
                        self.settings.audio.device = "auto".to_string();
                        self.settings_debounce.mark(Instant::now());
                        self.state.set_notice(message);
                    }
                    None => {}
                }
            }
        }
        if after.history.recent_limit != before.history.recent_limit {
            self.session_store
                .recent
                .truncate(after.history.recent_limit);
            self.session_debounce.mark(Instant::now());
        }
        if after.updates.auto_check
            && !before.updates.auto_check
            && !self.update_state.status.busy()
        {
            self.start_update_check(ctx);
        }
    }

    fn apply_shortcut_edit(&mut self, edit: ShortcutEdit) {
        match edit {
            ShortcutEdit::Set(action, chords) => {
                if let Some((chord, other)) = chords.iter().find_map(|chord| {
                    self.keymap
                        .conflict(*chord, action)
                        .map(|other| (*chord, other))
                }) {
                    self.shortcuts
                        .reject(format!("{chord} is already used by {}.", other.label()));
                    return;
                }
                self.keymap = self.keymap.with_binding(action, chords);
            }
            ShortcutEdit::Clear(action) => {
                self.keymap = self.keymap.with_binding(action, Vec::new());
            }
            ShortcutEdit::Reset(action) => {
                self.keymap = self.keymap.with_defaults(action);
            }
            ShortcutEdit::ResetAll => {
                self.keymap = Keymap::defaults();
            }
        }
        self.shortcuts.accept();
        self.settings.shortcuts.bindings = self.keymap.to_settings();
        self.settings_debounce.mark(Instant::now());
    }

    fn refresh_media_info(&mut self) {
        let renderer = self.gl_info.clone();
        if let Some(session) = &self.session {
            let state = &mut self.state;
            session.with_player(|player| {
                let mut info = player.media_info(state);
                info.playback.push(("Renderer".to_string(), renderer));
                state.media_info = info;
            });
        }
    }

    fn apply_instance(&mut self, ctx: &egui::Context) {
        let mut requests = Vec::new();
        if let Some(server) = &self.instance {
            while let Some(request) = server.try_recv() {
                requests.push(request);
            }
        }
        for request in requests {
            match request {
                instance::Request::Open(paths) => {
                    if !paths.is_empty() {
                        self.open_files(paths);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            }
        }
    }

    fn apply_mpris(&mut self, ctx: &egui::Context) {
        let mut requests = Vec::new();
        if let Some(service) = &self.mpris {
            while let Some(request) = service.try_recv() {
                requests.push(request);
            }
        }
        for request in requests {
            match request {
                mpris::Request::Play => {
                    if !self.state.playing {
                        self.queue.push(Command::TogglePlay);
                    }
                }
                mpris::Request::Pause => {
                    if self.state.playing {
                        self.queue.push(Command::TogglePlay);
                    }
                }
                mpris::Request::PlayPause => self.queue.push(Command::TogglePlay),
                mpris::Request::Stop => self.queue.push(Command::Stop),
                mpris::Request::Next => {
                    self.queue.push(Command::Next);
                }
                mpris::Request::Previous => {
                    self.queue.push(Command::Previous);
                }
                mpris::Request::SeekBy(offset) => {
                    if offset.is_finite() {
                        self.queue.push(Command::SeekBy(offset));
                    }
                }
                mpris::Request::SetPosition(seconds) => {
                    if seconds.is_finite() {
                        self.queue.push(Command::Seek(seconds.max(0.0)));
                    }
                }
                mpris::Request::SetVolume(fraction) => {
                    // A NaN from a D-Bus client must not become max volume.
                    if fraction.is_finite() {
                        let limit = self.settings.audio.volume_limit.max();
                        self.queue
                            .push(Command::Volume(fraction.clamp(0.0, 1.0) * limit));
                    }
                }
                mpris::Request::SetLoop(mode) => self.queue.push(Command::Loop(mode)),
                mpris::Request::SetRate(rate) => {
                    if rate.is_finite() {
                        self.queue.push(Command::Speed(rate));
                    }
                }
                mpris::Request::SetShuffle(on) => self.queue.push(Command::Shuffle(on)),
                mpris::Request::Raise => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                mpris::Request::Quit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn publish_mpris(&mut self) {
        if self.mpris.is_none() {
            return;
        }
        let path = self.state.path.clone();
        if self.mpris_cache.path != path {
            self.mpris_cache.url = path.as_deref().map(mpris::file_url);
            self.mpris_cache.path = path.clone();
        }
        let title_key = (path.clone(), self.state.track_title.clone());
        if self.mpris_cache.title_key.as_ref() != Some(&title_key) {
            self.mpris_cache.title = if self.state.track_title.is_empty() {
                path.as_deref()
                    .and_then(Path::file_stem)
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
                    .to_string()
            } else {
                self.state.track_title.clone()
            };
            self.mpris_cache.title_key = Some(title_key);
        }
        let art_path = (view_for_state(&self.state) == View::AudioOnly)
            .then(|| self.media.art_file().map(Path::to_path_buf))
            .flatten();
        if self.mpris_cache.art_path != art_path {
            self.mpris_cache.art_url = art_path.as_deref().map(mpris::file_url);
            self.mpris_cache.art_path = art_path;
        }
        let limit = self.settings.audio.volume_limit.max();
        let volume = finite_or_zero(self.settings.audio.volume / limit).clamp(0.0, 1.0);
        let index = self.playlist.index();
        let snapshot = mpris::Snapshot {
            playing: self.state.playing,
            // An error screen is not paused media.
            has_media: path.is_some() && matches!(self.state.phase, Phase::Ready | Phase::Ended),
            position: finite_or_zero(self.state.position).max(0.0),
            duration: finite_or_zero(self.state.duration).max(0.0),
            volume,
            loop_status: self.loop_mode,
            shuffle: self.state.shuffle,
            title: self.mpris_cache.title.clone(),
            artist: self.state.track_artist.clone(),
            album: self.state.track_album.clone(),
            art_url: self.mpris_cache.art_url.clone(),
            url: self.mpris_cache.url.clone(),
            // Unique per load, so a stale SetPosition cannot seek a
            // different file that reused the playlist index.
            track_id: mpris::track_id(self.track_generation as usize),
            index,
            count: self.playlist.len(),
        };
        if let Some(service) = &self.mpris {
            service.publish(snapshot);
        }
    }

    /// `{stem} {hh-mm-ss}.{ext}` in the configured folder, never overwriting a shot.
    fn screenshot_target(&self) -> Result<PathBuf, String> {
        let media = self
            .state
            .path
            .as_deref()
            .ok_or_else(|| "Open a video first.".to_string())?;
        let directory = if self.settings.screenshots.directory.as_os_str().is_empty() {
            cerium::screenshot::default_directory()
        } else {
            self.settings.screenshots.directory.clone()
        };
        cerium::screenshot::target(
            media,
            self.state.position,
            &directory,
            self.settings.screenshots.format,
        )
    }

    /// Run a native file dialog off the UI thread; the result arrives in
    /// `poll_dialog_events` and wakes the UI when it lands.
    fn spawn_dialog<F>(&mut self, ctx: &egui::Context, dialog: F)
    where
        F: FnOnce() -> DialogEvent + Send + 'static,
    {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let tx = self.dialog_tx.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("cerium-file-dialog".to_string())
            .spawn(move || {
                let event = dialog();
                let _ = tx.send(event);
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            self.dialog_open = false;
            self.state
                .set_notice(format!("Could not open the file dialog: {error}"));
        }
    }

    fn poll_dialog_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.dialog_rx.try_recv() {
            self.dialog_open = false;
            match event {
                DialogEvent::OpenFiles(Some(files)) if !files.is_empty() => {
                    self.open_files(files);
                }
                DialogEvent::OpenFiles(_) => {}
                DialogEvent::ExternalAudio(Some(path)) => self.add_external_audio(&path),
                DialogEvent::ExternalAudio(None) => {}
                DialogEvent::ExportPlaylist(Some(path), entries) => {
                    self.export_playlist(&path, &entries);
                }
                DialogEvent::ExportPlaylist(None, _) => {}
                DialogEvent::ExportSettings(Some(path)) => self.export_settings(&path),
                DialogEvent::ExportSettings(None) => {}
                DialogEvent::ImportSettings(Some(path)) => self.import_settings(&path, ctx),
                DialogEvent::ImportSettings(None) => {}
            }
        }
    }

    fn add_external_audio(&mut self, path: &Path) {
        let Some(session) = self.session.clone() else {
            return;
        };
        match session.with_player(|player| player.add_external_audio(path)) {
            Some(Ok(())) => {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("audio");
                self.state.set_notice(format!("External audio: {name}"));
                self.session_store.set_last_dir(path);
                self.session_debounce.mark(Instant::now());
            }
            Some(Err(message)) => {
                self.state
                    .set_notice(format!("External audio failed: {message}"));
            }
            None => {}
        }
    }

    fn export_playlist(&mut self, path: &Path, entries: &[PathBuf]) {
        let path = if path.extension().is_none() {
            path.with_extension("m3u")
        } else {
            path.to_path_buf()
        };
        match cerium::playlist::write_m3u(&path, entries) {
            Ok(()) => {
                self.state
                    .set_notice(format!("Playlist saved to {}", path.display()));
                self.session_store.set_last_dir(&path);
                self.session_debounce.mark(Instant::now());
            }
            Err(error) => {
                self.state
                    .set_notice(format!("Could not save the playlist: {error}"));
            }
        }
    }

    fn export_settings(&mut self, path: &Path) {
        let path = if path.extension().is_none() {
            path.with_extension("json")
        } else {
            path.to_path_buf()
        };
        let result = cerium::settings::transfer::export_json(&self.settings).and_then(|text| {
            std::fs::write(&path, text)
                .map_err(|error| format!("Could not write {}: {error}", path.display()))
        });
        match result {
            Ok(()) => {
                self.state
                    .set_notice(format!("Settings saved to {}", path.display()));
                self.session_store.set_last_dir(&path);
                self.session_debounce.mark(Instant::now());
            }
            Err(message) => self.state.set_notice(message),
        }
    }

    fn import_settings(&mut self, path: &Path, ctx: &egui::Context) {
        use std::io::Read;
        let read = std::fs::File::open(path).and_then(|file| {
            let mut text = String::new();
            file.take(cerium::settings::transfer::IMPORT_MAX_BYTES as u64 + 1)
                .read_to_string(&mut text)?;
            Ok(text)
        });
        let imported = read
            .map_err(|error| format!("Could not read {}: {error}", path.display()))
            .and_then(|text| cerium::settings::transfer::import_json(&text));
        match imported {
            Ok(mut settings) => {
                let before = self.settings.clone();
                let (keymap, warnings) = Keymap::from_settings(&settings.shortcuts.bindings);
                for warning in &warnings {
                    log::warn!("settings import: {warning}");
                }
                settings.shortcuts.bindings = keymap.to_settings();
                self.keymap = keymap;
                self.settings = settings;
                self.apply_settings_live(&before, ctx);
                self.settings_debounce.mark(Instant::now());
                ctx.request_repaint_after(Duration::from_millis(350));
                self.state.set_notice("Settings imported.".to_string());
            }
            Err(message) => {
                self.state
                    .set_notice(format!("Settings import failed: {message}"));
            }
        }
    }

    fn add_bookmark(&mut self, note: &str) {
        use cerium::bookmarks::BookmarkAddOutcome;
        let Some(path) = self.state.path.clone() else {
            self.state
                .set_notice("Open a file before adding a bookmark.".to_string());
            return;
        };
        if !self.state.position.is_finite() {
            return;
        }
        match self
            .session_store
            .add_bookmark(&path, self.state.position, note)
        {
            BookmarkAddOutcome::Added(_) => {
                self.state.set_notice("Bookmark added.".to_string());
            }
            BookmarkAddOutcome::Updated(_) => {
                self.state.set_notice("Bookmark updated.".to_string());
            }
            BookmarkAddOutcome::Rejected => {
                self.state
                    .set_notice("Bookmark limit reached for this file.".to_string());
                return;
            }
        }
        self.bookmark_note.clear();
        self.refresh_bookmark_positions();
        self.session_debounce.mark(Instant::now());
    }

    fn refresh_bookmark_positions(&mut self) {
        self.bookmark_path = self.state.path.clone();
        self.state.bookmark_positions = match &self.state.path {
            Some(path) => self
                .session_store
                .bookmarks_for(path)
                .iter()
                .map(|bookmark| bookmark.position)
                .collect(),
            None => Vec::new(),
        };
    }

    fn apply_commands(&mut self, ctx: &egui::Context) {
        self.apply_mpris(ctx);
        for command in self.queue.drain() {
            match &command {
                Command::MediaInfo => {
                    self.media_open = !self.media_open;
                    if self.media_open {
                        self.refresh_media_info();
                    }
                    continue;
                }
                Command::Shortcuts => {
                    self.shortcuts.toggle();
                    continue;
                }
                Command::Settings => {
                    self.settings_editor.toggle();
                    continue;
                }
                Command::InstallUpdate => {
                    self.start_update_install(ctx);
                    continue;
                }
                Command::About => {
                    self.about_text = self.diagnostics(ctx);
                    self.about_open = true;
                    continue;
                }
                Command::OpenConfig => {
                    let dir = store::settings_path()
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| PathBuf::from("."));
                    if let Err(error) = std::fs::create_dir_all(&dir) {
                        self.state.notice =
                            Some(format!("Could not open the config folder: {error}"));
                    } else if let Err(error) = open_directory(&dir) {
                        self.state.notice =
                            Some(format!("Could not open the config folder: {error}"));
                    }
                    continue;
                }
                Command::SetDefaultPlayer => {
                    self.confirm_default = true;
                    continue;
                }
                Command::ApplyDefaultPlayer => {
                    match cerium::defaults::set_default_player() {
                        Ok(0) => {
                            self.state.set_notice(
                                "Choose Cerium for your file types in Windows Settings."
                                    .to_string(),
                            );
                        }
                        Ok(count) => {
                            self.state.set_notice(format!(
                                "Cerium is now the default player for {count} file types."
                            ));
                        }
                        Err(message) => self.state.set_notice(message),
                    }
                    continue;
                }
                Command::Bookmarks => {
                    self.bookmarks_open = true;
                    continue;
                }
                Command::BookmarkAdd(note) => {
                    self.add_bookmark(note);
                    continue;
                }
                Command::BookmarkJump(index) => {
                    if let Some(path) = self.state.path.clone() {
                        if let Some(bookmark) =
                            self.session_store.bookmarks_for(&path).get(*index).cloned()
                        {
                            self.queue.push(Command::Seek(bookmark.position));
                            ctx.request_repaint();
                        }
                    }
                    continue;
                }
                Command::BookmarkDelete(index) => {
                    if let Some(path) = self.state.path.clone() {
                        if self.session_store.remove_bookmark(&path, *index).is_some() {
                            self.refresh_bookmark_positions();
                            self.session_debounce.mark(Instant::now());
                            self.state.set_notice("Bookmark deleted.".to_string());
                        }
                    }
                    continue;
                }
                Command::Profiles => {
                    self.profiles_open = true;
                    continue;
                }
                Command::SaveProfile(name) => {
                    let name = name.trim().to_string();
                    if name.chars().count() > PROFILE_NAME_MAX {
                        // Keep the typed name so it can be shortened instead
                        // of silently truncating on the next launch.
                        self.state.set_notice(format!(
                            "Profile names are at most {PROFILE_NAME_MAX} characters."
                        ));
                    } else if !name.is_empty() {
                        let profile = PlaybackProfile {
                            name: name.clone(),
                            speed: sanitize_speed(self.state.speed),
                            loop_mode: self.state.loop_mode,
                            shuffle: self.state.shuffle,
                            subtitle_scale: self.settings.subtitles.scale,
                            subtitle_position: self.settings.subtitles.position,
                            subtitle_background_opacity: self.settings.subtitles.background_opacity,
                            subtitle_font: self.settings.subtitles.font.clone(),
                            subtitle_border_size: self.settings.subtitles.border_size,
                            subtitle_shadow_offset: self.settings.subtitles.shadow_offset,
                            subtitle_margin_x: self.settings.subtitles.margin_x,
                            subtitle_margin_y: self.settings.subtitles.margin_y,
                            subtitle_ass_override: self.settings.subtitles.ass_override,
                            picture: self.state.picture,
                        };
                        let mut saved = true;
                        if let Some(existing) = self
                            .settings
                            .profiles
                            .iter_mut()
                            .find(|existing| existing.name.eq_ignore_ascii_case(&name))
                        {
                            *existing = profile;
                            self.state.set_notice(format!("Updated profile “{name}”."));
                        } else if self.settings.profiles.len() >= PROFILE_LIMIT {
                            saved = false;
                            self.state.set_notice(format!(
                                "Profile limit reached ({PROFILE_LIMIT}); delete one first."
                            ));
                        } else {
                            self.settings.profiles.push(profile);
                            self.state.set_notice(format!("Saved profile “{name}”."));
                        }
                        if saved {
                            self.profile_name.clear();
                            self.save_settings_now();
                        }
                    }
                    continue;
                }
                Command::ApplyProfile(index) => {
                    let Some(profile) = self.settings.profiles.get(*index).cloned() else {
                        continue;
                    };
                    self.state.speed = sanitize_speed(profile.speed);
                    self.loop_mode = profile.loop_mode;
                    self.state.loop_mode = profile.loop_mode;
                    self.state.shuffle = profile.shuffle;
                    self.reset_shuffle_cycle();
                    self.state.picture = profile.picture.clamped();
                    self.settings.subtitles.scale = profile.subtitle_scale.clamp(0.5, 2.0);
                    self.settings.subtitles.position = profile.subtitle_position.clamp(0, 100);
                    self.settings.subtitles.background_opacity =
                        profile.subtitle_background_opacity.clamp(0, 100);
                    self.settings.subtitles.font = profile.subtitle_font.clone();
                    self.settings.subtitles.border_size = profile.subtitle_border_size;
                    self.settings.subtitles.shadow_offset = profile.subtitle_shadow_offset;
                    self.settings.subtitles.margin_x = profile.subtitle_margin_x;
                    self.settings.subtitles.margin_y = profile.subtitle_margin_y;
                    self.settings.subtitles.ass_override = profile.subtitle_ass_override;
                    self.state.subtitle_style = self.settings.subtitles.style();
                    self.save_settings_now();
                    let subtitles = self.settings.subtitles.clone();
                    if let Some(session) = &self.session {
                        let state = &self.state;
                        session.with_player(|player| {
                            player.set_speed(state.speed);
                            player.set_loop(mpv_loop_mode(state.loop_mode));
                            player.apply_subtitle_settings(&subtitles);
                            player.apply_picture(state.picture);
                        });
                    }
                    self.state
                        .set_notice(format!("Applied profile “{}”.", profile.name));
                    self.profiles_open = false;
                    continue;
                }
                Command::DeleteProfile(index) => {
                    if *index < self.settings.profiles.len() {
                        let removed = self.settings.profiles.remove(*index);
                        self.save_settings_now();
                        self.state
                            .set_notice(format!("Deleted profile “{}”.", removed.name));
                    }
                    continue;
                }
                Command::CopyDetails => {
                    let text = self.diagnostics(ctx);
                    log::debug!("diagnostics copied ({} bytes)", text.len());
                    ctx.copy_text(text);
                    continue;
                }
                Command::Minimize => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    continue;
                }
                Command::Close => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    continue;
                }
                Command::Maximize => {
                    let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    continue;
                }
                Command::Pin => {
                    self.pinned = !self.pinned;
                    let level = if self.pinned {
                        egui::viewport::WindowLevel::AlwaysOnTop
                    } else {
                        egui::viewport::WindowLevel::Normal
                    };
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                    continue;
                }
                Command::OpenFile => {
                    let dir = self.session_store.last_dir.clone();
                    self.spawn_dialog(ctx, move || {
                        DialogEvent::OpenFiles(pick_media_files(dir.as_deref()))
                    });
                    continue;
                }
                Command::Retry => {
                    if let Some(path) = self.state.path.clone() {
                        self.open_files(vec![path]);
                    }
                    continue;
                }
                Command::OpenRecent(index) => {
                    let index = *index;
                    let Some(recent) = self.session_store.recent.get(index).cloned() else {
                        continue;
                    };
                    let path = PathBuf::from(&recent.path);
                    if path.is_file() {
                        self.open_files(vec![path]);
                    } else {
                        let name = Path::new(&recent.path)
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("That file");
                        self.session_store.recent.remove(index);
                        self.state.notice =
                            Some(format!("{} is no longer there.", display_text(name)));
                        self.session_debounce.mark(Instant::now());
                    }
                    continue;
                }
                Command::ClearHistory => {
                    self.session_store.clear_history();
                    self.session_debounce.mark(Instant::now());
                    continue;
                }
                _ => {}
            }
            let Some(session) = &self.session else {
                continue;
            };
            match command {
                Command::TogglePlay => {
                    if self.state.phase == Phase::Empty {
                        if let Some(path) = self.playlist.current().map(PathBuf::from) {
                            let resume = self.resume_target(&path);
                            self.load_path(&path, resume, false);
                        }
                    } else if self.state.phase == Phase::Ended {
                        // keep-open=no unloads the file at EOF; reload it from the start.
                        if let Some(path) = self.state.path.clone() {
                            self.load_path(&path, None, false);
                        }
                    } else {
                        session.with_player(|player| player.toggle_pause());
                    }
                }
                Command::Stop => {
                    self.pending_seek = None;
                    session.with_player(|player| player.stop_playback(&mut self.state));
                }
                Command::Seek(seconds) => self.seek_to(seconds),
                Command::SeekBy(delta) => self.seek_by(delta),
                Command::Speed(speed) => {
                    let speed = sanitize_speed(speed);
                    self.state.speed = speed;
                    session.with_player(|player| player.set_speed(speed));
                }
                Command::SpeedStep(delta) => {
                    let speed = sanitize_speed(speed_step(self.state.speed, delta));
                    self.state.speed = speed;
                    session.with_player(|player| player.set_speed(speed));
                }
                Command::SpeedToggle => {
                    let speed = sanitize_speed(toggle_speed(
                        self.state.speed,
                        self.settings.playback.custom_speed,
                    ));
                    self.state.speed = speed;
                    session.with_player(|player| player.set_speed(speed));
                }
                Command::CustomSpeed(speed) => {
                    let speed = sanitize_speed(speed);
                    self.state.speed = speed;
                    // Normal speed is a toggle destination, not a new target.
                    if (speed - 1.0).abs() >= 0.001 {
                        self.settings.playback.custom_speed = speed;
                        self.settings_debounce.mark(Instant::now());
                    }
                    session.with_player(|player| player.set_speed(speed));
                }
                Command::Loop(mode) => {
                    self.loop_mode = mode;
                    self.state.loop_mode = mode;
                    session.with_player(|player| player.set_loop(mpv_loop_mode(mode)));
                }
                Command::LoopNext => {
                    let mode = self.loop_mode.next();
                    self.loop_mode = mode;
                    self.state.loop_mode = mode;
                    session.with_player(|player| player.set_loop(mpv_loop_mode(mode)));
                }
                Command::Shuffle(on) => {
                    self.state.shuffle = on;
                    self.reset_shuffle_cycle();
                }
                Command::ShuffleToggle => {
                    self.state.shuffle = !self.state.shuffle;
                    self.reset_shuffle_cycle();
                }
                Command::MovePlaylist(delta) => {
                    if self.playlist.move_selected(delta) {
                        self.sync_playlist();
                        let direction = if delta < 0 { "up" } else { "down" };
                        self.state
                            .set_notice(format!("Playlist item moved {direction}."));
                    }
                }
                Command::MovePlaylistTo(from, to) => {
                    if self.playlist.move_entry(from, to) {
                        self.sync_playlist();
                    }
                }
                Command::Rotate => {
                    self.state.rotation = (self.state.rotation + 90) % 360;
                    let rotation = self.state.rotation;
                    session.with_player(|player| player.set_rotation(rotation));
                }
                Command::FlipH => {
                    self.state.flip_h = !self.state.flip_h;
                    let (horizontal, vertical) = (self.state.flip_h, self.state.flip_v);
                    session.with_player(|player| player.set_flip(horizontal, vertical));
                }
                Command::FlipV => {
                    self.state.flip_v = !self.state.flip_v;
                    let (horizontal, vertical) = (self.state.flip_h, self.state.flip_v);
                    session.with_player(|player| player.set_flip(horizontal, vertical));
                }
                Command::Aspect(aspect) => {
                    self.state.aspect = aspect;
                    session.with_player(|player| player.set_aspect(aspect));
                }
                Command::Crop(crop) => match session.with_player(|player| player.set_crop(crop)) {
                    Some(Ok(())) => self.state.crop = crop,
                    Some(Err(message)) => self.state.set_notice(message),
                    None => {}
                },
                Command::PicturePanel => {
                    if !self.state.has_video {
                        self.state
                            .set_notice("Picture controls need a video.".to_string());
                    } else {
                        self.picture_open = !self.picture_open;
                        if self.picture_open {
                            let picture = self.state.picture;
                            session.with_player(|player| player.apply_picture(picture));
                        }
                    }
                }
                Command::ApplyPicture(picture) => {
                    self.state.picture = picture.clamped();
                    let picture = self.state.picture;
                    session.with_player(|player| player.apply_picture(picture));
                }
                Command::NudgeAudioDelay(delta) => self.nudge_delay(true, delta),
                Command::NudgeSubtitleDelay(delta) => self.nudge_delay(false, delta),
                Command::ResetAudioDelay => {
                    let current = self.state.audio_delay;
                    self.nudge_delay(true, -current);
                }
                Command::ResetSubtitleDelay => {
                    let current = self.state.sub_delay;
                    self.nudge_delay(false, -current);
                }
                Command::LoopABStart => {
                    let position = self.state.position.max(0.0);
                    self.state.loop_a = Some(position);
                    if self.state.loop_b.is_some_and(|b| b <= position + 0.05) {
                        self.state.loop_b = None;
                    }
                    session.with_player(|player| {
                        player.set_ab_loop(self.state.loop_a, self.state.loop_b)
                    });
                }
                Command::LoopABEnd => {
                    let position = self.state.position.max(0.0);
                    let mut started = false;
                    match self.state.loop_a {
                        Some(a) if position > a + 0.05 => {
                            self.state.loop_b = Some(position);
                            started = true;
                        }
                        Some(_) => {
                            self.state
                                .set_notice("A–B loop: B must come after A.".to_string());
                        }
                        None => {
                            self.state.set_notice("A–B loop: set A first.".to_string());
                        }
                    }
                    let a = self.state.loop_a;
                    session.with_player(|player| {
                        player.set_ab_loop(a, self.state.loop_b);
                        // mpv picks up new A–B points only after a seek; jump to A to start.
                        if started {
                            if let Some(a) = a {
                                player.seek_to(a);
                            }
                        }
                    });
                }
                Command::LoopABClear => {
                    self.state.loop_a = None;
                    self.state.loop_b = None;
                    session.with_player(|player| player.set_ab_loop(None, None));
                }
                Command::FrameStep(forward) => {
                    session.with_player(|player| player.frame_step(forward));
                }
                Command::Chapter(delta) => {
                    session.with_player(|player| player.seek_chapter(delta));
                }
                Command::VolumeBy(delta) => {
                    if delta.is_finite() {
                        // Resolve against the persisted level, which updates
                        // synchronously, so rapid presses accumulate.
                        let target = self.settings.audio.volume + delta;
                        let limit = self.settings.audio.volume_limit;
                        let volume = limit.clamp(target);
                        let was_muted = self.settings.audio.mute;
                        let was_volume = self.settings.audio.volume;
                        self.settings.audio.volume = volume;
                        if volume > 0.0 {
                            self.settings.audio.mute = false;
                        }
                        if volume != was_volume || self.settings.audio.mute != was_muted {
                            self.settings_debounce.mark(Instant::now());
                        }
                        session.with_player(|player| player.set_volume(volume, limit));
                    }
                }
                Command::Volume(volume) => {
                    if !volume.is_finite() {
                        continue;
                    }
                    let limit = self.settings.audio.volume_limit;
                    let volume = limit.clamp(volume);
                    let was_muted = self.settings.audio.mute;
                    let was_volume = self.settings.audio.volume;
                    self.settings.audio.volume = volume;
                    if volume > 0.0 {
                        // Raising the level is an explicit unmute; persist it.
                        self.settings.audio.mute = false;
                    }
                    if volume != was_volume || self.settings.audio.mute != was_muted {
                        self.settings_debounce.mark(Instant::now());
                    }
                    session.with_player(|player| player.set_volume(volume, limit));
                }
                Command::Remove(index) => {
                    if index >= self.playlist.len() {
                        continue;
                    }
                    if index == self.playlist.index() {
                        match self.playlist.remove_selected(index) {
                            Some(path) => {
                                self.last_recent = None;
                                let resume = self.resume_target(&path);
                                self.load_path(&path, resume, true);
                            }
                            None => {
                                self.resume_at = None;
                                self.advanced = false;
                                self.was_ended = false;
                                self.pending_seek = None;
                                self.last_recent = None;
                                self.last_playing = false;
                                session.with_player(|player| player.stop(&mut self.state));
                                self.sync_playlist();
                            }
                        }
                    } else {
                        self.playlist.remove(index);
                        self.sync_playlist();
                    }
                }
                Command::Mute => {
                    self.settings.audio.mute = !self.settings.audio.mute;
                    self.settings_debounce.mark(Instant::now());
                    session.with_player(|player| player.toggle_mute());
                }
                Command::Fullscreen => {
                    self.fullscreen = !self.fullscreen;
                }
                Command::Track(kind, id) => {
                    session.with_player(|player| player.set_track(&kind, id));
                }
                Command::ExternalAudio => {
                    let dir = self.session_store.last_dir.clone();
                    self.spawn_dialog(ctx, move || {
                        DialogEvent::ExternalAudio(pick_audio_file(dir.as_deref()))
                    });
                }
                Command::AudioDevice(device) => {
                    match session.with_player(|player| player.set_audio_device(&device)) {
                        Some(Ok(effective)) => {
                            self.state.audio_device = effective;
                            if self.settings.audio.device != device {
                                self.settings.audio.device = device;
                                self.settings_debounce.mark(Instant::now());
                            }
                        }
                        Some(Err(message)) => {
                            self.state.audio_device = "auto".to_string();
                            self.settings.audio.device = "auto".to_string();
                            self.settings_debounce.mark(Instant::now());
                            self.state.set_notice(message);
                        }
                        None => {}
                    }
                }
                Command::ToggleSubtitles => {
                    session.with_player(|player| player.toggle_subtitles());
                }
                Command::SubtitleStyle(style) => {
                    self.settings.subtitles.set_style(&style);
                    self.state.subtitle_style = self.settings.subtitles.style();
                    self.settings_debounce.mark(Instant::now());
                    let subtitles = self.settings.subtitles.clone();
                    session.with_player(|player| player.apply_subtitle_settings(&subtitles));
                }
                Command::ShaderPreset(preset) => {
                    self.settings.video.shader_preset = preset;
                    self.settings_debounce.mark(Instant::now());
                    let video = self.settings.video.clone();
                    if let Some(Err(error)) =
                        session.with_player(|player| player.apply_video_shaders(&video))
                    {
                        self.state.set_notice(format!("Shaders: {error}"));
                    }
                }
                Command::Screenshot => match self.screenshot_target() {
                    Ok(target) => {
                        let format = self.settings.screenshots.format;
                        match session.with_player(|player| player.screenshot(&target, format)) {
                            Some(Ok(())) => {
                                self.state.notice =
                                    Some(format!("Screenshot saved to {}", target.display()));
                            }
                            Some(Err(error)) => {
                                // target() reserved the name with a
                                // placeholder file; don't leave it behind.
                                let _ = std::fs::remove_file(&target);
                                self.state.set_notice(format!("Screenshot failed: {error}"));
                            }
                            None => {
                                let _ = std::fs::remove_file(&target);
                            }
                        }
                    }
                    Err(message) => self.state.set_notice(message),
                },
                Command::ExportPlaylist => {
                    if self.playlist.is_empty() {
                        self.state
                            .set_notice("Open files before exporting a playlist.");
                    } else {
                        let dir = self.session_store.last_dir.clone();
                        let entries = self.playlist.entries().to_vec();
                        self.spawn_dialog(ctx, move || {
                            let mut dialog = rfd::FileDialog::new()
                                .add_filter("M3U playlist", &["m3u", "m3u8"])
                                .set_file_name("cerium.m3u");
                            if let Some(dir) = dir.as_deref() {
                                dialog = dialog.set_directory(dir);
                            }
                            DialogEvent::ExportPlaylist(dialog.save_file(), entries)
                        });
                    }
                }
                Command::Next => {
                    // Handled inline: re-queueing Select would wait for an
                    // unrelated repaint when paused.
                    let next = if self.state.shuffle {
                        self.playlist.shuffled_index(random_u64())
                    } else {
                        wrapped_next(self.playlist.index(), self.playlist.len(), self.loop_mode)
                    };
                    if let Some(next) = next {
                        self.select_index(next);
                        self.reset_shuffle_cycle();
                    }
                }
                Command::Previous => {
                    let previous = wrapped_previous(
                        self.playlist.index(),
                        self.playlist.len(),
                        self.loop_mode,
                    );
                    match previous {
                        Some(previous) => {
                            self.select_index(previous);
                            self.reset_shuffle_cycle();
                        }
                        None => self.seek_to(0.0),
                    }
                }
                Command::Select(index) => {
                    if self.select_index(index) {
                        self.reset_shuffle_cycle();
                    }
                }
                _ => {}
            }
        }
        if self.settings_debounce.pending() || self.session_debounce.pending() {
            // A paused player paints no more frames; wake once so the save runs.
            ctx.request_repaint_after(Duration::from_millis(350));
        }
        if !self.queue.0.borrow().is_empty() {
            ctx.request_repaint();
        }
    }

    /// Advance at end of file. PLY-02: the trigger is mpv's EOF
    /// (`Phase::Ended`), never a position threshold, so pausing or seeking
    /// near the end cannot skip a track and Loop File is mpv's own loop.
    fn auto_advance(&mut self) {
        if self.state.phase != Phase::Ended {
            self.was_ended = false;
            self.advanced = false;
            return;
        }
        if self.was_ended || self.advanced {
            return;
        }
        self.was_ended = true;
        self.advanced = true;
        if self.session.is_none() || self.playlist.is_empty() {
            return;
        }
        let len = self.playlist.len();
        let index = self.playlist.index();
        if self.state.shuffle {
            // Pick an entry that has not played in this cycle.
            let candidates: Vec<usize> = self
                .playlist
                .entries()
                .iter()
                .enumerate()
                .filter(|(candidate, path)| {
                    *candidate != index && !self.shuffle_played.contains(path)
                })
                .map(|(candidate, _)| candidate)
                .collect();
            let action = end_action(
                self.loop_mode,
                self.settings.playback.autoplay_next,
                true,
                !candidates.is_empty(),
                len,
            );
            match action {
                EndAction::Advance => {
                    let pick = candidates[(random_u64() % candidates.len() as u64) as usize];
                    if let Some(path) = self.playlist.entries().get(pick).cloned() {
                        self.shuffle_played.push(path);
                    }
                    self.select_index(pick);
                }
                EndAction::Wrap => {
                    // New cycle: anything but the just-finished entry, or
                    // the same entry when it is the only one.
                    self.shuffle_played.clear();
                    let next = if len > 1 {
                        self.playlist.shuffled_index(random_u64())
                    } else {
                        Some(index)
                    };
                    if let Some(next) = next {
                        if let Some(path) = self.playlist.entries().get(next).cloned() {
                            self.shuffle_played.push(path);
                        }
                        self.select_index(next);
                    }
                }
                EndAction::Stay => {}
            }
            return;
        }
        let has_next = index + 1 < len;
        match end_action(
            self.loop_mode,
            self.settings.playback.autoplay_next,
            false,
            has_next,
            len,
        ) {
            EndAction::Advance => {
                self.select_index(index + 1);
            }
            EndAction::Wrap => {
                self.select_index(0);
            }
            EndAction::Stay => {}
        }
    }
}

impl eframe::App for CeriumApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Opaque so the compositor never blurs the desktop through the window.
        [0.0, 0.0, 0.0, 1.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        set_reduced_motion(&ctx, self.settings.interface.reduced_motion);
        let settings_open = self.settings_editor.is_open();
        if settings_open != self.settings_was_open {
            self.settings_was_open = settings_open;
            apply_settings_min_size(&ctx, settings_open);
            // The layout skin covers the whole ecosystem except Settings:
            // plain theme values while it is open, skin again after.
            theme::set_plain(settings_open);
            theme::apply(&ctx);
        }

        let mut geometry_just_applied = false;
        if !self.geometry_applied {
            self.geometry_applied = true;
            geometry_just_applied = true;
            if !self.fullscreen && self.settings.window.remember_geometry {
                if let Some(geometry) = self.geometry.clone() {
                    apply_window_geometry(
                        &ctx,
                        geometry.sanitized(),
                        matches!(self.display, DisplayKind::X11(_) | DisplayKind::Win32),
                    );
                }
            }
        }
        // The WM applies the restored geometry asynchronously; capturing on
        // this frame would overwrite it with the initial default rect.
        if !self.fullscreen && !geometry_just_applied {
            let info = ctx.input(|input| {
                let viewport = input.viewport();
                (
                    viewport.outer_rect.map(|rect| (rect.min.x, rect.min.y)),
                    viewport.maximized.unwrap_or(false),
                    viewport.minimized.unwrap_or(false),
                )
            });
            if !info.2 {
                let size = ui.max_rect().size();
                self.geometry = Some(geometry_from((size.x, size.y), info.0, info.1));
            }
        }

        self.frames += 1;
        // The second frame means the first one reached the screen.
        if self.frames == 2 {
            log::info!(
                "startup: first frame after {} ms",
                self.started.elapsed().as_millis()
            );
        }
        if !self.logged_playback && self.state.playing && self.state.position > 0.0 {
            self.logged_playback = true;
            log::info!(
                "playback: first playback after {} ms",
                self.started.elapsed().as_millis()
            );
        }
        if self.gallery {
            gallery::gallery_ui(ui);
            return;
        }
        if !self.auto_update_checked {
            self.auto_update_checked = true;
            if self.settings.updates.auto_check {
                self.start_update_check(&ctx);
            }
        }
        self.poll_update_events(&ctx);

        if self.state.playing && self.last_stats.elapsed() >= Duration::from_secs(10) {
            let elapsed = self.last_stats.elapsed().as_secs_f64();
            let ui_fps = (self.frames - self.last_stats_frames) as f64 / elapsed;
            self.last_stats = Instant::now();
            self.last_stats_frames = self.frames;
            self.log_stats(ui_fps);
        }

        if self.fullscreen != self.sent_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            self.sent_fullscreen = self.fullscreen;
        }

        // Collect first: Context::input holds egui's write lock, and dispatch calls
        // Context methods (popup checks, viewport commands) that take it again.
        let keys: Vec<(egui::Key, Option<egui::Key>, egui::Modifiers)> = ui.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Key {
                        key,
                        physical_key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some((*key, *physical_key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        for (key, physical, modifiers) in keys {
            if self.about_open && key == egui::Key::Escape {
                self.about_open = false;
                continue;
            }
            if self.settings_editor.is_open() {
                if key == egui::Key::Escape {
                    if !self.settings_editor.clear_search() {
                        self.settings_editor.close();
                    }
                } else if key == egui::Key::F && modifiers.command {
                    self.settings_editor.focus_search();
                }
                continue;
            }
            if self.bookmarks_open {
                let bookmarks: Vec<cerium::bookmarks::Bookmark> = match &self.state.path {
                    Some(path) => self.session_store.bookmarks_for(path).to_vec(),
                    None => Vec::new(),
                };
                if let Some(action) = bookmarks_panel(
                    &ctx,
                    &bookmarks,
                    self.state.path.is_some(),
                    &mut self.bookmark_note,
                    &mut self.bookmarks_open,
                ) {
                    match action {
                        BookmarkAction::Add(note) => self.queue.push(Command::BookmarkAdd(note)),
                        BookmarkAction::Jump(index) => {
                            self.queue.push(Command::BookmarkJump(index))
                        }
                        BookmarkAction::Delete(index) => {
                            self.queue.push(Command::BookmarkDelete(index))
                        }
                    }
                    ctx.request_repaint();
                }
            }
            if self.shortcuts.open {
                continue;
            }
            if self.confirm_default {
                if key == egui::Key::Escape {
                    self.confirm_default = false;
                }
                continue;
            }
            if self.profiles_open && !ctx.text_edit_focused() {
                if key == egui::Key::Escape {
                    self.profiles_open = false;
                }
                continue;
            }
            if ctx.text_edit_focused() {
                continue;
            }
            let seek_step = self.settings.playback.seek_step_seconds as f64;
            let fine_step = self.settings.playback.seek_step_fine_seconds as f64;
            let volume_step = self.settings.playback.volume_step as f64;
            let step = self.keymap.action_for_event(key, physical, &modifiers);
            match step {
                Some(Action::TogglePlay) => self.queue.push(Command::TogglePlay),
                Some(Action::NextTrack) => self.queue.push(Command::Next),
                Some(Action::PreviousTrack) => self.queue.push(Command::Previous),
                Some(Action::Stop) => self.queue.push(Command::Stop),
                Some(Action::SeekBack) => self.queue.push(Command::SeekBy(-seek_step)),
                Some(Action::SeekForward) => self.queue.push(Command::SeekBy(seek_step)),
                Some(Action::SeekFineBack) => self.queue.push(Command::SeekBy(-fine_step)),
                Some(Action::SeekFineForward) => self.queue.push(Command::SeekBy(fine_step)),
                Some(Action::SeekStart) => self.queue.push(Command::Seek(0.0)),
                Some(Action::SeekEnd) => {
                    if self.state.duration > 0.0 && self.state.duration.is_finite() {
                        self.queue.push(Command::Seek(self.state.duration));
                    }
                }
                Some(Action::VolumeUp) => self.queue.push(Command::VolumeBy(volume_step)),
                Some(Action::VolumeDown) => self.queue.push(Command::VolumeBy(-volume_step)),
                Some(Action::ToggleMute) => self.queue.push(Command::Mute),
                Some(Action::ToggleFullscreen) => self.queue.push(Command::Fullscreen),
                Some(Action::Loop) => self.queue.push(Command::LoopNext),
                Some(Action::Shuffle) => self.queue.push(Command::ShuffleToggle),
                Some(Action::MovePlaylistUp) => self.queue.push(Command::MovePlaylist(-1)),
                Some(Action::MovePlaylistDown) => self.queue.push(Command::MovePlaylist(1)),
                Some(Action::Rotate) => self.queue.push(Command::Rotate),
                Some(Action::FlipHorizontal) => self.queue.push(Command::FlipH),
                Some(Action::FlipVertical) => self.queue.push(Command::FlipV),
                Some(Action::SubtitleDelayEarlier) => {
                    self.queue.push(Command::NudgeSubtitleDelay(-0.1))
                }
                Some(Action::SubtitleDelayLater) => {
                    self.queue.push(Command::NudgeSubtitleDelay(0.1))
                }
                Some(Action::AudioDelayEarlier) => self.queue.push(Command::NudgeAudioDelay(-0.1)),
                Some(Action::AudioDelayLater) => self.queue.push(Command::NudgeAudioDelay(0.1)),
                Some(Action::LoopABStart) => self.queue.push(Command::LoopABStart),
                Some(Action::LoopABEnd) => self.queue.push(Command::LoopABEnd),
                Some(Action::SpeedUp) => self.queue.push(Command::SpeedStep(1)),
                Some(Action::SpeedDown) => self.queue.push(Command::SpeedStep(-1)),
                Some(Action::SpeedReset) => self.queue.push(Command::Speed(1.0)),
                Some(Action::SpeedToggle) => self.queue.push(Command::SpeedToggle),
                Some(Action::FrameStep) => self.queue.push(Command::FrameStep(true)),
                Some(Action::FrameBack) => self.queue.push(Command::FrameStep(false)),
                Some(Action::ChapterPrev) => {
                    if self.settings.playback.chapter_skip {
                        self.queue.push(Command::Chapter(-1));
                    }
                }
                Some(Action::ChapterNext) => {
                    if self.settings.playback.chapter_skip {
                        self.queue.push(Command::Chapter(1));
                    }
                }
                Some(Action::SubtitlesToggle) => self.queue.push(Command::ToggleSubtitles),
                Some(Action::Screenshot) => self.queue.push(Command::Screenshot),
                Some(Action::BookmarkAdd) => self.queue.push(Command::BookmarkAdd(String::new())),
                Some(Action::Bookmarks) => self.queue.push(Command::Bookmarks),
                Some(Action::MediaInfo) => self.queue.push(Command::MediaInfo),
                Some(Action::Picture) => self.queue.push(Command::PicturePanel),
                Some(Action::Settings) => self.queue.push(Command::Settings),
                Some(Action::CloseWindow) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Some(Action::Back) => {
                    if self.picture_open {
                        self.picture_open = false;
                    } else if self.media_open {
                        self.media_open = false;
                    } else if egui::Popup::is_any_open(&ctx) {
                        egui::Popup::close_all(&ctx);
                    } else if self.fullscreen {
                        self.queue.push(Command::Fullscreen);
                    } else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Some(Action::Quit) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Some(Action::OpenFile) => self.queue.push(Command::OpenFile),
                None => {}
            }
        }

        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut dropped: Vec<PathBuf> = ui.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        #[cfg(unix)]
        if let Some(dnd) = &self.dnd {
            for event in dnd.poll() {
                match event {
                    DndEvent::Dropped {
                        paths,
                        completion_id,
                        actions,
                        ..
                    } => {
                        if let Some(id) = completion_id {
                            // The playlist only reads the files; never report a move.
                            let finished = actions.allow_copy.then_some(DropCompletion::Copy);
                            dnd.complete_drop_with_action(id, finished);
                        }
                        dropped.extend(paths);
                    }
                    DndEvent::DropFailed { reason } => {
                        log::warn!("file drop failed: {reason}");
                    }
                    DndEvent::WorkerUnavailable { reason } => {
                        log::warn!("Wayland file drops stopped: {reason}");
                    }
                    _ => {}
                }
            }
        }
        if !dropped.is_empty() && self.session.is_some() {
            // A stale resume target from a still-loading file must never
            // seek the dropped one.
            self.resume_at = None;
            let session = self.session.clone().expect("checked above");
            let result = session.with_player(|player| {
                handle_dropped_files(dropped, player, &mut self.playlist, &mut self.state)
            });
            match result {
                Some(Ok(())) => {
                    if let Some(path) = self.playlist.current().map(PathBuf::from) {
                        self.session_store.set_last_dir(&path);
                        self.resume_at = self.resume_target(&path);
                    }
                    self.advanced = false;
                    self.was_ended = false;
                    self.pending_seek = None;
                    self.track_generation = self.track_generation.wrapping_add(1);
                    self.reset_shuffle_cycle();
                    self.apply_file_sync();
                    self.sync_playlist();
                }
                Some(Err(error)) => self.state.report_open_error(error),
                None => {}
            }
        }

        if let Some(session) = &self.session {
            session.with_player(|player| {
                player.drain_events(&mut self.state);
                player.sync_state(&mut self.state);
            });
        }
        // mpv reports loop-playlist=no because the app owns playlist
        // looping; do not let that downgrade the chosen mode.
        self.state.loop_mode = self.loop_mode;
        if self.bookmark_path != self.state.path {
            self.refresh_bookmark_positions();
        }
        self.track_session();
        self.inhibitor.set(self.state.playing);
        self.poll_dialog_events(&ctx);
        self.apply_instance(&ctx);
        // User commands first: Stop or a loop change in the same frame as
        // EOF must win over auto-advance.
        self.apply_commands(&ctx);
        self.auto_advance();
        self.publish_mpris();
        self.flush_saves();
        let window_title = self
            .state
            .path
            .as_ref()
            .and_then(|path| path.file_stem())
            .and_then(|name| name.to_str())
            .map(|name| format!("{name} — cerium"))
            .unwrap_or_else(|| "cerium".to_string());
        if window_title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title.clone()));
            self.window_title = window_title;
        }

        if self.settings_editor.is_open() {
            let before = self.settings.clone();
            let response = settings_page(
                ui,
                self.fullscreen,
                &mut self.callbacks,
                &mut self.settings_editor,
                &mut self.settings,
                &self.state,
                &self.update_state,
            );
            self.settings.clamp();
            if self.settings != before {
                self.apply_settings_live(&before, &ctx);
                self.settings_debounce.mark(Instant::now());
                // The settings page is static; without a frame the debounced save never runs.
                ctx.request_repaint_after(Duration::from_millis(350));
            }
            if let Some(delay) = response.subtitle_delay {
                self.nudge_delay(false, delay - self.state.sub_delay);
            }
            if response.open_shortcuts {
                self.shortcuts.toggle();
            }
            if response.check_update {
                self.start_update_check(&ctx);
            }
            if response.install_update {
                self.start_update_install(&ctx);
            }
            if response.export_settings {
                let dir = self.session_store.last_dir.clone();
                self.spawn_dialog(&ctx, move || {
                    let mut dialog = rfd::FileDialog::new()
                        .add_filter("Cerium settings", &["json"])
                        .set_file_name("cerium-settings.json");
                    if let Some(dir) = dir.as_deref() {
                        dialog = dialog.set_directory(dir);
                    }
                    DialogEvent::ExportSettings(dialog.save_file())
                });
            }
            if response.import_settings {
                let dir = self.session_store.last_dir.clone();
                self.spawn_dialog(&ctx, move || {
                    let mut dialog =
                        rfd::FileDialog::new().add_filter("Cerium settings", &["json"]);
                    if let Some(dir) = dir.as_deref() {
                        dialog = dialog.set_directory(dir);
                    }
                    DialogEvent::ImportSettings(dialog.pick_file())
                });
            }
            if response.restart_now {
                self.restart_requested = true;
                self.restart_exe = None;
                self.update_handoff = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else {
            let pin_supported = matches!(self.display, DisplayKind::X11(_) | DisplayKind::Win32);
            let backdrop_before = self.settings.interface.audio_backdrop;
            root_ui(
                ui,
                &self.state,
                &self.playlist,
                self.settings.video.shader_preset,
                self.settings.playback.custom_speed,
                &mut self.callbacks,
                self.session.as_ref(),
                self.fullscreen,
                self.pinned,
                pin_supported,
                &self.session_store.recent,
                &mut self.thumbnails,
                &mut self.media,
                self.settings.interface.reduced_motion,
                &mut self.settings.interface.audio_backdrop,
                self.update_state.installable_version(),
                self.settings.interface.layout,
                self.settings.interface.macos_traffic_lights,
            );
            if self.settings.interface.audio_backdrop != backdrop_before {
                self.settings_debounce.mark(Instant::now());
                ctx.request_repaint_after(Duration::from_millis(350));
            }
        }
        if self.media_open {
            // Keep the panel live across file/track changes.
            let key = (
                self.state.path.clone(),
                self.state.audio_id,
                self.state.subtitle_id,
                self.state.phase,
            );
            if self.media_info_key.as_ref() != Some(&key) {
                self.media_info_key = Some(key);
                self.refresh_media_info();
            }
            media_info_panel(&ctx, &self.state.media_info, &mut self.media_open);
        } else {
            self.media_info_key = None;
        }
        if self.picture_open {
            picture_panel(
                &ctx,
                self.state.picture,
                &mut self.picture_open,
                &mut *self.callbacks.on_picture_change,
            );
        }
        about_panel(
            &ctx,
            &self.about_text,
            &mut self.about_open,
            &mut self.callbacks.on_open_config,
        );
        if default_player_panel(&ctx, &mut self.confirm_default) {
            self.queue.push(Command::ApplyDefaultPlayer);
            // Queued after apply_commands ran; wake a frame to drain it.
            ctx.request_repaint();
        }
        if let Some(action) = profiles_panel(
            &ctx,
            &self.settings.profiles,
            &mut self.profile_name,
            &mut self.profiles_open,
        ) {
            match action {
                ProfileAction::Save => self
                    .queue
                    .push(Command::SaveProfile(self.profile_name.trim().to_string())),
                ProfileAction::Apply(index) => self.queue.push(Command::ApplyProfile(index)),
                ProfileAction::Delete(index) => self.queue.push(Command::DeleteProfile(index)),
            }
            ctx.request_repaint();
        }
        if self.shortcuts.open {
            if let Some(edit) = self.shortcuts.show(&ctx, self.keymap.bindings()) {
                self.apply_shortcut_edit(edit);
            }
        }

        if self.state.phase == Phase::Loading {
            // The load timeout is checked in sync_state; keep ticking even when
            // mpv is stuck probing and sends no wakeup.
            ctx.request_repaint_after(Duration::from_millis(200));
        } else if self.state.playing && !self.settings_editor.is_open() {
            if let Some(interval) = playback_repaint_interval(
                view_for_state(&self.state),
                cerium::ui::chrome_hidden(&ctx),
                self.settings.interface.frame_rate,
            ) {
                if interval.is_zero() {
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(interval);
                }
            }
        }
    }

    fn on_exit(&mut self, gl: Option<&egui_glow::glow::Context>) {
        if self.settings.window.remember_geometry && !self.fullscreen {
            if let Some(geometry) = self.geometry.clone() {
                self.session_store.window = Some(geometry.sanitized());
            }
        }
        if let Err(error) = self.session_store.save(&store::session_path()) {
            log::warn!("could not save session: {error}");
        }
        self.save_settings_guarded();
        if let Some(session) = self.session.take() {
            session.shutdown(gl);
        }
        if self.restart_requested {
            if let Some(server) = self.instance.take() {
                server.release_name();
            }
            // Release the MPRIS bus name before the successor claims it.
            if let Some(service) = self.mpris.take() {
                service.release_name();
            }
            if !self.update_handoff {
                let exe = self
                    .restart_exe
                    .take()
                    .or_else(|| std::env::current_exe().ok());
                match exe {
                    Some(exe) => {
                        let mut command = std::process::Command::new(exe);
                        command.args(&self.restart_args);
                        if let Err(error) = command.spawn() {
                            log::warn!("could not restart cerium: {error}");
                        }
                    }
                    None => log::warn!("could not restart cerium: executable path is unknown"),
                }
            }
        }
    }
}

/// GUI-subsystem release builds have no console; attach to the one that
/// launched us so `--version` and `--help` still print.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: AttachConsole takes no pointers and only affects this process.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn attach_console() {}

fn open_directory(path: &Path) -> std::io::Result<()> {
    let opener = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(path)
        .spawn()
        .map(|_| ())
}

fn main() -> eframe::Result<()> {
    attach_console();
    let started = Instant::now();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args = match Args::parse_os(std::env::args_os()) {
        Ok(Outcome::Run(args)) => args,
        Ok(Outcome::Help) => {
            println!("{USAGE}");
            return Ok(());
        }
        Ok(Outcome::Version) => {
            println!("cerium {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Err(error) => {
            eprintln!("error: {error}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    // Mutate the environment before instance::claim spawns zbus threads:
    // unsetenv racing getenv on other threads is UB on Unix.
    if args.x11 {
        if std::env::var_os("DISPLAY").is_some() {
            std::env::remove_var("WAYLAND_DISPLAY");
            log::info!("--x11: using the X11 backend");
        } else {
            log::warn!("--x11 ignored: DISPLAY is not set");
        }
    }
    let instance = match instance::claim(&args.files) {
        instance::Claim::Primary(server) => Some(server),
        instance::Claim::Forwarded => {
            log::info!("another Cerium window is running; handed the files over");
            return Ok(());
        }
        instance::Claim::Unavailable => None,
    };
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("cerium")
            .with_icon(brand::window_icon().unwrap_or_default())
            .with_decorations(false)
            .with_has_shadow(true)
            .with_resizable(true)
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([WindowGeometry::MIN_WIDTH, WindowGeometry::MIN_HEIGHT]),
        ..Default::default()
    };
    eframe::run_native(
        "cerium",
        options,
        Box::new(move |cc| {
            Ok(Box::new(CeriumApp::new(cc, started, args, instance)) as Box<dyn eframe::App>)
        }),
    )
}

/// Keep the settings page at its designed size while it is open; the player
/// itself may shrink to a music strip.
fn apply_settings_min_size(ctx: &egui::Context, open: bool) {
    use egui::ViewportCommand;
    if open {
        let min = egui::vec2(640.0, 400.0);
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(min));
        if let Some(rect) = ctx.input(|input| input.viewport().inner_rect) {
            let size = egui::vec2(rect.width().max(min.x), rect.height().max(min.y));
            if size.x > rect.width() || size.y > rect.height() {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            }
        }
    } else {
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(egui::vec2(
            WindowGeometry::MIN_WIDTH,
            WindowGeometry::MIN_HEIGHT,
        )));
    }
}

/// The WGL context cannot share D3D11 textures, so Windows uses mpv's copy-back
/// mode: the GPU decodes and frames return to system memory for the GL upload.
/// `Off` stays off everywhere.
fn hwdec_value(hwdec: Hwdec) -> &'static str {
    hwdec_value_for(hwdec, cfg!(windows))
}

fn hwdec_value_for(hwdec: Hwdec, windows: bool) -> &'static str {
    if hwdec == Hwdec::Off {
        "no"
    } else if windows {
        "auto-copy"
    } else {
        hwdec.as_str()
    }
}

fn sanitize_speed(speed: f64) -> f64 {
    if speed.is_finite() {
        speed.clamp(0.25, 4.0)
    } else {
        1.0
    }
}

fn sanitize_delay(delay: f64) -> f64 {
    if delay.is_finite() {
        delay.clamp(-MAX_SYNC_DELAY, MAX_SYNC_DELAY)
    } else {
        0.0
    }
}

fn finite_or_zero(value: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

/// A seek target clamped to the media; `None` for non-finite input.
fn seek_target(seconds: f64, duration: f64) -> Option<f64> {
    if !seconds.is_finite() {
        return None;
    }
    let target = seconds.max(0.0);
    Some(if duration.is_finite() && duration > 0.0 {
        target.min(duration)
    } else {
        target
    })
}

/// What mpv itself should loop. The app playlist is not mpv's playlist
/// (`loadfile replace` keeps one entry), so Playlist looping is owned by
/// `auto_advance` wrapping the queue; telling mpv `loop-playlist=inf` would
/// just loop the single loaded file.
fn mpv_loop_mode(mode: LoopMode) -> LoopMode {
    match mode {
        LoopMode::File => LoopMode::File,
        LoopMode::Off | LoopMode::Playlist => LoopMode::Off,
    }
}

/// Manual next: linear neighbour, wrapping only in Loop Playlist mode.
fn wrapped_next(index: usize, len: usize, mode: LoopMode) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if index + 1 < len {
        Some(index + 1)
    } else if mode == LoopMode::Playlist {
        Some(0)
    } else {
        None
    }
}

/// Manual previous: linear neighbour, wrapping only in Loop Playlist mode.
fn wrapped_previous(index: usize, len: usize, mode: LoopMode) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if index > 0 {
        Some(index - 1)
    } else if mode == LoopMode::Playlist {
        Some(len - 1)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EndAction {
    /// Play the next (or an unplayed shuffled) entry.
    Advance,
    /// Wrap to the start / begin a new shuffle cycle.
    Wrap,
    /// Stay on the ended file.
    Stay,
}

/// Decide what happens at EOF. Loop File never reaches here in practice
/// (mpv loops internally); if it does, staying is the only sane answer.
/// Loop Playlist wraps even when autoplay-next is off, because the loop
/// mode is the explicit choice. Shuffle with loop off terminates once
/// every entry has played (`has_next` = an unplayed entry remains).
fn end_action(
    mode: LoopMode,
    autoplay_next: bool,
    _shuffle: bool,
    has_next: bool,
    len: usize,
) -> EndAction {
    if len == 0 || mode == LoopMode::File {
        return EndAction::Stay;
    }
    if has_next {
        if autoplay_next || mode == LoopMode::Playlist {
            EndAction::Advance
        } else {
            EndAction::Stay
        }
    } else if mode == LoopMode::Playlist {
        // Linear: wrap to the first entry. Shuffle: every entry played,
        // start a new cycle. A single entry reloads either way.
        EndAction::Wrap
    } else {
        EndAction::Stay
    }
}

/// Repaint interval while media plays, or `None` when video frames alone drive
/// the UI. The audio deck never fades out, so repainting it at display rate
/// only redraws the same 100 ms position poll.
fn playback_repaint_interval(
    view: View,
    chrome_hidden: bool,
    frame_rate: FrameRate,
) -> Option<Duration> {
    if view == View::AudioOnly {
        return Some(Duration::from_millis(100));
    }
    if chrome_hidden {
        return None;
    }
    Some(frame_rate.interval())
}

fn apply_window_geometry(ctx: &egui::Context, geometry: WindowGeometry, place: bool) {
    use egui::ViewportCommand;
    if geometry.maximized {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        return;
    }
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(
        geometry.width,
        geometry.height,
    )));
    // Wayland ignores client placement; only the size travels.
    if place {
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(
            geometry.x as f32,
            geometry.y as f32,
        )));
    }
}

/// Shuffle only needs a fresh seed per pick, not a PRNG.
fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "opus", "wav", "m4a", "aac", "ac3", "dts", "mka", "wma", "ape", "wv",
    "aiff", "aif",
];

fn pick_audio_file(dir: Option<&str>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .add_filter("Audio", AUDIO_EXTENSIONS)
        .add_filter("All files", &["*"]);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_file()
}

fn pick_media_files(dir: Option<&str>) -> Option<Vec<PathBuf>> {
    let extensions: Vec<&str> = cerium::playlist::MEDIA_EXTENSIONS
        .iter()
        .chain(cerium::playlist::PLAYLIST_EXTENSIONS)
        .copied()
        .collect();
    let mut dialog = rfd::FileDialog::new().add_filter("Media", &extensions);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_files()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_playback_repaints_at_the_position_poll_rate() {
        for frame_rate in [FrameRate::Auto, FrameRate::Fps144] {
            assert_eq!(
                playback_repaint_interval(View::AudioOnly, false, frame_rate),
                Some(Duration::from_millis(100))
            );
        }
        assert_eq!(
            playback_repaint_interval(View::Video, true, FrameRate::Auto),
            None
        );
        assert_eq!(
            playback_repaint_interval(View::Video, false, FrameRate::Auto),
            Some(Duration::ZERO)
        );
        assert_eq!(
            playback_repaint_interval(View::Video, false, FrameRate::Fps60),
            Some(Duration::from_millis(16))
        );
    }

    #[test]
    fn hwdec_off_is_off_on_windows_too() {
        assert_eq!(hwdec_value_for(Hwdec::Off, true), "no");
        assert_eq!(hwdec_value_for(Hwdec::Off, false), "no");
        assert_eq!(hwdec_value_for(Hwdec::AutoSafe, true), "auto-copy");
        assert_eq!(hwdec_value_for(Hwdec::AutoSafe, false), "auto-safe");
    }

    #[test]
    fn end_of_file_actions_follow_loop_and_autoplay() {
        use EndAction::*;
        // Loop File: mpv loops; never advance.
        assert_eq!(end_action(LoopMode::File, true, false, true, 3), Stay);
        // Off + autoplay: advance while entries remain, then stop.
        assert_eq!(end_action(LoopMode::Off, true, false, true, 3), Advance);
        assert_eq!(end_action(LoopMode::Off, true, false, false, 3), Stay);
        // Off without autoplay: stay even mid-playlist.
        assert_eq!(end_action(LoopMode::Off, false, false, true, 3), Stay);
        // Loop Playlist wraps at the end, autoplay or not.
        assert_eq!(end_action(LoopMode::Playlist, true, false, false, 3), Wrap);
        assert_eq!(end_action(LoopMode::Playlist, false, false, false, 3), Wrap);
        assert_eq!(
            end_action(LoopMode::Playlist, false, false, true, 3),
            Advance
        );
        // Shuffle with loop off terminates when all entries played.
        assert_eq!(end_action(LoopMode::Off, true, true, true, 3), Advance);
        assert_eq!(end_action(LoopMode::Off, true, true, false, 3), Stay);
        // Shuffle with loop playlist starts a new cycle.
        assert_eq!(end_action(LoopMode::Playlist, true, true, false, 3), Wrap);
        // Empty playlist never advances.
        assert_eq!(end_action(LoopMode::Playlist, true, false, false, 0), Stay);
    }

    #[test]
    fn manual_next_previous_wrap_only_in_loop_playlist() {
        assert_eq!(wrapped_next(0, 3, LoopMode::Off), Some(1));
        assert_eq!(wrapped_next(2, 3, LoopMode::Off), None);
        assert_eq!(wrapped_next(2, 3, LoopMode::Playlist), Some(0));
        assert_eq!(wrapped_next(0, 1, LoopMode::Playlist), Some(0));
        assert_eq!(wrapped_next(0, 0, LoopMode::Playlist), None);
        assert_eq!(wrapped_previous(2, 3, LoopMode::Off), Some(1));
        assert_eq!(wrapped_previous(0, 3, LoopMode::Off), None);
        assert_eq!(wrapped_previous(0, 3, LoopMode::Playlist), Some(2));
        assert_eq!(wrapped_previous(0, 0, LoopMode::Playlist), None);
    }

    #[test]
    fn numeric_inputs_are_sanitized() {
        assert_eq!(sanitize_speed(f64::NAN), 1.0);
        assert_eq!(sanitize_speed(f64::INFINITY), 1.0);
        assert_eq!(sanitize_speed(10.0), 4.0);
        assert_eq!(sanitize_speed(0.1), 0.25);
        assert_eq!(sanitize_delay(f64::NAN), 0.0);
        assert_eq!(sanitize_delay(99.0), MAX_SYNC_DELAY);
        assert_eq!(seek_target(f64::NAN, 100.0), None);
        assert_eq!(seek_target(-5.0, 100.0), Some(0.0));
        assert_eq!(seek_target(150.0, 100.0), Some(100.0));
        assert_eq!(seek_target(50.0, f64::INFINITY), Some(50.0));
        assert_eq!(finite_or_zero(f64::NAN), 0.0);
    }

    #[test]
    fn mpv_only_loops_the_file() {
        assert_eq!(mpv_loop_mode(LoopMode::File), LoopMode::File);
        assert_eq!(mpv_loop_mode(LoopMode::Playlist), LoopMode::Off);
        assert_eq!(mpv_loop_mode(LoopMode::Off), LoopMode::Off);
    }
}
