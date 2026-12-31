use egui::{
    Align2, Color32, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2,
};

use super::{display_text, theme, UiCallbacks};
use crate::playlist::Playlist;
use crate::settings::ShaderPreset;
use crate::state::{LoopMode, PlaybackState, SubtitleStyle, SPEED_STEPS};
use crate::thumbs::{bucket_at, Thumbnailer};
use crate::time::clock;

/// Reserve a paint slot at the start of popup contents for backdrop
/// blur; the popup frame is already painted, so the frost quad lands
/// over its fill and under every row added afterwards.
pub(crate) fn frost_popup(ui: &Ui) -> Option<egui::layers::ShapeIdx> {
    theme::frosted().then(|| ui.painter().add(Shape::Noop))
}

/// Fill the reserved slot once the popup contents are laid out.
pub(crate) fn frost_popup_finish(ui: &Ui, slot: Option<egui::layers::ShapeIdx>, opacity: f32) {
    frost_finish(
        ui,
        slot,
        opacity,
        f32::from(theme::skin().menu_margin),
        theme::radius(),
    );
}

/// Same, for surfaces whose frame margin/radius differ from a popup's
/// (modals: 20pt margin, radius + 2). The frost rect must match the
/// frame exactly or a translucent seam rings the blurred area.
pub(crate) fn frost_modal_finish(ui: &Ui, slot: Option<egui::layers::ShapeIdx>, opacity: f32) {
    frost_finish(ui, slot, opacity, 20.0, theme::radius() + 2.0);
}

fn frost_finish(
    ui: &Ui,
    slot: Option<egui::layers::ShapeIdx>,
    opacity: f32,
    margin: f32,
    radius: f32,
) {
    let Some(slot) = slot else { return };
    let rect = ui.min_rect().expand(margin);
    if let Some(callback) = theme::frost_shape(rect, radius, opacity, 0.0) {
        ui.painter().set(slot, Shape::Callback(callback));
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, fade(theme::edge(), opacity)),
            egui::StrokeKind::Inside,
        );
    }
}

/// Popup width that never exceeds the window (minimum window is
/// 360pt wide; a fixed 310pt playlist plus margins ran off it).
pub(crate) fn popup_width(ui: &Ui, desired: f32) -> f32 {
    popup_width_for(ui.ctx().content_rect().width(), desired)
}

fn popup_width_for(window_width: f32, desired: f32) -> f32 {
    desired.min((window_width - 24.0).max(160.0))
}

pub fn fade(color: Color32, opacity: f32) -> Color32 {
    color.gamma_multiply(opacity.clamp(0.0, 1.0))
}

/// Custom-painted controls get no focus outline from egui; keyboard users
/// would otherwise have no idea where Tab landed.
pub(crate) fn focus_ring(ui: &Ui, response: &Response, corner: f32, opacity: f32) {
    focus_ring_colored(ui, response, corner, opacity, theme::accent());
}

pub(crate) fn focus_ring_colored(
    ui: &Ui,
    response: &Response,
    corner: f32,
    opacity: f32,
    color: Color32,
) {
    let shown = super::motion(
        ui.ctx(),
        response.id.with("focus"),
        response.has_focus(),
        0.12,
    );
    if shown > 0.01 {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            corner,
            Stroke::new(1.5, fade(color, opacity * shown)),
            egui::StrokeKind::Outside,
        );
    }
}

/// Colours for the seek and volume bars. Most layouts follow the active
/// theme; palette-locked layouts (Omarchy) pass their own so the bars do
/// not leak the selected theme's accent. `square` drops every corner
/// radius and makes the thumbs square.
#[derive(Clone, Copy)]
pub(crate) struct BarColors {
    pub track: Color32,
    pub accent: Color32,
    pub fg: Color32,
    pub dim: Color32,
    pub surface: Color32,
    pub edge: Color32,
    pub hover: Color32,
    pub square: bool,
}

impl BarColors {
    pub(crate) fn theme() -> Self {
        Self {
            track: theme::hairline_strong(),
            accent: theme::accent(),
            fg: theme::foreground(),
            dim: theme::tertiary(),
            surface: theme::surface(),
            edge: theme::hairline(),
            hover: theme::hover_wash(),
            square: false,
        }
    }
}

/// A black wash that keeps chrome legible over bright video. Three stops read
/// softer than a straight linear ramp.
pub fn scrim(ui: &Ui, rect: Rect, opacity: f32, top: bool, strength: f32) {
    let opacity = opacity.clamp(0.0, 1.0) * strength.clamp(0.0, 1.6);
    let wash = |alpha: f32| {
        let alpha = (alpha * opacity).min(255.0) as u8;
        if theme::is_light() {
            Color32::from_white_alpha(alpha)
        } else {
            Color32::from_black_alpha(alpha)
        }
    };
    // A white wash at dark-mode strength reads as a fog slab over the
    // picture; light chrome needs far less help staying legible.
    let (edge_a, middle_a) = if theme::is_light() {
        (68.0, 18.0)
    } else {
        (175.0, 85.0)
    };
    let edge = wash(edge_a);
    let middle = wash(middle_a);
    let clear = wash(0.0);
    let mid_y = if top {
        rect.top() + rect.height() * 0.34
    } else {
        rect.bottom() - rect.height() * 0.34
    };
    let rows = if top {
        [rect.top(), mid_y, rect.bottom()]
    } else {
        [rect.bottom(), mid_y, rect.top()]
    };
    let colors = [edge, middle, clear];

    let mut mesh = egui::Mesh::default();
    for (y, color) in rows.iter().zip(colors) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: egui::pos2(rect.left(), *y),
            uv: egui::epaint::WHITE_UV,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: egui::pos2(rect.right(), *y),
            uv: egui::epaint::WHITE_UV,
            color,
        });
    }
    mesh.indices = vec![0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5];
    ui.painter().add(Shape::mesh(mesh));
}

/// Fade-in factor for a popup anchored to `response`. Call every frame the
/// anchor is drawn (open or not) so the factor resets while closed and the
/// next open animates again. The popup's own frame is painted by egui
/// outside the content closure, so callers apply this to the contents via
/// `ui.set_opacity`; the frame itself still pops.
pub(crate) fn popup_fade(ctx: &egui::Context, response: &Response) -> f32 {
    let popup_id = egui::Popup::default_response_id(response);
    let open = egui::Popup::is_id_open(ctx, popup_id);
    super::motion(ctx, popup_id.with("fade-in"), open, 0.16)
}

/// The single transport control, dead centre of the picture. Pause while
/// playing, play while paused.
pub fn center_transport(
    ui: &mut Ui,
    center: Pos2,
    playing: bool,
    opacity: f32,
    callbacks: &mut UiCallbacks,
) -> bool {
    if opacity <= 0.01 {
        return false;
    }
    let id = ui.scope_id().with("center-transport");
    let rect = Rect::from_center_size(center, Vec2::splat(88.0));
    let response = ui.interact(rect, id, Sense::click());
    let hover = super::motion(ui.ctx(), id.with("hover"), response.hovered(), 0.12);
    let press = super::motion(
        ui.ctx(),
        id.with("press"),
        response.is_pointer_button_down_on(),
        0.09,
    );
    let painter = ui.painter();
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let radius = 32.0 + hover * 2.0 - press * 1.3;
    let fill = theme::panel_alpha((170.0 + hover * 40.0) as u8);
    painter.circle_filled(center, radius, fade(fill, opacity));
    painter.circle_stroke(
        center,
        radius - 0.5,
        Stroke::new(1.0, fade(theme::edge(), opacity)),
    );

    let color = fade(theme::foreground(), opacity);
    draw_play_pause(ui, id.with("glyph"), center, 17.0, playing, color);

    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            if playing { "Pause" } else { "Play" },
        )
    });
    focus_ring(ui, &response, 16.0, opacity);
    let clicked = response.clicked();
    response.on_hover_text(if playing { "Pause" } else { "Play" });
    // A click that dismisses an open menu must not also toggle play.
    if clicked
        && !egui::Popup::is_any_open(ui.ctx())
        && ui
            .ctx()
            .memory(|memory| memory.allows_interaction(ui.layer_id()))
    {
        (callbacks.on_toggle_play)();
    }
    clicked
}

