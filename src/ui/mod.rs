pub mod controls;
pub mod theme;

use std::time::{Duration, Instant};

use egui::{Align, Id, Layout, Rect, Ui, UiBuilder, Vec2};

use crate::playlist::Playlist;
use crate::render::{paint as paint_mpv, MpvRenderContext};
use crate::state::{view_for_state, PlaybackState, View};

pub struct UiCallbacks {
    pub on_toggle_play: Box<dyn FnMut()>,
    pub on_seek: Box<dyn FnMut(f64)>,
    pub on_volume: Box<dyn FnMut(f64)>,
    pub on_mute: Box<dyn FnMut()>,
    pub on_fullscreen: Box<dyn FnMut()>,
    pub on_playlist_select: Box<dyn FnMut(usize)>,
    pub on_playlist_remove: Box<dyn FnMut(usize)>,
    pub on_track: Box<dyn FnMut(&str, i64)>,
    pub on_minimize: Box<dyn FnMut()>,
    pub on_maximize: Box<dyn FnMut()>,
    pub on_close: Box<dyn FnMut()>,
}

const FADE_AFTER: Duration = Duration::from_secs(2);
const HEADER_HEIGHT: f32 = 44.0;
const CONTROLS_HEIGHT: f32 = 96.0;

#[allow(deprecated)]
fn last_input_id() -> Id {
    Id::new("pakhsh_last_input")
}

#[allow(deprecated)]
fn opacity_id() -> Id {
    Id::new("pakhsh_opacity")
}

fn lerp_opacity(current: f32, target: f32, dt: f32) -> f32 {
    let step = 1.0 - (-dt / 0.08).exp();
    current + (target - current) * step.clamp(0.0, 1.0)
}

fn controls_opacity(ctx: &egui::Context) -> f32 {
    let now = Instant::now();
    let interacted = ctx.input(|input| !input.events.is_empty() || input.pointer.motion().is_some());
    if interacted {
        ctx.data_mut(|data| data.insert_temp(last_input_id(), now));
    }
    let last = ctx
        .data(|data| data.get_temp::<Instant>(last_input_id()))
        .unwrap_or(now);
    let target = if now.duration_since(last) < FADE_AFTER {
        1.0
    } else {
        0.0
    };
    let current = ctx.data(|data| data.get_temp::<f32>(opacity_id())).unwrap_or(1.0);
    let dt = ctx.input(|input| input.stable_dt);
    let next = lerp_opacity(current, target, dt);
    ctx.data_mut(|data| data.insert_temp(opacity_id(), next));
    next
}

