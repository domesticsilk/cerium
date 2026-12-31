use egui::{Id, RichText, Stroke};

use crate::input::{Action, Chord};

use super::theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutEdit {
    Set(Action, Vec<Chord>),
    Clear(Action),
    Reset(Action),
    ResetAll,
}

#[derive(Debug, Default)]
pub struct ShortcutEditor {
    pub open: bool,
    capturing: Option<Action>,
    error: Option<String>,
    search: String,
    confirm_reset: bool,
    search_id: Option<Id>,
}

impl ShortcutEditor {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.reset_on_close();
        }
    }

    fn reset_on_close(&mut self) {
        self.capturing = None;
        self.error = None;
        self.confirm_reset = false;
        self.search.clear();
    }

    pub fn reject(&mut self, message: String) {
        self.error = Some(message);
    }

    pub fn accept(&mut self) {
        self.capturing = None;
        self.error = None;
    }

    fn start_capture(&mut self, action: Action, ctx: &egui::Context) {
        self.capturing = Some(action);
        self.error = None;
        if let Some(id) = self.search_id.take() {
            ctx.memory_mut(|memory| memory.surrender_focus(id));
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        bindings: &[(Action, Vec<Chord>)],
    ) -> Option<ShortcutEdit> {
        if !self.open {
            return None;
        }
        let mut edit = None;

        // Clicking into the search field abandons capture instead of
        // swallowing the keys typed into the search.
        if self.capturing.is_some()
            && self
                .search_id
                .is_some_and(|id| ctx.memory(|memory| memory.has_focus(id)))
        {
            self.capturing = None;
            self.error = None;
        }

        if let Some(action) = self.capturing {
            enum Capture {
                Cancel,
                Clear,
                Chord(Chord),
            }
            let captured = ctx.input_mut(|input| {
                if input.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                    return Some(Capture::Cancel);
                }
                if input.consume_key(egui::Modifiers::NONE, egui::Key::Backspace) {
                    return Some(Capture::Clear);
                }
                let mut found = None;
                input.events.retain(|event| {
                    if found.is_some() {
                        return true;
                    }
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } = event
                    {
                        found = Some(Capture::Chord(Chord::new(*key, modifiers)));
                        return false;
                    }
                    true
                });
                found
            });
            match captured {
                Some(Capture::Cancel) => {
                    self.capturing = None;
                    self.error = None;
                }
                Some(Capture::Clear) => edit = Some(ShortcutEdit::Clear(action)),
                Some(Capture::Chord(chord)) => {
                    // Keep existing chords; capturing adds one more binding
                    // instead of silently replacing the rest.
                    let mut chords = bindings
                        .iter()
                        .find(|(candidate, _)| *candidate == action)
                        .map(|(_, chords)| chords.clone())
                        .unwrap_or_default();
                    if !chords.contains(&chord) {
                        chords.push(chord);
                    }
                    edit = Some(ShortcutEdit::Set(action, chords));
                }
                None => {}
            }
        }

        let frame = egui::Frame::new()
            .fill(theme::panel_alpha(theme::skin().menu_alpha))
            .stroke(Stroke::new(1.0, theme::hairline()))
            .corner_radius(egui::CornerRadius::same(
                (theme::radius() + 2.0).round() as u8
            ))
            .inner_margin(egui::Margin::same(20));
        let modal = egui::Modal::new(Id::unique("cerium-shortcuts"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width((ui.ctx().content_rect().width() - 72.0).clamp(320.0, 560.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Shortcuts")
                            .font(theme::semibold(15.0))
                            .color(theme::foreground()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            ui.close();
                        }
                    });
                });
                ui.add_space(8.0);
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search actions")
                        .desired_width(f32::INFINITY),
                );
                self.search_id = Some(search.id);
                if let Some(error) = &self.error {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(error)
                            .font(theme::sans(11.5))
                            .color(theme::danger()),
                    );
                }
                ui.add_space(6.0);
                ui.separator();
                let query = self.search.trim().to_lowercase();
                egui::ScrollArea::vertical()
                    .max_height((ui.ctx().content_rect().height() - 170.0).clamp(120.0, 430.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let mut any_shown = false;
                        for action in Action::ALL {
                            let chords = bindings
                                .iter()
                                .find(|(candidate, _)| candidate == action)
                                .map(|(_, chords)| chords.as_slice())
                                .unwrap_or(&[]);
                            let text = format!(
                                "{} {} {}",
                                action.label(),
                                action.config_name(),
                                chords
                                    .iter()
                                    .map(Chord::to_string)
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            )
                            .to_lowercase();
                            if !query.is_empty() && !text.contains(&query) {
                                continue;
                            }
                            any_shown = true;
                            ui.add_space(3.0);
                            ui.horizontal(|ui| {
                                let label_width = (ui.available_width() * 0.42).clamp(110.0, 210.0);
                                ui.allocate_ui_with_layout(
                                    egui::Vec2::new(label_width, 24.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_min_width(label_width);
                                        ui.label(
                                            RichText::new(action.label())
                                                .font(theme::sans(12.0))
                                                .color(theme::foreground()),
                                        );
                                    },
                                );
                                if self.capturing == Some(*action) {
                                    ui.label(
                                        RichText::new("Press a key…")
                                            .font(theme::sans(11.5))
                                            .color(theme::accent()),
                                    );
                                    if ui.small_button("Cancel").clicked() {
                                        self.capturing = None;
                                        self.error = None;
                                    }
                                } else {
                                    let label = if chords.is_empty() {
                                        "Unbound".to_string()
                                    } else {
                                        chords
                                            .iter()
                                            .map(Chord::to_string)
                                            .collect::<Vec<_>>()
                                            .join("  ·  ")
                                    };
                                    let color = if chords.is_empty() {
                                        theme::tertiary()
                                    } else {
                                        theme::secondary()
                                    };
                                    if action.reserved() {
                                        ui.label(
                                            RichText::new(label)
                                                .font(theme::mono(11.5))
                                                .color(color),
                                        );
                                    } else {
                                        let binding = ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(label)
                                                        .font(theme::mono(11.5))
                                                        .color(color),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if binding.clicked() {
                                            self.start_capture(*action, ctx);
                                        }
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if action.reserved() {
                                                ui.label(
                                                    RichText::new("Reserved")
                                                        .font(theme::sans(11.0))
                                                        .color(theme::tertiary()),
                                                );
                                                return;
                                            }
                                            let default = default_chords(*action);
                                            if chords != default.as_slice()
                                                && ui.small_button("Reset").clicked()
                                            {
                                                edit = Some(ShortcutEdit::Reset(*action));
                                            }
                                        },
                                    );
                                }
                            });
                        }
                        if !any_shown {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "No actions match “{}”.",
                                    self.search.trim()
                                ))
                                .font(theme::sans(12.0))
                                .color(theme::secondary()),
                            );
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Esc always dismisses the current layer and cannot be reassigned. While capturing, Backspace clears the binding.",
                    )
                    .font(theme::sans(11.0))
                    .color(theme::tertiary()),
                );
                ui.add_space(4.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if self.confirm_reset {
                        if ui
                            .button(RichText::new("Confirm reset all").color(theme::danger()))
                            .clicked()
                        {
                            edit = Some(ShortcutEdit::ResetAll);
                            self.confirm_reset = false;
                        }
                        if ui.small_button("Cancel").clicked() {
                            self.confirm_reset = false;
                        }
                    } else if ui.button("Reset all").clicked() {
                        self.confirm_reset = true;
                    }
                });
            });
        if modal.should_close() {
            self.open = false;
            self.reset_on_close();
        }
        edit
    }
}

fn default_chords(action: Action) -> Vec<Chord> {
    action
        .defaults()
        .iter()
        .filter_map(|text| Chord::parse(text).ok())
        .collect()
}