#[allow(clippy::too_many_arguments)]
pub fn bottom_bar(
    ui: &mut Ui,
    area: Rect,
    state: &PlaybackState,
    playlist: &Playlist,
    shader_preset: ShaderPreset,
    custom_speed: f64,
    opacity: f32,
    callbacks: &mut UiCallbacks,
    thumbnails: &mut Thumbnailer,
    update_version: Option<&str>,
) {
    if opacity <= 0.01 {
        return;
    }
    let painter = ui.painter().clone();
    let compact = area.width() < 460.0;
    let margin = if compact { 16.0 } else { 24.0 };
    let gap = if compact { 8.0 } else { 14.0 };
    let left = area.left() + margin;
    let right = area.right() - margin;
    // The bar slides down as the chrome fades, so hiding reads as the bar
    // leaving rather than dissolving in place. Hit rects move with the
    // paint, so clicks land where the controls are drawn.
    let slide = (1.0 - opacity) * 16.0;
    let row_y = area.bottom() - 30.0 + slide;
    let track = Rect::from_min_max(
        egui::pos2(left, area.bottom() - 78.0 + slide),
        egui::pos2(right, area.bottom() - 46.0 + slide),
    );
    seek_bar(
        ui,
        track,
        state,
        opacity,
        callbacks,
        thumbnails,
        SeekStyle::Plain,
        BarColors::theme(),
    );

    // Reserve the right-hand controls first so the time readout and chapter
    // title can shrink or drop pieces instead of painting under them.
    let show_audio = !state.audio_tracks.is_empty() && area.width() >= 560.0;
    let show_subtitles = !state.subtitle_tracks.is_empty() && area.width() >= 560.0;
    let volume_width = (if compact { 36.0 } else { 70.0 }) + 35.0;
    let mut controls_width = 32.0 + gap + 40.0 + gap + 32.0 + gap + 32.0 + gap + volume_width;
    if !playlist.is_empty() {
        controls_width += 32.0 + gap;
    }
    if show_audio {
        controls_width += 32.0 + gap;
    }
    if show_subtitles {
        controls_width += 32.0 + gap;
    }
    let text_bound = right - controls_width - 12.0;

    let position = if state.position.is_finite() {
        state.position.max(0.0)
    } else {
        0.0
    };
    let current = clock(position);
    let time_font = theme::mono(12.0);
    let shadow = fade(
        if theme::is_light() {
            Color32::from_white_alpha(150)
        } else {
            Color32::from_black_alpha(130)
        },
        opacity,
    );
    painter.text(
        egui::pos2(left, row_y + 1.0),
        Align2::LEFT_CENTER,
        &current,
        time_font.clone(),
        shadow,
    );
    let offset = painter
        .text(
            egui::pos2(left, row_y),
            Align2::LEFT_CENTER,
            current,
            time_font.clone(),
            fade(theme::foreground(), opacity),
        )
        .right();
    let mut text_edge = offset;
    if state.duration.is_finite() && state.duration > 0.0 && !compact {
        let total = format!("/ {}", clock(state.duration));
        let total_width = painter
            .layout_no_wrap(total.clone(), time_font.clone(), theme::tertiary())
            .size()
            .x;
        // The total is the first piece to go when the row is tight; the
        // controls on the right are never painted over.
        if offset + 8.0 + total_width <= text_bound {
            let total_left = offset + 8.0;
            painter.text(
                egui::pos2(total_left, row_y + 1.0),
                Align2::LEFT_CENTER,
                &total,
                time_font.clone(),
                shadow,
            );
            text_edge = painter
                .text(
                    egui::pos2(total_left, row_y),
                    Align2::LEFT_CENTER,
                    total,
                    time_font,
                    fade(theme::tertiary(), opacity),
                )
                .right();
        }
    }
    if let Some(chapter) = state.current_chapter().filter(|_| !compact) {
        let x = text_edge + 12.0;
        let max_width = text_bound - x;
        if max_width > 24.0 {
            let color = fade(theme::secondary(), opacity);
            let font = theme::sans(12.0);
            let label = fit_display_text(
                &painter,
                &format!("· {}", chapter.label()),
                font.clone(),
                color,
                max_width,
            );
            painter.text(
                egui::pos2(x, row_y),
                Align2::LEFT_CENTER,
                label,
                font,
                color,
            );
        }
    }

    let mut edge = right;
    let fullscreen = slot(
        ui,
        "fullscreen",
        "Fullscreen",
        egui::pos2(edge - 16.0, row_y),
    );
    edge -= 32.0;
    draw_slot(ui, &fullscreen, opacity);
    draw_fullscreen(
        &painter,
        fullscreen.rect.center(),
        fade(theme::foreground(), opacity),
    );
    if fullscreen.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if fullscreen.clicked() {
        (callbacks.on_fullscreen)();
    }
    fullscreen.on_hover_text("Fullscreen");

    edge -= gap;
    if !playlist.is_empty() {
        let queue = slot(ui, "queue", "Playlist", egui::pos2(edge - 16.0, row_y));
        edge -= 32.0;
        draw_slot(ui, &queue, opacity);
        draw_list(
            &painter,
            queue.rect.center(),
            fade(theme::foreground(), opacity),
        );
        if queue.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        playlist_popup(
            ui,
            &queue,
            playlist,
            shader_preset,
            callbacks,
            update_version,
        );
        queue.on_hover_text("Playlist");
        edge -= gap;
    }

    let speed_rect = Rect::from_center_size(egui::pos2(edge - 20.0, row_y), Vec2::new(40.0, 32.0));
    let speed = ui.interact(speed_rect, ui.scope_id().with("speed"), Sense::click());
    speed.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Playback speed"));
    let speed_hover = super::motion(ui.ctx(), speed.id.with("hover"), speed.hovered(), 0.12);
    if speed_hover > 0.01 {
        ui.painter().rect_filled(
            speed.rect.expand(speed_hover),
            7.0,
            fade(theme::raised(), opacity * speed_hover),
        );
    }
    if speed.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        speed.rect.center(),
        Align2::CENTER_CENTER,
        format_speed(state.speed),
        theme::mono(11.5),
        fade(theme::foreground(), opacity),
    );
    focus_ring(ui, &speed, 7.0, opacity);
    speed_popup(ui, &speed, state, custom_speed, callbacks);
    speed.on_hover_text("Playback speed");
    edge -= 40.0;
    edge -= gap;

    let loop_slot = slot(ui, "loop", "Loop", egui::pos2(edge - 16.0, row_y));
    edge -= 32.0;
    draw_slot(ui, &loop_slot, opacity);
    if loop_slot.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let loop_active = state.loop_mode != LoopMode::Off;
    draw_loop(
        &painter,
        loop_slot.rect.center(),
        loop_active,
        state.loop_mode == LoopMode::File,
        fade(
            if loop_active {
                theme::accent()
            } else {
                theme::foreground()
            },
            opacity,
        ),
    );
    loop_popup(ui, &loop_slot, state, callbacks);
    loop_slot.on_hover_text(match state.loop_mode {
        LoopMode::Off => "Loop: off",
        LoopMode::File => "Loop: file",
        LoopMode::Playlist => "Loop: playlist",
    });
    edge -= gap;

    let shuffle_slot = slot(ui, "shuffle", "Shuffle", egui::pos2(edge - 16.0, row_y));
    edge -= 32.0;
    draw_slot(ui, &shuffle_slot, opacity);
    if shuffle_slot.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    draw_shuffle(
        &painter,
        shuffle_slot.rect.center(),
        state.shuffle,
        fade(
            if state.shuffle {
                theme::accent()
            } else {
                theme::foreground()
            },
            opacity,
        ),
    );
    if shuffle_slot.clicked() {
        (callbacks.on_shuffle)(!state.shuffle);
    }
    shuffle_slot.on_hover_text(if state.shuffle {
        "Shuffle: on"
    } else {
        "Shuffle: off"
    });
    edge -= gap;

    if show_audio {
        let audio = slot(
            ui,
            "audio-track",
            "Audio track",
            egui::pos2(edge - 16.0, row_y),
        );
        edge -= 32.0;
        draw_slot(ui, &audio, opacity);
        draw_waveform(
            &painter,
            audio.rect.center(),
            fade(theme::foreground(), opacity),
        );
        if audio.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        audio_popup(ui, &audio, state, callbacks);
        audio.on_hover_text("Audio track");
        edge -= gap;
    }

    if show_subtitles {
        let subtitles = slot(ui, "subtitles", "Subtitles", egui::pos2(edge - 16.0, row_y));
        edge -= 32.0;
        draw_slot(ui, &subtitles, opacity);
        let color = fade(theme::foreground(), opacity);
        draw_cc(&painter, subtitles.rect.center(), color);
        if state.subtitles_shown() {
            painter.circle_filled(
                subtitles.rect.center() + Vec2::new(7.0, 7.0),
                2.0,
                fade(theme::accent(), opacity),
            );
        }
        if subtitles.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        subtitle_popup(ui, &subtitles, state, callbacks);
        subtitles.on_hover_text("Subtitles");
        edge -= gap;
    }

    volume(
        ui,
        edge,
        row_y,
        state,
        opacity,
        callbacks,
        compact,
        BarColors::theme(),
    );
}

