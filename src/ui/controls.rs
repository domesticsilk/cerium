use egui::Ui;

use super::{theme, UiCallbacks};
use crate::state::PlaybackState;
use crate::time::format_time;

pub fn control_bar(ui: &mut Ui, state: &PlaybackState, callbacks: &mut UiCallbacks) {
    ui.horizontal(|ui| {
        let label = if state.playing { "Pause" } else { "Play" };
        if ui.button(label).clicked() {
            (callbacks.on_toggle_play)();
        }

        let mut position = state.position;
        let seek = ui.add(
            egui::Slider::new(&mut position, 0.0..=state.duration.max(1.0))
                .show_value(false)
                .text("position"),
        );
        if seek.changed() {
            (callbacks.on_seek)(position);
        }
        ui.label(format_time(state.position, state.duration));
    });

    ui.horizontal(|ui| {
        let mut volume = state.volume;
        let slider = ui.add(
            egui::Slider::new(&mut volume, 0.0..=100.0)
                .show_value(false)
                .text("volume"),
        );
        if slider.changed() {
            (callbacks.on_volume)(volume);
        }
        ui.label(if state.muted { "Muted" } else { "Sound" });

        if ui.button("Fullscreen").clicked() {
            (callbacks.on_fullscreen)();
        }
        ui.label(egui::RichText::new("pakhsh").color(theme::muted()));
    });
}
