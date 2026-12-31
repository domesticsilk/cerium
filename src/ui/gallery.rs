//! Developer gallery for the M3 component states. Reachable with
//! `cerium --gallery`; not part of the player surface.

use egui::{Align, Color32, Layout, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::theme;

pub fn gallery_ui(ui: &mut Ui) {
    let area = ui.available_rect_before_wrap();
    ui.painter().rect_filled(area, 0.0, theme::background());
    // Never shrink past the centre: a tiny window would invert the rect.
    let inset = 32.0_f32
        .min(area.width() / 2.0)
        .min(area.height() / 2.0)
        .max(0.0);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(area.shrink(inset))
            .layout(Layout::top_down(Align::LEFT)),
        |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Component gallery")
                            .font(theme::display(24.0))
                            .color(theme::foreground()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
                ui.label(
                    RichText::new(
                        "Every interactive state, the focus ring, and measured contrast.",
                    )
                    .font(theme::sans(12.0))
                    .color(theme::secondary()),
                );
                ui.add_space(20.0);

                heading(ui, "Buttons");
                ui.horizontal_wrapped(|ui| {
                    let _ = ui.button("Default");
                    state_swatch(ui, "Hover", theme::raised(), theme::foreground(), false);
                    state_swatch(ui, "Pressed", theme::sunken(), theme::foreground(), false);
                    state_swatch(ui, "Focus", Color32::TRANSPARENT, theme::foreground(), true);
                    ui.add(egui::Button::new("Selected").selected(true));
                    ui.add_enabled(false, egui::Button::new("Disabled"));
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new("Busy")
                                .font(theme::sans(12.0))
                                .color(theme::secondary()),
                        );
                    });
                    ui.label(
                        RichText::new("⚠ Error")
                            .font(theme::sans(12.0))
                            .color(theme::danger()),
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Hover and pressed are painted surfaces; focus is the accent ring.",
                    )
                    .font(theme::sans(10.5))
                    .color(theme::tertiary()),
                );
                ui.add_space(20.0);

                heading(ui, "Toggles and fields");
                ui.horizontal_wrapped(|ui| {
                    toggle_swatch(ui, "On", true, true);
                    toggle_swatch(ui, "Off", false, true);
                    toggle_swatch(ui, "Disabled", true, false);
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    // Persisted in temp data: locals recreated each frame
                    // would reset the field, value and slider on every edit.
                    let text_id = egui::Id::unique("cerium-gallery-text");
                    let mut text = ui
                        .data(|data| data.get_temp::<String>(text_id))
                        .unwrap_or_else(|| "Open a file, or drop one here.".to_string());
                    ui.add(
                        egui::TextEdit::singleline(&mut text)
                            .desired_width(260.0)
                            .hint_text("Text field"),
                    );
                    ui.data_mut(|data| data.insert_temp(text_id, text));
                    let number_id = egui::Id::unique("cerium-gallery-number");
                    let mut number = ui.data(|data| data.get_temp::<i32>(number_id)).unwrap_or(5);
                    ui.add(egui::DragValue::new(&mut number).suffix(" s"));
                    ui.data_mut(|data| data.insert_temp(number_id, number));
                    let level_id = egui::Id::unique("cerium-gallery-level");
                    let mut level = ui
                        .data(|data| data.get_temp::<f32>(level_id))
                        .unwrap_or(70.0);
                    ui.add(egui::Slider::new(&mut level, 0.0..=100.0).suffix(" %"));
                    ui.data_mut(|data| data.insert_temp(level_id, level));
                });
                ui.add_space(20.0);

                heading(ui, "Menu rows");
                ui.vertical(|ui| {
                    menu_swatch(ui, "Default row", false);
                    menu_swatch(ui, "Selected row", true);
                    ui.add_enabled(
                        false,
                        egui::Button::new(
                            RichText::new("Disabled row")
                                .font(theme::sans(12.0))
                                .color(theme::tertiary().gamma_multiply(0.6)),
                        )
                        .frame(false),
                    );
                });
                ui.add_space(20.0);

                heading(ui, "Contrast");
                egui::Grid::new("cerium-gallery-contrast")
                    .num_columns(4)
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
                        for (label, fg, bg, minimum) in [
                            (
                                "Text / background",
                                theme::foreground(),
                                theme::background(),
                                4.5,
                            ),
                            (
                                "Secondary / background",
                                theme::secondary(),
                                theme::background(),
                                4.5,
                            ),
                            (
                                "Tertiary / background",
                                theme::tertiary(),
                                theme::background(),
                                4.5,
                            ),
                            (
                                "Accent / background",
                                theme::accent(),
                                theme::background(),
                                4.5,
                            ),
                            (
                                "Danger / background",
                                theme::danger(),
                                theme::background(),
                                4.5,
                            ),
                            ("Text / surface", theme::foreground(), theme::surface(), 4.5),
                            (
                                // controls::focus_ring strokes with the accent.
                                "Focus ring / background",
                                theme::accent(),
                                theme::background(),
                                3.0,
                            ),
                            (
                                "Hairline / surface",
                                theme::hairline(),
                                theme::surface(),
                                3.0,
                            ),
                        ] {
                            let ratio = theme::contrast(fg, bg);
                            ui.label(
                                RichText::new(label)
                                    .font(theme::sans(12.0))
                                    .color(theme::secondary()),
                            );
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(40.0, 18.0), Sense::hover());
                            ui.painter().rect_filled(rect, theme::radius_sm(), bg);
                            // Surface/background swatches are near-white on
                            // a light page; the hairline keeps them bounded.
                            ui.painter().rect_stroke(
                                rect,
                                4.0,
                                Stroke::new(1.0, theme::hairline()),
                                StrokeKind::Inside,
                            );
                            ui.painter().circle_filled(rect.center(), 5.0, fg);
                            ui.label(
                                RichText::new(format!("{ratio:.1}:1"))
                                    .font(theme::mono(11.0))
                                    .color(theme::secondary()),
                            );
                            let pass = ratio >= minimum;
                            ui.label(
                                RichText::new(if pass {
                                    format!("Pass ≥ {minimum:.1}")
                                } else {
                                    format!("Fail < {minimum:.1}")
                                })
                                .font(theme::sans(11.0))
                                .color(if pass {
                                    theme::accent()
                                } else {
                                    theme::danger()
                                }),
                            );
                            ui.end_row();
                        }
                    });
                ui.add_space(20.0);

                heading(ui, "Type");
                ui.label(
                    // theme::display binds the SemiBold face.
                    RichText::new("Display 28 · Instrument Sans SemiBold")
                        .font(theme::display(28.0)),
                );
                ui.label(
                    RichText::new("Heading 20 · Instrument Sans SemiBold")
                        .font(theme::semibold(20.0)),
                );
                ui.label(
                    RichText::new("Body 13 · Instrument Sans Regular").font(theme::sans(13.0)),
                );
                ui.label(
                    RichText::new("00:12:04 / 01:48:12 · IBM Plex Mono").font(theme::mono(12.0)),
                );
            });
        },
    );
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::semibold(15.0))
            .color(theme::foreground()),
    );
    ui.add_space(6.0);
}