pub fn format_speed(speed: f64) -> String {
    let speed = if speed.is_finite() { speed } else { 1.0 };
    let mut text = format!("{speed:.2}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    format!("{text}×")
}

pub(crate) fn speed_popup(
    ui: &mut Ui,
    response: &Response,
    state: &PlaybackState,
    custom_speed: f64,
    callbacks: &mut UiCallbacks,
) {
    let fade_in = popup_fade(ui.ctx(), response);
    egui::Popup::menu(response)
        // The custom field keeps the popup open while it is dragged or typed.
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_opacity(fade_in);
            ui.set_width(popup_width(ui, 170.0));
            let frost = frost_popup(ui);
            for speed in SPEED_STEPS {
                if menu_row(
                    ui,
                    &format_speed(speed),
                    (state.speed - speed).abs() < 0.001,
                ) {
                    (callbacks.on_speed)(speed);
                    ui.close();
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Custom");
                let mut value = if custom_speed.is_finite() {
                    custom_speed.clamp(0.25, 4.0)
                } else {
                    1.0
                };
                if ui
                    .add(
                        egui::DragValue::new(&mut value)
                            .range(0.25..=4.0)
                            .speed(0.01)
                            .fixed_decimals(2)
                            .suffix("×"),
                    )
                    .changed()
                    && value.is_finite()
                {
                    (callbacks.on_custom_speed)(value.clamp(0.25, 4.0));
                }
            });
            ui.separator();
            if menu_row(ui, "Reset", (state.speed - 1.0).abs() < 0.001) {
                (callbacks.on_speed)(1.0);
                ui.close();
            }
            frost_popup_finish(ui, frost, fade_in);
        });
}

pub(crate) fn loop_popup(
    ui: &mut Ui,
    response: &Response,
    state: &PlaybackState,
    callbacks: &mut UiCallbacks,
) {
    let fade_in = popup_fade(ui.ctx(), response);
    egui::Popup::menu(response).show(|ui| {
        ui.set_opacity(fade_in);
        ui.set_width(popup_width(ui, 180.0));
        let frost = frost_popup(ui);
        for (mode, label) in [
            (LoopMode::Off, "Off"),
            (LoopMode::File, "Loop file"),
            (LoopMode::Playlist, "Loop playlist"),
        ] {
            if menu_row(ui, label, state.loop_mode == mode) {
                (callbacks.on_loop)(mode);
                ui.close();
            }
        }
        frost_popup_finish(ui, frost, fade_in);
    });
}

/// Centre of a hover bubble, clamped inside the seek line. When the bubble
/// is wider than the line itself there is no valid clamp range, so it
/// centres on the line instead of panicking in `f32::clamp`.
fn bubble_center_x(x: f32, line: Rect, width: f32) -> f32 {
    let lo = line.left() + width / 2.0;
    let hi = line.right() - width / 2.0;
    if lo <= hi && x.is_finite() {
        x.clamp(lo, hi)
    } else {
        line.center().x
    }
}

/// Keyboard and AccessKit control for the custom sliders. Arrow keys are
/// left to the global shortcuts (they already seek / change volume), so
/// this only claims Home/End/PageUp/PageDown and screen-reader actions.
fn slider_keyboard(
    ui: &Ui,
    response: &Response,
    current: f64,
    min: f64,
    max: f64,
    step: f64,
    big_step: f64,
) -> Option<f64> {
    if !current.is_finite() || !min.is_finite() || !max.is_finite() || max <= min {
        return None;
    }
    let mut value = None;
    ui.input(|input| {
        for request in
            input.accesskit_action_requests(response.id, egui::accesskit::Action::Increment)
        {
            let _ = request;
            value = Some(current + step);
        }
        for request in
            input.accesskit_action_requests(response.id, egui::accesskit::Action::Decrement)
        {
            let _ = request;
            value = Some(current - step);
        }
        for request in
            input.accesskit_action_requests(response.id, egui::accesskit::Action::SetValue)
        {
            if let Some(egui::accesskit::ActionData::NumericValue(v)) = &request.data {
                value = Some(*v);
            }
        }
    });
    if response.has_focus() {
        let mut key_value = None;
        ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::Home) {
                key_value = Some(min);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::End) {
                key_value = Some(max);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::PageUp) {
                key_value = Some(current + big_step);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::PageDown) {
                key_value = Some(current - big_step);
            }
        });
        if key_value.is_some() {
            value = key_value;
        }
    }
    value.filter(|v| v.is_finite()).map(|v| v.clamp(min, max))
}

