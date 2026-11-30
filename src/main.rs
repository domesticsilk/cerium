use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use raw_window_handle::HasDisplayHandle;

use pakhsh::input::{action_for_key, handle_dropped_files, parse_args, Action};
use pakhsh::player::Player;
use pakhsh::playlist::Playlist;
use pakhsh::render::{display_kind_from_raw, DisplayKind, RenderSession};
use pakhsh::state::PlaybackState;
use pakhsh::ui::{root_ui, theme, UiCallbacks};

enum Command {
    TogglePlay,
    Seek(f64),
    Volume(f64),
    Fullscreen,
    Select(usize),
    Remove(usize),
    Mute,
    Track(String, i64),
    Maximize,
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

struct PakhshApp {
    session: Option<Arc<RenderSession>>,
    state: PlaybackState,
    playlist: Playlist,
    callbacks: UiCallbacks,
    queue: CommandQueue,
    fullscreen: bool,
    sent_fullscreen: bool,
    maximized: bool,
    advanced: bool,
    window_title: String,
}

impl PakhshApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx);

        let paths = parse_args(std::env::args());
        let mut playlist = Playlist::new();
        if let Some(first) = paths.first() {
            playlist.push(first.clone());
        }

        let mut state = PlaybackState::default();
        let mut startup_error = None;
        let has_gl = cc.gl.is_some();
        let proc = cc.get_proc_address.clone();
        let display = cc
            .display_handle()
            .map(|handle| display_kind_from_raw(&handle.as_raw()))
            .unwrap_or(DisplayKind::None);

        let session = match proc {
            Some(proc) if has_gl => match Player::new() {
                Ok(mut player) => {
                    let ctx = cc.egui_ctx.clone();
                    let _ = player.handle_mut().observe_property(
                        "time-pos",
                        libmpv2::Format::Double,
                        1,
                    );
                    let wake_ctx = ctx.clone();
                    player
                        .handle_mut()
                        .set_wakeup_callback(move || wake_ctx.request_repaint());
                    match RenderSession::new(player, proc, display) {
                        Ok(session) => {
                            session.set_update_callback(ctx);
                            Some(session)
                        }
                        Err(error) => {
                            startup_error = Some(format!(
                                "Cerium could not create the video renderer. {error}"
                            ));
                            None
                        }
                    }
                }
                Err(error) => {
                    startup_error = Some(format!(
                        "Cerium could not start its playback engine. {error}"
                    ));
                    None
                }
            },
            _ => {
                startup_error =
                    Some("Cerium could not create an OpenGL context for this window.".to_string());
                None
            }
        };

        if let Some(session) = &session {
            if let Some(first) = paths.first() {
                if let Some(Err(error)) =
                    session.with_player(|player| player.load(first, &mut state))
                {
                    state.report_open_error(error);
                }
            }
        }
        if let Some(error) = &startup_error {
            state.fail(pakhsh::state::PlaybackError::new(
                pakhsh::state::ErrorKind::Engine,
                error.clone(),
            ));
        }

        let queue = CommandQueue::default();
        let callbacks = UiCallbacks {
            on_toggle_play: Box::new({
                let q = queue.clone();
                move || q.push(Command::TogglePlay)
            }),
            on_seek: Box::new({
                let q = queue.clone();
                move |seconds| q.push(Command::Seek(seconds))
            }),
            on_volume: Box::new({
                let q = queue.clone();
                move |volume| q.push(Command::Volume(volume))
            }),
            on_fullscreen: Box::new({
                let q = queue.clone();
                move || q.push(Command::Fullscreen)
            }),
            on_playlist_select: Box::new({
                let q = queue.clone();
                move |index| q.push(Command::Select(index))
            }),
            on_playlist_remove: Box::new({
                let q = queue.clone();
                move |index| q.push(Command::Remove(index))
            }),
            on_mute: Box::new({
                let q = queue.clone();
                move || q.push(Command::Mute)
            }),
            on_track: Box::new({
                let q = queue.clone();
                move |kind: &str, id| q.push(Command::Track(kind.to_string(), id))
            }),
            on_maximize: Box::new({
                let q = queue.clone();
                move || q.push(Command::Maximize)
            }),
        };

        Self {
            session,
            state,
            playlist,
            callbacks,
            queue,
            fullscreen: false,
            sent_fullscreen: false,
            maximized: false,
            advanced: false,
            window_title: "pakhsh".to_string(),
        }
    }

    fn apply_commands(&mut self, ctx: &egui::Context) {
        let Some(session) = &self.session else {
            return;
        };
        for command in self.queue.drain() {
            match command {
                Command::TogglePlay => {
                    session.with_player(|player| player.toggle_pause());
                }
                Command::Seek(seconds) => {
                    session.with_player(|player| player.seek_to(seconds));
                }
                Command::Volume(volume) => {
                    session.with_player(|player| player.set_volume(volume));
                }
                Command::Remove(index) => {
                    self.playlist.remove(index);
                }
                Command::Mute => {
                    session.with_player(|player| player.toggle_mute());
                }
                Command::Maximize => {
                    self.maximized = !self.maximized;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
                }
                Command::Fullscreen => {
                    self.fullscreen = !self.fullscreen;
                }
                Command::Track(kind, id) => {
                    session.with_player(|player| player.set_track(&kind, id));
                }
                Command::Select(index) => {
                    self.playlist.select(index);
                    if let Some(path) = self.playlist.current().map(PathBuf::from) {
                        let result =
                            session.with_player(|player| player.load(&path, &mut self.state));
                        if let Some(Err(error)) = result {
                            self.state.report_open_error(error);
                        }
                        self.advanced = false;
                    }
                }
            }
        }
    }

    fn auto_advance(&mut self) {
        if self.advanced || self.state.duration <= 0.0 {
            return;
        }
        if self.state.position < self.state.duration - 0.2 {
            return;
        }
        self.advanced = true;
        let Some(session) = &self.session else {
            return;
        };
        if let Some(next) = self.playlist.next() {
            let result = session.with_player(|player| player.load(&next, &mut self.state));
            if let Some(Err(error)) = result {
                self.state.report_open_error(error);
            }
        }
    }
}

