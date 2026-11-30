use egui::{Align, Layout, Rect, RichText, Shape, Stroke, Ui, Vec2};

use super::{theme, UiCallbacks};
use crate::state::PlaybackState;
use crate::time::format_time;

#[derive(Clone, Copy)]
enum Icon {
    Play,
    Pause,
    Sound,
    Muted,
    Fullscreen,
}

fn icon(ui: &mut Ui, kind: Icon, tooltip: &str, active: bool) -> bool {
    let size = Vec2::splat(26.0);
    let response = ui.add(egui::Button::new("").min_size(size));
    let color = if active {
        theme::accent()
    } else {
        theme::foreground()
    };
    let rect = response.rect;
    let center = rect.center();
    let stroke = Stroke::new(1.5, color);
    let fill = color;
    let shapes = match kind {
        Icon::Play => vec![Shape::convex_polygon(
            vec![
                center + Vec2::new(-4.0, -6.0),
                center + Vec2::new(-4.0, 6.0),
                center + Vec2::new(6.0, 0.0),
            ],
            fill,
            Stroke::NONE,
        )],
        Icon::Pause => vec![
            Shape::line_segment(
                [center + Vec2::new(-4.0, -6.0), center + Vec2::new(-4.0, 6.0)],
                Stroke::new(3.0, color),
            ),
            Shape::line_segment(
                [center + Vec2::new(4.0, -6.0), center + Vec2::new(4.0, 6.0)],
                Stroke::new(3.0, color),
            ),
        ],
        Icon::Sound => vec![
            Shape::convex_polygon(
                vec![
                    center + Vec2::new(-7.0, -3.0),
                    center + Vec2::new(-7.0, 3.0),
                    center + Vec2::new(-3.0, 3.0),
                    center + Vec2::new(2.0, 7.0),
                    center + Vec2::new(2.0, -7.0),
                    center + Vec2::new(-3.0, -3.0),
                ],
                fill,
                Stroke::NONE,
            ),
            Shape::line_segment(
                [center + Vec2::new(5.0, -4.0), center + Vec2::new(5.0, 4.0)],
                stroke,
            ),
        ],
        Icon::Muted => vec![
            Shape::line_segment(
                [center + Vec2::new(-7.0, -4.0), center + Vec2::new(7.0, 4.0)],
                stroke,
            ),
        ],
        Icon::Fullscreen => vec![
            Shape::line_segment(
                [center + Vec2::new(-7.0, -3.0), center + Vec2::new(-7.0, -7.0)],
                stroke,
            ),
            Shape::line_segment(
                [center + Vec2::new(-7.0, -7.0), center + Vec2::new(-3.0, -7.0)],
                stroke,
            ),
            Shape::line_segment(
                [center + Vec2::new(7.0, 3.0), center + Vec2::new(7.0, 7.0)],
                stroke,
            ),
            Shape::line_segment(
                [center + Vec2::new(7.0, 7.0), center + Vec2::new(3.0, 7.0)],
                stroke,
            ),
        ],
    };
    for shape in shapes {
        ui.painter().add(shape);
    }
    response.on_hover_text(tooltip).clicked()
}

fn preview_time(x: f32, rect: Rect, duration: f64) -> f64 {
    if rect.width() <= 1.0 {
        return 0.0;
    }
    ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * duration
}

fn track_menu(
    ui: &mut Ui,
    label: &str,
    entries: &[String],
    kind: &str,
    callbacks: &mut UiCallbacks,
) {
    if entries.is_empty() {
        return;
    }
    let mut selected = 0usize;
    egui::ComboBox::from_label(label)
        .selected_text(entries.get(selected).cloned().unwrap_or_default())
        .show_ui(ui, |ui| {
            for (index, entry) in entries.iter().enumerate() {
                if ui.selectable_label(index == selected, entry).clicked() {
                    selected = index;
                    let id = entry
                        .split(':')
                        .next()
                        .and_then(|part| part.trim().parse::<i64>().ok())
                        .unwrap_or(0);
                    (callbacks.on_track)(kind, id);
                }
            }
        });
}

fn window_button(ui: &mut Ui, glyph: &str, tooltip: &str, on_click: &mut dyn FnMut()) {
    let response = ui.add(
        egui::Button::new(RichText::new(glyph).size(13.0).color(theme::muted()))
            .min_size(Vec2::new(32.0, 28.0))
            .frame(false),
    );
    if response.on_hover_text(tooltip).clicked() {
        on_click();
    }
}

pub fn window_buttons(ui: &mut Ui, callbacks: &mut UiCallbacks) {
    window_button(ui, "×", "Close", &mut callbacks.on_close);
    window_button(ui, "□", "Maximize", &mut callbacks.on_maximize);
    window_button(ui, "–", "Minimize", &mut callbacks.on_minimize);
}

pub fn control_bar(ui: &mut Ui, state: &PlaybackState, callbacks: &mut UiCallbacks) {
    ui.horizontal(|ui| {
        if icon(
            ui,
            if state.playing { Icon::Pause } else { Icon::Play },
            "Play or pause",
            state.playing,
        ) {
            (callbacks.on_toggle_play)();
        }

        let mut position = state.position;
        let seek = ui.add(
            egui::Slider::new(&mut position, 0.0..=state.duration.max(1.0))
                .show_value(false)
                .text("position"),
        );
        let hover_x = ui.input(|input| input.pointer.latest_pos().map(|p| p.x));
        let hint = hover_x
            .filter(|x| seek.rect.contains(egui::pos2(*x, seek.rect.center().y)))
            .map(|x| format_time(preview_time(x, seek.rect, state.duration), state.duration))
            .unwrap_or_else(|| format_time(state.position, state.duration));
        let seek = seek.on_hover_text(hint);
        if seek.changed() {
            (callbacks.on_seek)(position);
        }
        ui.label(RichText::new(format_time(state.position, state.duration)).size(12.0));
    });

    ui.horizontal(|ui| {
        let mut volume = state.volume;
        let slider = ui.add(
            egui::Slider::new(&mut volume, 0.0..=100.0)
                .show_value(false)
                .text("volume"),
        );
        if slider.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.abs() > 0.0 {
                (callbacks.on_volume)((volume - scroll as f64 / 4.0).clamp(0.0, 100.0));
            }
        }
        if slider.changed() {
            (callbacks.on_volume)(volume);
        }
        if icon(
            ui,
            if state.muted { Icon::Muted } else { Icon::Sound },
            "Mute or unmute",
            state.muted,
        ) {
            (callbacks.on_mute)();
        }

        if icon(ui, Icon::Fullscreen, "Toggle fullscreen", false) {
            (callbacks.on_fullscreen)();
        }
        track_menu(ui, "Audio", &state.audio_tracks, "audio", callbacks);
        track_menu(ui, "Subs", &state.subtitle_tracks, "sub", callbacks);
        ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
            ui.label(RichText::new("pakhsh").color(theme::muted()).size(11.0));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::preview_time;
    use egui::Rect;

    #[test]
    fn preview_time_maps_pointer_to_duration() {
        let rect = Rect::from_min_size(egui::pos2(10.0, 0.0), egui::vec2(100.0, 10.0));
        assert_eq!(preview_time(60.0, rect, 120.0), 60.0);
        assert_eq!(preview_time(0.0, rect, 120.0), 0.0);
    }
}