/// How the seek track is painted. Interaction, markers, preview bubble and
/// keyboard handling are identical for every style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeekStyle {
    Plain,
    /// Hairline at the very bottom edge (cinema).
    Thin,
    /// Chapter blocks with gaps (falls back to plain without chapters).
    Segments,
    /// Square track, markers and thumb (Omarchy).
    Flat,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn seek_bar(
    ui: &mut Ui,
    rect: Rect,
    state: &PlaybackState,
    opacity: f32,
    callbacks: &mut UiCallbacks,
    thumbnails: &mut Thumbnailer,
    style: SeekStyle,
    colors: BarColors,
) {
    let flat = matches!(style, SeekStyle::Flat);
    let id = ui.scope_id().with("seek");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let pointer = ui.input(|input| input.pointer.interact_pos());
    // A stream or broken container can report NaN/inf; treat that as
    // "no seekable duration" rather than poisoning every computation.
    let duration = if state.duration.is_finite() && state.duration > 0.0 {
        state.duration
    } else {
        0.0
    };
    let position = if state.position.is_finite() {
        state.position.max(0.0)
    } else {
        0.0
    };
    response.widget_info(|| egui::WidgetInfo::slider(true, position, "Seek"));
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 3.0));
    let active = response.hovered() || response.dragged();
    let grow = super::motion(ui.ctx(), id.with("grow"), active, 0.1);
    let height = 3.0 + grow * 2.0;
    let line = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), height));
    let painter = ui.painter();

    let scrubbing = response.dragged();
    let progress = if scrubbing {
        pointer
            .map(|p| preview_time(p.x, track, duration))
            .unwrap_or(position)
    } else {
        position
    };
    let fraction = if duration > 0.0 && progress.is_finite() {
        (progress / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let track_color = fade(colors.track, opacity);
    match style {
        SeekStyle::Segments if duration > 0.0 && state.chapters.len() > 1 => {
            let mut starts: Vec<f64> = state
                .chapters
                .iter()
                .map(|chapter| chapter.time)
                .filter(|time| time.is_finite() && *time >= 0.0 && *time < duration)
                .collect();
            starts.sort_by(|a, b| a.total_cmp(b));
            starts.dedup();
            if starts.first().is_none_or(|first| *first > 0.0) {
                starts.insert(0, 0.0);
            }
            for (index, start) in starts.iter().enumerate() {
                let end = starts.get(index + 1).copied().unwrap_or(duration);
                let x0 = line.left() + line.width() * (*start / duration) as f32;
                let x1 = line.left() + line.width() * (end / duration) as f32;
                let block = Rect::from_min_max(
                    egui::pos2(x0 + 2.0, line.center().y - 8.0 - grow * 2.0),
                    egui::pos2((x1 - 2.0).max(x0 + 4.0), line.center().y + 8.0 + grow * 2.0),
                );
                let current = position >= *start && position < end;
                let done = position >= end;
                let fill = if current {
                    theme::accent()
                } else if done {
                    theme::mix(theme::accent(), theme::surface(), 0.55)
                } else {
                    theme::raised()
                };
                painter.rect_filled(block, 5.0, fade(fill, opacity));
                if current && fraction > 0.0 {
                    let played = Rect::from_min_max(
                        block.min,
                        egui::pos2(
                            (line.left() + line.width() * fraction)
                                .clamp(block.left(), block.right()),
                            block.bottom(),
                        ),
                    );
                    painter.rect_filled(played, 5.0, fade(theme::accent_pressed(), opacity));
                }
            }
        }
        _ => {
            let radius = if flat { 0.0 } else { height / 2.0 };
            painter.rect_filled(line, radius, track_color);
            if fraction > 0.0 {
                painter.rect_filled(
                    Rect::from_min_size(line.min, Vec2::new(line.width() * fraction, height)),
                    radius,
                    fade(colors.accent, opacity),
                );
            }
        }
    }

    if duration > 0.0 {
        for chapter in &state.chapters {
            if !chapter.time.is_finite() || chapter.time <= 0.0 {
                continue;
            }
            let fraction = (chapter.time / duration).clamp(0.0, 1.0) as f32;
            let color = if Some(chapter.index) == state.chapter {
                colors.accent
            } else {
                colors.dim
            };
            painter.rect_filled(
                Rect::from_center_size(
                    egui::pos2(line.left() + line.width() * fraction, line.center().y),
                    Vec2::new(2.0, 5.0 + grow * 3.0),
                ),
                if flat { 0.0 } else { 1.0 },
                fade(color, opacity),
            );
        }
        for point in [state.loop_a, state.loop_b]
            .into_iter()
            .flatten()
            .filter(|point| point.is_finite())
        {
            let fraction = (point / duration).clamp(0.0, 1.0) as f32;
            painter.rect_filled(
                Rect::from_center_size(
                    egui::pos2(line.left() + line.width() * fraction, line.center().y),
                    Vec2::new(2.0, 11.0),
                ),
                if flat { 0.0 } else { 1.0 },
                fade(colors.accent, opacity),
            );
        }
    }

    if duration > 0.0 {
        for point in state
            .bookmark_positions
            .iter()
            .copied()
            .filter(|point| point.is_finite() && *point >= 0.0)
        {
            let fraction = (point / duration).clamp(0.0, 1.0) as f32;
            let marker = egui::pos2(line.left() + line.width() * fraction, line.center().y - 7.0);
            if flat {
                painter.rect_filled(
                    Rect::from_center_size(marker, Vec2::splat(4.0)),
                    0.0,
                    fade(colors.accent, opacity),
                );
            } else {
                painter.circle_filled(marker, 2.5, fade(colors.accent, opacity));
            }
        }
    }

    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // The thumb grows in on hover/drag and shrinks back out instead of
    // popping with the pointer.
    if grow > 0.01 {
        let thumb = egui::pos2(line.left() + line.width() * fraction, line.center().y);
        if flat {
            painter.rect_filled(
                Rect::from_center_size(thumb, Vec2::splat(6.0 + grow * 3.0)),
                0.0,
                fade(colors.fg, opacity * grow),
            );
        } else {
            painter.circle_filled(thumb, 3.5 + grow * 2.0, fade(colors.fg, opacity * grow));
        }
    }
    if active && duration > 0.0 {
        if let Some(x) = pointer.map(|p| p.x) {
            let preview = preview_time(x, track, duration);
            let title = state
                .chapter_at(preview)
                .and_then(|index| state.chapters.iter().find(|chapter| chapter.index == index))
                .map(|chapter| chapter.label());
            let color = fade(colors.fg, opacity);
            let text = match title {
                Some(title) => format!("{} · {title}", clock(preview)),
                None => clock(preview),
            };
            let texture = if state.has_video {
                state.path.as_deref().and_then(|path| {
                    thumbnails.texture(ui.ctx(), path, bucket_at(preview), duration)
                })
            } else {
                None
            };
            let texture = texture.filter(|view| {
                let size = view.blurred.size_vec2();
                size.x > 0.0 && size.y > 0.0 && size.x.is_finite() && size.y.is_finite()
            });
            if let Some(view) = texture {
                let size = view.blurred.size_vec2();
                let scale = (192.0 / size.x).min(128.0 / size.y);
                let image_size = size * scale;
                let font = theme::mono(11.0);
                let label = fit_display_text(painter, &text, font.clone(), color, image_size.x);
                let galley = painter.layout_no_wrap(label, font, color);
                let width = image_size.x + 10.0;
                let height = image_size.y + 28.0;
                let screen = ui.ctx().content_rect();
                // One stable id: moving across seconds keeps the bubble in.
                let bubble_in = super::motion(ui.ctx(), id.with("bubble"), true, 0.15);
                let sharp_in =
                    super::motion(ui.ctx(), id.with("sharp"), view.sharp.is_some(), 0.12);
                let center_y = (line.center().y - 12.0 - height / 2.0)
                    .max(screen.top() + height / 2.0 + 4.0)
                    + (1.0 - bubble_in) * 6.0;
                let bubble = Rect::from_center_size(
                    egui::pos2(bubble_center_x(x, line, width), center_y),
                    Vec2::new(width, height),
                );
                let shown = opacity * bubble_in;
                let bubble_radius = if flat { 0.0 } else { 8.0 };
                painter.rect_filled(bubble, bubble_radius, fade(colors.surface, shown));
                painter.rect_stroke(
                    bubble,
                    bubble_radius,
                    Stroke::new(1.0, fade(colors.edge, shown)),
                    egui::StrokeKind::Inside,
                );
                let image = Rect::from_min_size(
                    egui::pos2(bubble.left() + 5.0, bubble.top() + 5.0),
                    image_size,
                );
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(view.blurred.id(), image, uv, fade(Color32::WHITE, shown));
                if let Some(sharp) = view.sharp {
                    painter.image(
                        sharp.id(),
                        image,
                        uv,
                        fade(Color32::WHITE, shown * sharp_in),
                    );
                }
                painter.galley(
                    egui::pos2(
                        bubble.center().x - galley.size().x / 2.0,
                        image.bottom() + 9.0 - galley.size().y / 2.0,
                    ),
                    galley,
                    color,
                );
            } else {
                let font = theme::mono(11.0);
                let label = fit_display_text(painter, &text, font.clone(), color, 240.0);
                let galley = painter.layout_no_wrap(label, font, color);
                let width = (galley.size().x + 16.0).max(58.0);
                let bubble_in = super::motion(ui.ctx(), id.with("bubble"), true, 0.15);
                let bubble = Rect::from_center_size(
                    egui::pos2(
                        bubble_center_x(x, line, width),
                        line.center().y - 26.0 + (1.0 - bubble_in) * 6.0,
                    ),
                    Vec2::new(width, 22.0),
                );
                let shown = opacity * bubble_in;
                let bubble_radius = if flat { 0.0 } else { 7.0 };
                painter.rect_filled(bubble, bubble_radius, fade(colors.surface, shown));
                painter.rect_stroke(
                    bubble,
                    bubble_radius,
                    Stroke::new(1.0, fade(colors.edge, shown)),
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    bubble.center() - galley.size() / 2.0,
                    galley,
                    fade(colors.fg, shown),
                );
            }
        }
    }

    if !active {
        // Let the hover bubble fade state reset so the next hover animates
        // in again (and reduced motion snaps it).
        let _ = super::motion(ui.ctx(), id.with("bubble"), false, 0.15);
        let _ = super::motion(ui.ctx(), id.with("sharp"), false, 0.12);
    }

    if duration > 0.0 {
        // Remember the last drag position: releasing outside the window
        // can leave `interact_pos` empty on the drag-stopped frame.
        let last_drag_id = id.with("last-drag-x");
        if response.dragged() {
            if let Some(p) = pointer {
                ui.data_mut(|data| data.insert_temp(last_drag_id, p.x));
            }
        }
        if response.clicked() {
            if let Some(p) = pointer {
                (callbacks.on_seek)(preview_time(p.x, track, duration));
            }
        }
        if response.drag_stopped() {
            let x = pointer
                .map(|p| p.x)
                .or_else(|| ui.data(|data| data.get_temp::<f32>(last_drag_id)));
            if let Some(x) = x {
                (callbacks.on_seek)(preview_time(x, track, duration));
            }
            ui.data_mut(|data| data.remove::<f32>(last_drag_id));
        }
        if let Some(value) = slider_keyboard(ui, &response, position, 0.0, duration, 5.0, 60.0) {
            (callbacks.on_seek)(value);
        }
    }
    focus_ring_colored(
        ui,
        &response,
        if flat { 0.0 } else { 4.0 },
        opacity,
        colors.accent,
    );
}

/// Vertical seek bar for the Vertical layout: same seek semantics, rotated.
/// Bookmark and chapter markers sit beside the track.
pub(crate) fn seek_bar_vertical(
    ui: &mut Ui,
    rect: Rect,
    state: &PlaybackState,
    opacity: f32,
    callbacks: &mut UiCallbacks,
) {
    let id = ui.scope_id().with("seek-vertical");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let duration = if state.duration.is_finite() && state.duration > 0.0 {
        state.duration
    } else {
        0.0
    };
    let position = if state.position.is_finite() {
        state.position.max(0.0)
    } else {
        0.0
    };
    response.widget_info(|| egui::WidgetInfo::slider(true, position, "Seek"));
    let painter = ui.painter();
    let x = rect.center().x;
    let grow = super::motion(
        ui.ctx(),
        id.with("grow"),
        response.hovered() || response.dragged(),
        0.1,
    );
    let width = 3.0 + grow * 2.0;
    let line = Rect::from_center_size(rect.center(), Vec2::new(width, rect.height()));
    painter.rect_filled(line, width / 2.0, fade(theme::hairline_strong(), opacity));
    let fraction = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    if fraction > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(line.min, Vec2::new(width, line.height() * fraction)),
            width / 2.0,
            fade(theme::accent(), opacity),
        );
    }
    if duration > 0.0 {
        for chapter in &state.chapters {
            if !chapter.time.is_finite() || chapter.time <= 0.0 {
                continue;
            }
            let f = (chapter.time / duration).clamp(0.0, 1.0) as f32;
            painter.rect_filled(
                Rect::from_center_size(
                    egui::pos2(x, line.top() + line.height() * f),
                    Vec2::new(7.0, 2.0),
                ),
                1.0,
                fade(theme::tertiary(), opacity),
            );
        }
        for point in state
            .bookmark_positions
            .iter()
            .copied()
            .filter(|point| point.is_finite() && *point >= 0.0)
        {
            let f = (point / duration).clamp(0.0, 1.0) as f32;
            painter.circle_filled(
                egui::pos2(x - 9.0, line.top() + line.height() * f),
                2.5,
                fade(theme::accent(), opacity),
            );
        }
    }
    let thumb = egui::pos2(x, line.top() + line.height() * fraction);
    painter.circle_filled(thumb, 5.5 + grow * 2.0, fade(theme::accent(), opacity));
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if duration > 0.0 {
        let seek_at = |callbacks: &mut UiCallbacks, pointer: Option<Pos2>| {
            if let Some(p) = pointer {
                let f = ((p.y - line.top()) / line.height()).clamp(0.0, 1.0) as f64;
                (callbacks.on_seek)(f * duration);
            }
        };
        let pointer = ui.input(|input| input.pointer.interact_pos());
        if response.clicked() || response.drag_stopped() {
            seek_at(callbacks, pointer);
        }
        if let Some(value) = slider_keyboard(ui, &response, position, 0.0, duration, 5.0, 60.0) {
            (callbacks.on_seek)(value);
        }
    }
    focus_ring(ui, &response, 4.0, opacity);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn volume(
    ui: &mut Ui,
    right: f32,
    row_y: f32,
    state: &PlaybackState,
    opacity: f32,
    callbacks: &mut UiCallbacks,
    compact: bool,
    colors: BarColors,
) {
    let volume_max = if state.volume_max.is_finite() {
        state.volume_max.max(1.0)
    } else {
        100.0
    };
    let volume = if state.volume.is_finite() {
        state.volume.clamp(0.0, volume_max)
    } else {
        0.0
    };
    // Group width: 30 for the mute slot, 4 gap, then the level.
    let width = if compact { 36.0 } else { 70.0 };
    let bar = Rect::from_min_size(
        egui::pos2(right - width, row_y - 10.0),
        Vec2::new(width, 20.0),
    );
    let mute = slot(
        ui,
        "mute",
        if state.muted { "Unmute" } else { "Mute" },
        egui::pos2(right - width - 4.0 - 15.0, row_y),
    );
    let painter = ui.painter().clone();

    if mute.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if colors.square {
        if mute.hovered() || mute.is_pointer_button_down_on() {
            painter.rect_filled(mute.rect, 0.0, fade(colors.hover, opacity));
        }
        focus_ring_colored(ui, &mute, 0.0, opacity, colors.accent);
    } else {
        draw_slot(ui, &mute, opacity);
    }
    draw_speaker(
        &painter,
        mute.rect.center(),
        state.muted || volume <= 0.0,
        fade(colors.fg, opacity),
    );
    if mute.clicked() {
        (callbacks.on_mute)();
    }
    mute.on_hover_text(if state.muted { "Unmute" } else { "Mute" });

    let id = ui.scope_id().with("volume");
    let response = ui.interact(bar, id, Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::slider(true, volume, "Volume"));
    if response.hovered() && !egui::Popup::is_any_open(ui.ctx()) {
        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > 0.0 {
            (callbacks.on_volume)((volume + scroll as f64 / 10.0).clamp(0.0, volume_max));
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.clicked() || response.dragged() {
        if let Some(p) = ui.input(|input| input.pointer.interact_pos()) {
            let value = ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0) as f64 * volume_max;
            (callbacks.on_volume)(value);
        }
    }

    let grow = super::motion(
        ui.ctx(),
        id.with("grow"),
        response.hovered() || response.dragged(),
        0.1,
    );
    let height = 3.0 + grow * 1.5;
    let line = Rect::from_center_size(bar.center(), Vec2::new(bar.width(), height));
    let radius = if colors.square { 0.0 } else { height / 2.0 };
    painter.rect_filled(line, radius, fade(colors.track, opacity));
    let fraction = (volume / volume_max).clamp(0.0, 1.0) as f32;
    if fraction > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(line.min, Vec2::new(line.width() * fraction, line.height())),
            radius,
            fade(colors.fg, opacity),
        );
    }
    if grow > 0.01 {
        let x = line.left() + line.width() * fraction;
        if colors.square {
            painter.rect_filled(
                Rect::from_center_size(
                    egui::pos2(x, line.center().y),
                    Vec2::splat(6.0 + grow * 2.0),
                ),
                0.0,
                fade(colors.fg, opacity * grow),
            );
        } else {
            painter.circle_filled(
                egui::pos2(x, line.center().y),
                3.5 + grow * 1.5,
                fade(colors.fg, opacity * grow),
            );
        }
    }
    if let Some(value) = slider_keyboard(ui, &response, volume, 0.0, volume_max, 5.0, 25.0) {
        (callbacks.on_volume)(value);
    }
    focus_ring_colored(
        ui,
        &response,
        if colors.square { 0.0 } else { 4.0 },
        opacity,
        colors.accent,
    );
}