fn state_swatch(ui: &mut Ui, label: &str, fill: Color32, color: Color32, focus: bool) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), theme::sans(12.0), color);
    let size = Vec2::new(galley.size().x + 24.0, 24.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, theme::radius_sm(), fill);
    if focus {
        // Matches controls::focus_ring: accent, expanded by 2 px.
        ui.painter().rect_stroke(
            rect.expand(2.0),
            theme::radius_sm() + 2.0,
            Stroke::new(2.0, theme::accent()),
            StrokeKind::Outside,
        );
    }
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
}

fn toggle_swatch(ui: &mut Ui, label: &str, on: bool, enabled: bool) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(36.0, 20.0), Sense::hover());
        let alpha = if enabled { 1.0 } else { 0.6 };
        ui.painter().rect_filled(
            rect,
            10.0,
            (if on {
                theme::accent()
            } else {
                theme::hairline_strong()
            })
            .gamma_multiply(alpha),
        );
        let x = if on {
            rect.right() - 10.0
        } else {
            rect.left() + 10.0
        };
        ui.painter().circle_filled(
            egui::pos2(x, rect.center().y),
            7.0,
            (if on {
                theme::background()
            } else {
                theme::foreground()
            })
            .gamma_multiply(alpha),
        );
        ui.label(
            RichText::new(label)
                .font(theme::sans(11.5))
                .color(if enabled {
                    theme::secondary()
                } else {
                    theme::tertiary().gamma_multiply(0.6)
                }),
        );
    });
}

fn menu_swatch(ui: &mut Ui, label: &str, selected: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(240.0, 28.0), Sense::hover());
    if selected {
        ui.painter()
            .rect_filled(rect, theme::radius_sm(), theme::raised());
        ui.painter().circle_filled(
            egui::pos2(rect.left() + 10.0, rect.center().y),
            2.5,
            theme::accent(),
        );
    }
    ui.painter().text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        theme::sans(12.0),
        theme::foreground(),
    );
}