pub fn root_ui(
    ui: &mut Ui,
    state: &PlaybackState,
    playlist: &Playlist,
    callbacks: &mut UiCallbacks,
    render: Option<&MpvRenderContext>,
) {
    let ctx = ui.ctx().clone();
    theme::apply(&ctx);
    let opacity = controls_opacity(&ctx);

    let area = ui.available_rect_before_wrap();
    let header_rect = Rect::from_min_size(area.min, Vec2::new(area.width(), HEADER_HEIGHT));
    let controls_rect = Rect::from_min_size(
        egui::pos2(area.min.x, area.max.y - CONTROLS_HEIGHT),
        Vec2::new(area.width(), CONTROLS_HEIGHT),
    );
    let video_rect = Rect::from_min_max(
        egui::pos2(area.min.x, area.min.y + HEADER_HEIGHT),
        egui::pos2(area.max.x, area.max.y - CONTROLS_HEIGHT),
    );

    let mut header = ui.new_child(
        UiBuilder::new()
            .max_rect(header_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let title = filename(state);
    header.add_space(14.0);
    header.label(egui::RichText::new(&title).size(13.0).strong());
    if !state.playing && state.path.is_some() {
        header.add_space(8.0);
        header.label(egui::RichText::new("paused").size(11.0).color(theme::muted()));
    }
    header.with_layout(Layout::right_to_left(Align::Center), |ui| {
        controls::window_buttons(ui, callbacks);
    });

    // The system decorations are off, so the window button strip doubles as a
    // drag handle and the single-pixel inner stroke reads as the window edge.
    let response = ui.allocate_rect(header_rect, egui::Sense::click_and_drag());
    if response.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    ui.painter().rect_stroke(
        area,
        10.0,
        egui::Stroke::new(1.0, theme::separator()),
        egui::StrokeKind::Inside,
    );
    ui.painter().line_segment(
        [
            egui::pos2(area.min.x + 12.0, header_rect.max.y),
            egui::pos2(area.max.x - 12.0, header_rect.max.y),
        ],
        egui::Stroke::new(1.0, theme::separator()),
    );

    match view_for_state(state) {
        View::Video => {
            let response = ui.allocate_rect(video_rect, egui::Sense::click());
            if let Some(context) = render {
                ui.painter().add(paint_mpv(context, video_rect));
            }
            let dot = egui::pos2(video_rect.center().x, video_rect.center().y - 64.0);
            let play = if state.playing {
                vec![
                    egui::Shape::rect_filled(
                        egui::Rect::from_center_size(dot + egui::vec2(-5.0, 0.0), egui::vec2(3.0, 18.0)),
                        3.0,
                        theme::foreground(),
                    ),
                    egui::Shape::rect_filled(
                        egui::Rect::from_center_size(dot + egui::vec2(5.0, 0.0), egui::vec2(3.0, 18.0)),
                        3.0,
                        theme::foreground(),
                    ),
                ]
            } else {
                vec![egui::Shape::convex_polygon(
                    vec![
                        dot + egui::vec2(-7.0, -10.0),
                        dot + egui::vec2(-7.0, 10.0),
                        dot + egui::vec2(10.0, 0.0),
                    ],
                    theme::foreground(),
                    egui::Stroke::NONE,
                )]
            };
            let hit = ui.allocate_rect(
                egui::Rect::from_center_size(dot, egui::Vec2::splat(56.0)),
                egui::Sense::click(),
            );
            for shape in play {
                ui.painter().add(shape);
            }
            if hit.clicked() || response.double_clicked() {
                (callbacks.on_toggle_play)();
            }
        }
        View::AudioOnly => centred(ui, video_rect, &format!("{title}\naudio only")),
        View::Empty => centred(
            ui,
            video_rect,
            "No file open\nDrop a video here, or pass a path on the command line",
        ),
        View::Error => centred(
            ui,
            video_rect,
            &format!(
                "{}\nDrop another file to try again",
                state.error.as_deref().unwrap_or("Could not open the file")
            ),
        ),
    }

    let mut bar = ui.new_child(
        UiBuilder::new()
            .max_rect(controls_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    bar.set_opacity(opacity);
    bar.add_space(8.0);
    controls::control_bar(&mut bar, state, callbacks);
    playlist_row(&mut bar, playlist, callbacks);
}

fn filename(state: &PlaybackState) -> String {
    state
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("pakhsh")
        .to_string()
}

fn centred(ui: &mut Ui, rect: Rect, text: &str) {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
    );
    child.label(egui::RichText::new(text).color(theme::muted()).size(13.0));
}

fn playlist_row(ui: &mut Ui, playlist: &Playlist, callbacks: &mut UiCallbacks) {
    if playlist.len() < 2 {
        return;
    }
    ui.horizontal(|ui| {
        for (index, path) in playlist.entries().iter().enumerate() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
            if ui.button(name).clicked() {
                (callbacks.on_playlist_select)(index);
            }
            if ui.small_button("x").clicked() {
                (callbacks.on_playlist_remove)(index);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::lerp_opacity;
    use super::theme::accent;
    use crate::state::{view_for_state, PlaybackState, View};
    use std::path::PathBuf;

    #[test]
    fn opacity_fades_smoothly_toward_target() {
        let faded = lerp_opacity(1.0, 0.0, 0.08);
        assert!(faded > 0.0 && faded < 1.0, "fade must be gradual, got {faded}");
        assert_eq!(lerp_opacity(0.5, 0.5, 0.1), 0.5);
    }

    #[test]
    fn view_for_state_audio_only() {
        let mut state = PlaybackState::default();
        state.path = Some(PathBuf::from("song.wav"));
        state.duration = 120.0;
        assert_eq!(view_for_state(&state), View::AudioOnly);
        assert_eq!(accent(), egui::Color32::from_hex("#0A84FF").unwrap());
    }
}