/// The device list comes from mpv; querying it every frame while a popup
/// is open is wasted work. Cache it for a couple of seconds in temp data,
/// keyed by the popup that asked, and drop it when that popup closes.
fn cached_audio_devices(
    ui: &Ui,
    cache_id: egui::Id,
    callbacks: &mut UiCallbacks,
) -> Vec<crate::state::AudioDevice> {
    let cached = ui.data(|data| {
        data.get_temp::<(std::time::Instant, Vec<crate::state::AudioDevice>)>(cache_id)
    });
    if let Some((fetched, devices)) = cached {
        if fetched.elapsed() < std::time::Duration::from_secs(2) {
            return devices;
        }
    }
    let devices = (callbacks.on_audio_devices)();
    ui.data_mut(|data| data.insert_temp(cache_id, (std::time::Instant::now(), devices.clone())));
    devices
}

pub(crate) fn audio_popup(
    ui: &mut Ui,
    response: &Response,
    state: &PlaybackState,
    callbacks: &mut UiCallbacks,
) {
    let cache_id = egui::Popup::default_response_id(response).with("audio-devices");
    if !egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(response)) {
        ui.data_mut(|data| {
            data.remove::<(std::time::Instant, Vec<crate::state::AudioDevice>)>(cache_id)
        });
    }
    let fade_in = popup_fade(ui.ctx(), response);
    egui::Popup::menu(response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_opacity(fade_in);
            ui.set_width(popup_width(ui, 280.0));
            let frost = frost_popup(ui);
            section(ui, "Audio");
            // Many-track files must not push the popup off a short window.
            let tracks_height = (ui.ctx().content_rect().height() * 0.32).clamp(78.0, 234.0);
            egui::ScrollArea::vertical()
                .id_salt("audio-tracks")
                .max_height(tracks_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if menu_row(ui, "No audio", state.audio_id.is_none()) {
                        (callbacks.on_track)("audio", 0);
                        ui.close();
                    }
                    for track in &state.audio_tracks {
                        if menu_row(ui, &track.label(), state.audio_id == Some(track.id)) {
                            (callbacks.on_track)("audio", track.id);
                            ui.close();
                        }
                    }
                });
            ui.separator();
            if menu_row(ui, "Load external audio…", false) {
                (callbacks.on_external_audio)();
                ui.close();
            }
            ui.separator();
            section(ui, "Output device");
            let devices = cached_audio_devices(ui, cache_id, callbacks);
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() * 0.4).clamp(90.0, 280.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for device in devices {
                        if menu_row(ui, device.label(), state.audio_device == device.name) {
                            (callbacks.on_audio_device)(device.name);
                            ui.close();
                        }
                    }
                });
            frost_popup_finish(ui, frost, fade_in);
        });
}

pub(crate) fn subtitle_popup(
    ui: &mut Ui,
    response: &Response,
    state: &PlaybackState,
    callbacks: &mut UiCallbacks,
) {
    let fade_in = popup_fade(ui.ctx(), response);
    egui::Popup::menu(response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_opacity(fade_in);
            ui.set_width(popup_width(ui, 260.0));
            let frost = frost_popup(ui);
            section(ui, "Subtitles");
            let tracks_height = (ui.ctx().content_rect().height() * 0.32).clamp(78.0, 234.0);
            egui::ScrollArea::vertical()
                .id_salt("subtitle-tracks")
                .max_height(tracks_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if menu_row(ui, "No subtitles", state.subtitle_id.is_none()) {
                        (callbacks.on_track)("sub", 0);
                        ui.close();
                    }
                    for track in &state.subtitle_tracks {
                        if menu_row(ui, &track.label(), state.subtitle_id == Some(track.id)) {
                            (callbacks.on_track)("sub", track.id);
                            ui.close();
                        }
                    }
                });
            ui.separator();
            let mut style = state.subtitle_style.clone();
            let mut changed = false;
            changed |= style_slider(ui, "Size", &mut style.scale, 0.5..=2.0, 2);
            let mut position = style.position;
            if style_slider(ui, "Position", &mut position, 0..=100, 0) {
                style.position = position;
                changed = true;
            }
            let mut opacity = style.background_opacity;
            if style_slider(ui, "Background", &mut opacity, 0..=100, 0) {
                style.background_opacity = opacity;
                changed = true;
            }
            if changed {
                (callbacks.on_subtitle_style)(style.clone());
            }
            if menu_row(ui, "Reset subtitles", style == SubtitleStyle::default()) {
                (callbacks.on_subtitle_style)(SubtitleStyle::default());
            }
            frost_popup_finish(ui, frost, fade_in);
        });
}

