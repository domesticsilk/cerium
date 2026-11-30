pub mod controls;
pub mod theme;

use std::time::{Duration, Instant};

use egui::{Id, Ui};

use crate::playlist::Playlist;
use crate::render::{paint as paint_mpv, MpvRenderContext};
use crate::state::{view_for_state, PlaybackState, View};

pub struct UiCallbacks {
    pub on_toggle_play: Box<dyn FnMut()>,
    pub on_seek: Box<dyn FnMut(f64)>,
    pub on_volume: Box<dyn FnMut(f64)>,
    pub on_fullscreen: Box<dyn FnMut()>,
    pub on_playlist_select: Box<dyn FnMut(usize)>,
    pub on_track: Box<dyn FnMut(&str, i64)>,
}

const FADE_AFTER: Duration = Duration::from_secs(2);

#[allow(deprecated)]
fn last_input_id() -> Id {
    Id::new("pakhsh_last_input")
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
    if now.duration_since(last) < FADE_AFTER {
        1.0
    } else {
        0.0
    }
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

    ui.horizontal(|ui| {
        let title = state
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("pakhsh");
        ui.heading(title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new("EN").color(theme::muted()));
        });
    });

    ui.separator();

    match view_for_state(state) {
        View::Video => video_region(ui, render),
        View::AudioOnly => centred(ui, &format!("Audio: {}", filename(state))),
        View::Empty => centred(ui, "Drop a file here"),
        View::Error => centred(
            ui,
            state.error.as_deref().unwrap_or("Could not open the file"),
        ),
    }

    ui.separator();
    ui.allocate_ui(ui.available_size(), |ui| {
        ui.set_opacity(opacity);
        controls::control_bar(ui, state, callbacks);
        playlist_row(ui, playlist, callbacks);
    });
}

fn filename(state: &PlaybackState) -> String {
    state
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string()
}

fn video_region(ui: &mut Ui, render: Option<&MpvRenderContext>) {
    let size = ui.available_size();
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::click());
    if let Some(context) = render {
        ui.painter().add(paint_mpv(context, rect));
    }
}

fn centred(ui: &mut Ui, text: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.label(egui::RichText::new(text).color(theme::muted()));
    });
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
        }
    });
}

#[cfg(test)]
mod tests {
    use super::theme::accent;
    use crate::state::{view_for_state, PlaybackState, View};
    use std::path::PathBuf;

    #[test]
    fn view_for_state_audio_only() {
        let mut state = PlaybackState::default();
        state.path = Some(PathBuf::from("song.wav"));
        state.duration = 120.0;
        assert_eq!(view_for_state(&state), View::AudioOnly);
        assert_eq!(accent(), egui::Color32::from_hex("#E11D48").unwrap());
    }
}