impl eframe::App for PakhshApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Opaque so the compositor never blurs the desktop through the window.
        [0.0, 0.0, 0.0, 1.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if self.fullscreen != self.sent_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            self.sent_fullscreen = self.fullscreen;
        }

        ui.input(|input| {
            for event in &input.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    match action_for_key(*key, modifiers) {
                        Some(Action::TogglePlay) => self.queue.push(Command::TogglePlay),
                        Some(Action::SeekBack) => {
                            self.queue.push(Command::Seek(self.state.position - 5.0))
                        }
                        Some(Action::SeekForward) => {
                            self.queue.push(Command::Seek(self.state.position + 5.0))
                        }
                        Some(Action::VolumeUp) => {
                            self.queue.push(Command::Volume(self.state.volume + 5.0))
                        }
                        Some(Action::VolumeDown) => {
                            self.queue.push(Command::Volume(self.state.volume - 5.0))
                        }
                        Some(Action::ToggleMute) => self.queue.push(Command::Mute),
                        Some(Action::ToggleFullscreen) => self.queue.push(Command::Fullscreen),
                        Some(Action::Back) => {
                            if egui::Popup::is_any_open(&ctx) {
                                egui::Popup::close_all(&ctx);
                            } else if self.fullscreen {
                                self.queue.push(Command::Fullscreen);
                            } else {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        Some(Action::Quit) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        None => {}
                    }
                }
            }
        });

        let dropped: Vec<PathBuf> = ui.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            if let Some(session) = &self.session {
                let result = session.with_player(|player| {
                    handle_dropped_files(dropped, player, &mut self.playlist, &mut self.state)
                });
                if let Some(Err(error)) = result {
                    self.state.report_open_error(error);
                }
            }
        }

        if let Some(session) = &self.session {
            session.with_player(|player| {
                player.drain_events(&mut self.state);
                player.sync_state(&mut self.state);
            });
        }
        self.auto_advance();
        self.apply_commands(&ctx);
        if self.state.phase == pakhsh::state::Phase::Loading {
            // The load timeout is checked in sync_state; keep ticking even when
            // mpv is stuck probing and sends no wakeup.
            log::trace!("loading repaint tick");
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }

        let window_title = self
            .state
            .path
            .as_ref()
            .and_then(|path| path.file_stem())
            .and_then(|name| name.to_str())
            .map(|name| format!("{name} — pakhsh"))
            .unwrap_or_else(|| "pakhsh".to_string());
        if window_title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title.clone()));
            self.window_title = window_title;
        }

        root_ui(
            ui,
            &self.state,
            &self.playlist,
            &mut self.callbacks,
            self.session.as_ref(),
            self.fullscreen,
        );
    }

    fn on_exit(&mut self, gl: Option<&egui_glow::glow::Context>) {
        if let Some(session) = self.session.take() {
            session.shutdown(gl);
        }
    }
}

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("pakhsh")
            .with_decorations(false)
            .with_has_shadow(true)
            .with_resizable(true)
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "pakhsh",
        options,
        Box::new(|cc| Ok(Box::new(PakhshApp::new(cc)) as Box<dyn eframe::App>)),
    )
}