/// Audio and subtitle choices for the surface menu; the footer buttons hide
/// on narrow windows.
pub fn track_menus(ui: &mut Ui, state: &PlaybackState, callbacks: &mut UiCallbacks) {
    let devices = cached_audio_devices(ui, ui.scope_id().with("surface-audio-devices"), callbacks);
    submenu_row(ui, "Audio track", false, |ui| {
        ui.set_width(popup_width(ui, 240.0));
        if menu_row(ui, "No audio", state.audio_id.is_none()) {
            (callbacks.on_track)("audio", 0);
            ui.close();
        }
        for track in &state.audio_tracks {
            if menu_row(ui, &track.label(), state.audio_id == Some(track.id)) {
                (callbacks.on_track)("audio", track.id);
                ui.close();
            }
        }
        ui.separator();
        if menu_row(ui, "Load external audio…", false) {
            (callbacks.on_external_audio)();
            ui.close();
        }
        ui.separator();
        let devices = devices.clone();
        submenu_row(ui, "Output device", false, |ui| {
            ui.set_width(popup_width(ui, 260.0));
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() * 0.4).clamp(90.0, 280.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for device in devices {
                        if menu_row(ui, device.label(), state.audio_device == device.name) {
                            (callbacks.on_audio_device)(device.name);
                            ui.close();
                        }
                    }
                });
        });
    });
    submenu_row(ui, "Subtitles", false, |ui| {
        ui.set_width(popup_width(ui, 240.0));
        if menu_row(ui, "No subtitles", state.subtitle_id.is_none()) {
            (callbacks.on_track)("sub", 0);
            ui.close();
        }
        for track in &state.subtitle_tracks {
            if menu_row(ui, &track.label(), state.subtitle_id == Some(track.id)) {
                (callbacks.on_track)("sub", track.id);
                ui.close();
            }
        }
    });
}

fn style_slider<Num: egui::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut Num,
    range: std::ops::RangeInclusive<Num>,
    max_decimals: usize,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(theme::sans(11.5))
                .color(theme::secondary()),
        );
        ui.add(egui::Slider::new(value, range).max_decimals(max_decimals))
            .changed()
    })
    .inner
}

pub(crate) fn slot(ui: &mut Ui, id: &str, label: &str, center: Pos2) -> Response {
    let response = ui.interact(
        Rect::from_center_size(center, Vec2::splat(32.0)),
        ui.scope_id().with(id),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    response
}

/// Hover factor (0..1) for a slot button, for callers that also want to
/// scale the glyph they draw over the wash.
pub(crate) fn slot_hover(ui: &Ui, response: &Response) -> f32 {
    super::motion(
        ui.ctx(),
        response.id.with("slot-hover"),
        response.hovered(),
        0.12,
    )
}

/// Press factor (0..1) for a slot button.
pub(crate) fn slot_press(ui: &Ui, response: &Response) -> f32 {
    super::motion(
        ui.ctx(),
        response.id.with("slot-press"),
        response.is_pointer_button_down_on(),
        0.09,
    )
}

pub(crate) fn draw_slot(ui: &Ui, response: &Response, opacity: f32) {
    let hover = slot_hover(ui, response);
    let press = slot_press(ui, response);
    if hover > 0.01 {
        // The wash grows out from the glyph and dips under a press; the
        // 32px hit rect never changes, so clicks are unaffected.
        ui.painter().circle_filled(
            response.rect.center(),
            11.0 + hover * 4.0 - press * 1.5,
            fade(theme::hover_wash(), opacity * hover),
        );
    }
    focus_ring(ui, response, 8.0, opacity);
}

/// Case-insensitive file-name match for the playlist filter. `query` is
/// already lowercased. The ASCII fast path avoids lowercasing every row
/// name on every frame; non-ASCII names fall back to Unicode lowering.
fn matches_query(name: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if name.is_ascii() && query.is_ascii() {
        let (name, query) = (name.as_bytes(), query.as_bytes());
        query.len() <= name.len()
            && name
                .windows(query.len())
                .any(|window| window.eq_ignore_ascii_case(query))
    } else {
        name.to_lowercase().contains(query)
    }
}

pub(crate) fn playlist_popup(
    ui: &mut Ui,
    response: &Response,
    playlist: &Playlist,
    shader_preset: ShaderPreset,
    callbacks: &mut UiCallbacks,
    update_version: Option<&str>,
) {
    let popup_id = egui::Popup::default_response_id(response);
    let filter_id = popup_id.with("filter");
    let drag_id = popup_id.with("drag");
    if !egui::Popup::is_id_open(ui.ctx(), popup_id) {
        ui.data_mut(|data| {
            data.remove::<String>(filter_id);
            // A popup closed mid-drag must not resurrect the drag (and its
            // stale indices) on the next open.
            data.remove::<(usize, Option<usize>)>(drag_id);
        });
    }
    let fade_in = popup_fade(ui.ctx(), response);
    egui::Popup::menu(response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_opacity(fade_in);
            ui.set_width(popup_width(ui, 310.0));
            let frost = frost_popup(ui);
            let stored = ui.data(|data| data.get_temp::<String>(filter_id));
            let first_frame = stored.is_none();
            let mut filter = stored.unwrap_or_default();
            if !playlist.is_empty() {
                ui.add_space(2.0);
                let mut edit = None;
                egui::Frame::new()
                    .fill(theme::sunken())
                    .stroke(egui::Stroke::new(1.0, theme::hairline()))
                    .corner_radius(egui::CornerRadius::same(theme::radius().round() as u8))
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (icon, _) =
                                ui.allocate_exact_size(egui::Vec2::splat(13.0), Sense::hover());
                            draw_search(ui.painter(), icon.center(), theme::tertiary());
                            edit = Some(
                                ui.add(
                                    egui::TextEdit::singleline(&mut filter)
                                        .hint_text("Filter playlist…")
                                        .frame(egui::Frame::NONE)
                                        .desired_width(f32::INFINITY),
                                ),
                            );
                        });
                    });
                if first_frame {
                    if let Some(edit) = &edit {
                        edit.request_focus();
                    }
                }
                ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
                ui.add_space(6.0);
            }
            let query = filter.trim().to_lowercase();
            let mut shown = 0;
            let mut drag = ui
                .data(|data| data.get_temp::<(usize, Option<usize>)>(drag_id))
                .filter(|(from, _)| *from < playlist.len());
            let pointer = ui.ctx().pointer_interact_pos();
            let mut stopped = false;
            egui::ScrollArea::vertical()
                // Leave room for the filter field and the menu rows below
                // the list so the popup stays inside short windows.
                .max_height((ui.ctx().content_rect().height() - 300.0).clamp(52.0, 300.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (index, path) in playlist.entries().iter().enumerate() {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy())
                            .unwrap_or_else(|| "?".into());
                        if !matches_query(&name, &query) {
                            continue;
                        }
                        shown += 1;
                        let selected = playlist.current() == Some(path.as_path());
                        let (rect, row) =
                            ui.allocate_exact_size(Vec2::new(310.0, 30.0), Sense::click_and_drag());
                        let remove_rect = Rect::from_center_size(
                            egui::pos2(rect.right() - 16.0, rect.center().y),
                            Vec2::splat(22.0),
                        );
                        let remove = ui.interact(
                            remove_rect,
                            ui.scope_id().with(("remove", index)),
                            Sense::click(),
                        );
                        row.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, &*name)
                        });
                        remove.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                format!("Remove {name}"),
                            )
                        });
                        if row.drag_started() {
                            drag = Some((index, Some(index)));
                        }
                        if let Some((from, _)) = drag {
                            if pointer.is_some_and(|pos| rect.contains(pos)) {
                                drag = Some((from, Some(index)));
                            }
                        }
                        stopped |= row.drag_stopped();
                        let dragging = drag.is_some_and(|(from, _)| from == index);
                        let hovered = (row.hovered() || remove.hovered()) && !dragging;
                        if selected {
                            let fill = if hovered {
                                theme::accent_hover()
                            } else {
                                theme::accent()
                            };
                            ui.painter().rect_filled(rect, theme::radius_sm(), fill);
                        } else if hovered {
                            ui.painter()
                                .rect_filled(rect, theme::radius_sm(), theme::raised());
                        }
                        if hovered {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        ui.painter().text(
                            egui::pos2(rect.left() + 22.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            short_display(&name, 36),
                            theme::sans(12.0),
                            if dragging {
                                theme::tertiary()
                            } else if selected {
                                theme::background()
                            } else {
                                theme::secondary()
                            },
                        );
                        if let Some((from, Some(to))) = drag {
                            if to == index && from != index {
                                let y = if from > index {
                                    rect.top()
                                } else {
                                    rect.bottom()
                                };
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(rect.left() + 4.0, y),
                                        egui::pos2(rect.right() - 28.0, y),
                                    ],
                                    egui::Stroke::new(2.0, theme::accent()),
                                );
                            }
                        }
                        // Always paint the remove affordance (faint when
                        // idle) so its click target is never invisible.
                        draw_close(
                            ui.painter(),
                            remove_rect.center(),
                            if selected {
                                fade(theme::background(), if hovered { 1.0 } else { 0.45 })
                            } else if hovered {
                                theme::secondary()
                            } else {
                                fade(theme::tertiary(), 0.55)
                            },
                        );
                        if remove.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let row = if name.chars().count() > 36 {
                            row.on_hover_text(display_text(&name).into_owned())
                        } else {
                            row
                        };
                        if remove.clicked() {
                            (callbacks.on_playlist_remove)(index);
                        } else if row.clicked() {
                            (callbacks.on_playlist_select)(index);
                            ui.close();
                        }
                    }
                    if shown == 0 && !playlist.is_empty() {
                        ui.label(
                            egui::RichText::new("No matches.")
                                .font(theme::sans(12.0))
                                .color(theme::tertiary()),
                        );
                    }
                    let released = ui.input(|input| input.pointer.any_released());
                    if let Some((from, to)) = drag {
                        if stopped || released {
                            if let Some(to) = to {
                                if from != to {
                                    (callbacks.on_playlist_move)(from, to);
                                }
                            }
                            drag = None;
                        }
                    }
                });
            ui.data_mut(|data| {
                if let Some(value) = drag {
                    data.insert_temp(drag_id, value);
                } else {
                    data.remove::<(usize, Option<usize>)>(drag_id);
                }
            });
            if !playlist.is_empty() {
                ui.separator();
                if menu_row(ui, "Export playlist…", false) {
                    (callbacks.on_playlist_export)();
                    ui.close();
                }
            }
            ui.separator();
            submenu_row(ui, "Shaders", false, |ui| {
                shader_menu(ui, shader_preset, &mut *callbacks.on_shader_preset);
            });
            if menu_row(ui, "Playback profiles…", false) {
                (callbacks.on_profiles)();
                ui.close();
            }
            if menu_row(
                ui,
                if cfg!(windows) {
                    "Choose default apps…"
                } else {
                    "Set as default player…"
                },
                false,
            ) {
                (callbacks.on_set_default)();
                ui.close();
            }
            if menu_row(ui, "Settings…", false) {
                (callbacks.on_settings)();
                ui.close();
            }
            if menu_row(ui, "Shortcuts…", false) {
                (callbacks.on_shortcuts)();
                ui.close();
            }
            if let Some(version) = update_version {
                ui.separator();
                if menu_row(ui, &format!("Update to v{version}…"), false) {
                    (callbacks.on_install_update)();
                    ui.close();
                }
            }
            ui.separator();
            if menu_row(ui, "About Cerium", false) {
                (callbacks.on_about)();
                ui.close();
            }
            frost_popup_finish(ui, frost, fade_in);
        });
}

