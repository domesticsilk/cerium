use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use pakhsh::input::{action_for_key, handle_dropped_files, parse_args, Action};
use pakhsh::player::Player;
use pakhsh::playlist::Playlist;
use pakhsh::render::{
    create as create_render, register_update_callback, set_update_callback, ProcAddress,
};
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
    render: Option<pakhsh::render::MpvRenderContext>,
    player: Player,
    gl: Option<std::sync::Arc<egui_glow::glow::Context>>,
    proc: Option<ProcAddress>,
    state: PlaybackState,
    playlist: Playlist,
    callbacks: UiCallbacks,
    queue: CommandQueue,
    fullscreen: bool,
    sent_fullscreen: bool,
    maximized: bool,
    advanced: bool,
    pending: Option<PathBuf>,
    primed: bool,
    window_title: String,
}

impl PakhshApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx);
        let mut player = Player::new().expect("libmpv must initialize");
        register_update_callback(&cc.egui_ctx, &mut player);

        let mut playlist = Playlist::new();
        let paths = parse_args(std::env::args());
        if let Some(first) = paths.first() {
            playlist.push(first.clone());
        }

        let mut state = PlaybackState::default();
        player.sync_state(&mut state);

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
            render: None,
            player,
            gl: cc.gl.clone(),
            proc: cc.get_proc_address.clone(),
            state,
            playlist,
            callbacks,
            queue,
            fullscreen: false,
            sent_fullscreen: false,
            maximized: false,
            advanced: false,
            pending: paths.into_iter().next(),
            primed: false,
            window_title: "pakhsh".to_string(),
        }
    }

    fn apply_commands(&mut self, ctx: &egui::Context) {
        for command in self.queue.drain() {
            match command {
                Command::TogglePlay => self.player.toggle_pause(),
                Command::Seek(seconds) => self.player.seek_to(seconds),
                Command::Volume(volume) => self.player.set_volume(volume),
                Command::Remove(index) => {
                    self.playlist.remove(index);
                }
                Command::Mute => self.player.toggle_mute(),
                Command::Maximize => {
                    self.maximized = !self.maximized;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
                }
                Command::Fullscreen => {
                    self.fullscreen = !self.fullscreen;
                }
                Command::Track(kind, id) => self.player.set_track(&kind, id),
                Command::Select(index) => {
                    self.playlist.select(index);
                    if let Some(path) = self.playlist.current().map(PathBuf::from) {
                        if self.player.load(&path).is_ok() {
                            self.state.error = None;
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
        if let Some(next) = self.playlist.next() {
            if self.player.load(&next).is_ok() {
                self.state.error = None;
            }
        }
    }
}

impl eframe::App for PakhshApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Opaque so the compositor never blurs the desktop through the window.
        [0.0, 0.0, 0.0, 1.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.render.is_none() {
            let gl = self.gl.clone().or_else(|| frame.gl().cloned());
            if let (Some(gl), Some(proc)) = (gl, self.proc.clone()) {
                if let Some(mut context) = create_render(&self.player, gl, proc) {
                    set_update_callback(&mut context, ctx.clone());
                    self.render = Some(context);
                    self.primed = true;
                    if let Some(path) = self.pending.take() {
                        match self.player.load(&path) {
                            Ok(()) => self.state.error = None,
                            Err(error) => self.state.error = Some(error),
                        }
                    }
                }
            }
        }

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
                        Some(Action::ToggleMute) => self.player.toggle_mute(),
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
            match handle_dropped_files(dropped, &mut self.player, &mut self.playlist) {
                Ok(()) => self.state.error = None,
                Err(error) => self.state.error = Some(error),
            }
        }

        self.player.drain_events(&mut self.state);
        self.player.sync_state(&mut self.state);
        self.auto_advance();
        self.apply_commands(&ctx);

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
            self.render.as_ref(),
            self.fullscreen,
        );
    }
}

fn main() -> eframe::Result<()> {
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