fn section(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .font(theme::sans(10.5))
            .color(theme::tertiary()),
    );
    ui.add_space(2.0);
}

pub fn shader_menu(ui: &mut Ui, current: ShaderPreset, callback: &mut dyn FnMut(ShaderPreset)) {
    ui.set_width(popup_width(ui, 200.0));
    ui.spacing_mut().button_padding = egui::vec2(20.0, 4.0);
    for preset in ShaderPreset::ALL {
        if menu_row(ui, preset.label(), current == preset) {
            callback(preset);
            ui.close();
        }
    }
}

fn menu_row_at(ui: &mut Ui, label: &str, selected: bool, submenu: bool) -> Response {
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItem, true, selected, label));
    let hover = super::motion(ui.ctx(), response.id.with("hover"), response.hovered(), 0.1);
    let press = super::motion(
        ui.ctx(),
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        0.09,
    );
    let rect = rect.shrink(press);
    if selected {
        let fill = theme::mix(theme::accent(), theme::accent_hover(), hover);
        ui.painter().rect_filled(rect, theme::radius_sm(), fill);
    } else if hover > 0.01 {
        ui.painter()
            .rect_filled(rect, theme::radius_sm(), fade(theme::raised(), hover));
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let color = if selected {
        theme::background()
    } else {
        theme::secondary()
    };
    ui.painter().text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        short_display(label, 38),
        theme::sans(12.0),
        color,
    );
    focus_ring(ui, &response, theme::radius_sm(), 1.0);
    if label.chars().count() > 38 {
        response = response.on_hover_text(display_text(label).into_owned());
    }
    if submenu {
        let center = egui::pos2(rect.right() - 20.0, rect.center().y);
        let stroke = Stroke::new(1.3, color);
        ui.painter().line_segment(
            [center + Vec2::new(-2.0, -3.5), center + Vec2::new(1.5, 0.0)],
            stroke,
        );
        ui.painter().line_segment(
            [center + Vec2::new(1.5, 0.0), center + Vec2::new(-2.0, 3.5)],
            stroke,
        );
    }
    response
}

pub fn menu_row(ui: &mut Ui, label: &str, selected: bool) -> bool {
    menu_row_at(ui, label, selected, false).clicked()
}

pub fn submenu_row(ui: &mut Ui, label: &str, selected: bool, add_contents: impl FnOnce(&mut Ui)) {
    let response = menu_row_at(ui, label, selected, true);
    egui::menu::SubMenu::new().show(ui, &response, |ui| {
        let frost = frost_popup(ui);
        add_contents(ui);
        frost_popup_finish(ui, frost, 1.0);
    });
}

pub fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut value: String = text.chars().take(max.saturating_sub(1)).collect();
    value.push('…');
    value
}

/// Truncate logical text first, then reorder for display. Truncating after
/// `display_text` would cut the *start* of an RTL string (it sits on the
/// right in visual order) and put the ellipsis on the wrong side.
pub fn short_display(text: &str, max: usize) -> String {
    display_text(&short(text, max)).into_owned()
}

/// Shorten to the width the chrome can actually give it.
pub fn fit_text(
    painter: &Painter,
    text: String,
    font: egui::FontId,
    color: Color32,
    max_width: f32,
) -> String {
    if painter
        .layout_no_wrap(text.clone(), font.clone(), color)
        .size()
        .x
        <= max_width
    {
        return text;
    }
    if !max_width.is_finite() || max_width <= 0.0 {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let fits = |end: usize| {
        let mut candidate: String = chars[..end].iter().collect();
        candidate.push('…');
        painter
            .layout_no_wrap(candidate, font.clone(), color)
            .size()
            .x
            <= max_width
    };
    // Binary search the longest prefix that fits instead of laying out
    // every prefix length on every frame.
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 && !fits(0) {
        return String::new();
    }
    let mut value: String = chars[..lo].iter().collect();
    value.push('…');
    value
}

/// Like `fit_text`, but the input is logical text: truncation happens
/// before RTL reordering so the beginning of the string survives.
pub fn fit_display_text(
    painter: &Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_width: f32,
) -> String {
    if !max_width.is_finite() || max_width <= 0.0 {
        return String::new();
    }
    let full = display_text(text);
    if painter
        .layout_no_wrap(full.clone().into_owned(), font.clone(), color)
        .size()
        .x
        <= max_width
    {
        return full.into_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let candidate = |end: usize| {
        let mut logical: String = chars[..end].iter().collect();
        logical.push('…');
        display_text(&logical).into_owned()
    };
    let fits = |end: usize| {
        painter
            .layout_no_wrap(candidate(end), font.clone(), color)
            .size()
            .x
            <= max_width
    };
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 && !fits(0) {
        return String::new();
    }
    candidate(lo)
}

fn preview_time(x: f32, rect: Rect, duration: f64) -> f64 {
    if rect.width() <= 1.0 || !x.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    (((x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * duration).clamp(0.0, duration)
}

pub(crate) fn draw_play(painter: &Painter, center: Pos2, height: f32, color: Color32) {
    let half = height / 2.0;
    painter.add(Shape::convex_polygon(
        vec![
            center + Vec2::new(-half * 0.72, -half),
            center + Vec2::new(-half * 0.72, half),
            center + Vec2::new(half, 0.0),
        ],
        color,
        Stroke::NONE,
    ));
}

/// Play/pause glyph that morphs instead of cutting: the pause bars converge
/// and shrink while the play triangle scales up through them (and back).
/// Layouts with their own transport button can adopt this by passing a
/// stable `id`; the animation state lives in egui temp data.
pub(crate) fn draw_play_pause(
    ui: &Ui,
    id: egui::Id,
    center: Pos2,
    height: f32,
    playing: bool,
    color: Color32,
) {
    // 1.0 = pause bars, 0.0 = play triangle.
    let t = super::motion(ui.ctx(), id, playing, 0.18);
    let painter = ui.painter();
    if t > 0.01 {
        let bar = Vec2::new(1.5 + 2.5 * t, height * (0.72 + 0.28 * t));
        for side in [-1.0, 1.0] {
            painter.rect_filled(
                Rect::from_center_size(center + Vec2::new(side * 4.5 * t, 0.0), bar),
                1.5,
                fade(color, t),
            );
        }
    }
    if t < 0.99 {
        let scale = 0.82 + 0.18 * (1.0 - t);
        draw_play(
            painter,
            center + Vec2::new(1.0, 0.0),
            height * 1.06 * scale,
            fade(color, 1.0 - t),
        );
    }
}

pub(crate) fn draw_pause(painter: &Painter, center: Pos2, height: f32, color: Color32) {
    let bar = Vec2::new(4.0, height);
    painter.rect_filled(
        Rect::from_center_size(center + Vec2::new(-4.5, 0.0), bar),
        1.5,
        color,
    );
    painter.rect_filled(
        Rect::from_center_size(center + Vec2::new(4.5, 0.0), bar),
        1.5,
        color,
    );
}

pub(crate) fn draw_speaker(painter: &Painter, center: Pos2, muted: bool, color: Color32) {
    let body = vec![
        center + Vec2::new(-8.0, -3.0),
        center + Vec2::new(-4.0, -3.0),
        center + Vec2::new(1.0, -7.0),
        center + Vec2::new(1.0, 7.0),
        center + Vec2::new(-4.0, 3.0),
        center + Vec2::new(-8.0, 3.0),
    ];
    painter.add(Shape::convex_polygon(body, color, Stroke::NONE));
    if muted {
        painter.line_segment(
            [center + Vec2::new(4.0, -4.0), center + Vec2::new(10.0, 4.0)],
            Stroke::new(1.5, color),
        );
    } else {
        painter.add(Shape::line(
            arc(center + Vec2::new(3.0, 0.0), 5.0, -0.7, 0.7),
            Stroke::new(1.4, color),
        ));
        painter.add(Shape::line(
            arc(center + Vec2::new(3.0, 0.0), 9.0, -0.6, 0.6),
            Stroke::new(1.4, color),
        ));
    }
}

pub(crate) fn draw_waveform(painter: &Painter, center: Pos2, color: Color32) {
    for (offset, height) in [
        (-6.0, 6.0),
        (-3.0, 12.0),
        (0.0, 8.0),
        (3.0, 14.0),
        (6.0, 6.0),
    ] {
        painter.line_segment(
            [
                center + Vec2::new(offset, -height / 2.0),
                center + Vec2::new(offset, height / 2.0),
            ],
            Stroke::new(1.5, color),
        );
    }
}

pub(crate) fn draw_fullscreen(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let p = 7.0;
    let l = 4.0;
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = center + Vec2::new(sx * p, sy * p);
        painter.line_segment([corner, corner - Vec2::new(sx * l, 0.0)], stroke);
        painter.line_segment([corner, corner - Vec2::new(0.0, sy * l)], stroke);
    }
}

pub(crate) fn draw_loop(painter: &Painter, center: Pos2, active: bool, file: bool, color: Color32) {
    // Circular two-arrow repeat from the supplied SVG.
    let texture = loop_texture(painter.ctx());
    let rect = Rect::from_center_size(center, Vec2::splat(16.0));
    painter.image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        color,
    );

    if file {
        painter.text(
            center + Vec2::new(7.0, 6.0),
            Align2::CENTER_CENTER,
            "1",
            theme::mono(9.0),
            color,
        );
    } else if active {
        painter.circle_filled(center + Vec2::new(7.0, 7.0), 2.0, color);
    }
}

const LOOP_ICON: &[u8] = include_bytes!("../../assets/icons/loop-circular.png");

fn loop_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::unique("cerium-loop-icon");
    if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let image = image::load_from_memory(LOOP_ICON)
        .expect("bundled loop icon must decode")
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let texture = ctx.load_texture(
        "cerium-loop-icon",
        egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    texture
}

pub(crate) fn draw_cc(painter: &Painter, center: Pos2, color: Color32) {
    painter.text(center, Align2::CENTER_CENTER, "CC", theme::mono(9.5), color);
}

pub(crate) fn draw_shuffle(painter: &Painter, center: Pos2, active: bool, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    for from_y in [-4.0, 4.0] {
        let from = center + Vec2::new(-6.0, from_y);
        let to = center + Vec2::new(6.0, -from_y);
        painter.line_segment([from, to], stroke);
        for back_y in [-2.5, 2.5] {
            painter.line_segment([to, to + Vec2::new(-3.5, back_y)], stroke);
        }
    }
    if active {
        painter.circle_filled(center + Vec2::new(7.0, 7.0), 2.0, color);
    }
}

pub(crate) fn draw_list(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    for offset in [-4.5, 0.0, 4.5] {
        painter.line_segment(
            [
                center + Vec2::new(-6.0, offset),
                center + Vec2::new(6.0, offset),
            ],
            stroke,
        );
    }
}

pub(super) fn draw_close(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    painter.line_segment(
        [center + Vec2::new(-4.0, -4.0), center + Vec2::new(4.0, 4.0)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(4.0, -4.0), center + Vec2::new(-4.0, 4.0)],
        stroke,
    );
}

pub(super) fn draw_search(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    painter.circle_stroke(center + Vec2::new(-1.0, -1.0), 4.2, stroke);
    painter.line_segment(
        [center + Vec2::new(2.2, 2.2), center + Vec2::new(5.5, 5.5)],
        stroke,
    );
}

fn arc(center: Pos2, radius: f32, start: f32, end: f32) -> Vec<Pos2> {
    (0..=8)
        .map(|step| {
            let angle = start + (end - start) * step as f32 / 8.0;
            center + Vec2::new(angle.cos() * radius, angle.sin() * radius)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_time_maps_pointer_to_duration() {
        let rect = Rect::from_min_size(egui::pos2(10.0, 0.0), egui::vec2(100.0, 10.0));
        assert_eq!(preview_time(60.0, rect, 120.0), 60.0);
        assert_eq!(preview_time(0.0, rect, 120.0), 0.0);
    }

    #[test]
    fn speed_labels_are_short_and_exact() {
        assert_eq!(format_speed(1.0), "1×");
        assert_eq!(format_speed(1.25), "1.25×");
        assert_eq!(format_speed(0.5), "0.5×");
        assert_eq!(format_speed(0.25), "0.25×");
    }

    #[test]
    fn long_track_names_are_shortened() {
        assert_eq!(short("short", 10), "short");
        assert!(short("a very long track title", 10).ends_with('…'));
    }

    #[test]
    fn preview_time_rejects_non_finite_input() {
        let rect = Rect::from_min_size(egui::pos2(10.0, 0.0), egui::vec2(100.0, 10.0));
        assert_eq!(preview_time(60.0, rect, f64::INFINITY), 0.0);
        assert_eq!(preview_time(60.0, rect, f64::NAN), 0.0);
        assert_eq!(preview_time(f32::NAN, rect, 120.0), 0.0);
        assert_eq!(preview_time(10.0, rect, 120.0), 0.0);
        assert_eq!(preview_time(110.0, rect, 120.0), 120.0);
    }

    #[test]
    fn bubble_centre_never_panics_on_narrow_lines() {
        let line = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(120.0, 3.0));
        // Bubble wider than the line: centre instead of clamping.
        assert_eq!(bubble_center_x(10.0, line, 256.0), 60.0);
        assert_eq!(bubble_center_x(f32::NAN, line, 60.0), 60.0);
        let wide = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 3.0));
        assert_eq!(bubble_center_x(10.0, wide, 100.0), 50.0);
        assert_eq!(bubble_center_x(390.0, wide, 100.0), 350.0);
        assert_eq!(bubble_center_x(200.0, wide, 100.0), 200.0);
    }

    #[test]
    fn rtl_truncation_keeps_the_start_of_the_text() {
        // Logical truncation keeps the first words; the ellipsis ends up
        // on the left in visual order.
        let shown = short_display("فیلم آزمایشی خیلی طولانی", 8);
        assert!(shown.contains('…'), "got {shown}");
        assert!(shown.contains("فیلم"), "start of text lost: {shown}");
        assert_eq!(short_display("clip.mp4", 36), "clip.mp4");
    }

    #[test]
    fn popup_width_fits_the_minimum_window() {
        assert_eq!(popup_width_for(360.0, 310.0), 310.0);
        assert_eq!(popup_width_for(320.0, 310.0), 296.0);
        assert_eq!(popup_width_for(1280.0, 170.0), 170.0);
        assert_eq!(popup_width_for(100.0, 310.0), 160.0);
    }

    #[test]
    fn playlist_filter_matches_case_insensitively() {
        assert!(matches_query("Clip.MP4", ""));
        assert!(matches_query("Clip.MP4", "clip"));
        assert!(matches_query("Clip.MP4", "p.m"));
        assert!(!matches_query("Clip.MP4", "other"));
        assert!(matches_query("فیلم.MP4", "فیلم"));
        assert!(!matches_query("ab", "abc"));
    }
}
