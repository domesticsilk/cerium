//! Player chrome layouts. Every layout arranges the same controls
//! (transport, seek with bookmark/chapter markers, time, volume, speed,
//! track menus, playlist, fullscreen, title) and renders in dark and
//! light appearance through the theme palette. Minimal layouts keep
//! secondary actions reachable from the surface menu and keyboard.

pub mod bars;
pub mod panels;
pub mod rails;

use egui::{Align2, Color32, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::controls::{self, fade};
use super::{theme, UiCallbacks};
use crate::playlist::Playlist;
use crate::settings::{PlayerLayout, ShaderPreset};
use crate::state::{LoopMode, PlaybackState};
use crate::thumbs::Thumbnailer;
use crate::time::clock;

/// Everything a layout needs for one frame. Borrowed; no per-frame clones
/// beyond the title string the root already fitted.
pub struct LayoutCtx<'a> {
    pub area: Rect,
    pub state: &'a PlaybackState,
    pub playlist: &'a Playlist,
    pub shader_preset: ShaderPreset,
    pub custom_speed: f64,
    pub opacity: f32,
    pub thumbnails: &'a mut Thumbnailer,
    pub update_version: Option<&'a str>,
    pub title: &'a str,
    pub fullscreen: bool,
}

/// Draw the chrome for `layout`. Classic is handled by the root (existing
/// bottom bar); this covers every other layout.
pub fn chrome(
    ui: &mut Ui,
    layout: PlayerLayout,
    ctx: &mut LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    if ctx.opacity <= 0.01 {
        return;
    }
    match layout {
        PlayerLayout::Classic => {}
        PlayerLayout::Island => panels::island(ui, ctx, callbacks),
        PlayerLayout::Glass => panels::glass(ui, ctx, callbacks),
        PlayerLayout::Macos => panels::macos(ui, ctx, callbacks),
        PlayerLayout::Fluent => panels::fluent(ui, ctx, callbacks),
        PlayerLayout::MiniCard => panels::mini_card(ui, ctx, callbacks),
        PlayerLayout::Ambient => panels::ambient(ui, ctx, callbacks),
        PlayerLayout::Cinema => bars::cinema(ui, ctx, callbacks),
        PlayerLayout::TopDeck => bars::top_deck(ui, ctx, callbacks),
        PlayerLayout::Chapters => bars::chapters(ui, ctx, callbacks),
        PlayerLayout::Tv => bars::tv(ui, ctx, callbacks),
        PlayerLayout::Omarchy => bars::omarchy(ui, ctx, callbacks),
        PlayerLayout::Rail => rails::rail(ui, ctx, callbacks),
        PlayerLayout::Vertical => rails::vertical(ui, ctx, callbacks),
        PlayerLayout::CenterCluster => rails::center_cluster(ui, ctx, callbacks),
    }
}

/// Whether the root should draw the classic centre transport for this
/// layout (layouts with their own play button return false).
pub fn wants_center_transport(layout: PlayerLayout) -> bool {
    matches!(
        layout,
        PlayerLayout::Classic | PlayerLayout::Cinema | PlayerLayout::Glass
    )
}

/// Whether the root draws the top-left title (layouts that place their own
/// title return false).
pub fn wants_root_title(layout: PlayerLayout) -> bool {
    matches!(
        layout,
        PlayerLayout::Classic
            | PlayerLayout::Island
            | PlayerLayout::Cinema
            | PlayerLayout::Glass
            | PlayerLayout::Ambient
            | PlayerLayout::Chapters
            | PlayerLayout::CenterCluster
            | PlayerLayout::Rail
            | PlayerLayout::Vertical
    )
}

/// Translucent floating panel with hairline edge.
pub(crate) fn panel(ui: &Ui, rect: Rect, radius: f32, alpha: u8, opacity: f32) {
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fade(theme::panel_alpha(alpha), opacity));
    theme::frost(painter, rect, radius, opacity, 0.0);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, fade(theme::edge(), opacity)),
        StrokeKind::Inside,
    );
}

/// Icon slot button (32pt) with hover wash and focus ring.
pub(crate) fn icon_button(
    ui: &mut Ui,
    id: &str,
    label: &str,
    center: Pos2,
    opacity: f32,
) -> Response {
    let response = controls::slot(ui, id, label, center);
    controls::draw_slot(ui, &response, opacity);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clone().on_hover_text(label);
    response
}

/// Play/pause button drawn at `center` inside a `size` hit rect.
#[allow(clippy::too_many_arguments)]
pub(crate) fn play_button(
    ui: &mut Ui,
    id: &str,
    center: Pos2,
    size: f32,
    icon_height: f32,
    color: Color32,
    opacity: f32,
    callbacks: &mut UiCallbacks,
    playing: bool,
) -> Response {
    let response = ui.interact(
        Rect::from_center_size(center, Vec2::splat(size)),
        ui.scope_id().with(id),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            if playing { "Pause" } else { "Play" },
        )
    });
    if response.hovered() {
        ui.painter()
            .circle_filled(center, size / 2.0, fade(theme::hover_wash(), opacity));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hover = controls::slot_hover(ui, &response);
    controls::draw_play_pause(
        ui,
        ui.scope_id().with(id).with("morph"),
        center,
        icon_height * (1.0 + 0.10 * hover),
        playing,
        fade(color, opacity),
    );
    controls::focus_ring(ui, &response, size / 2.0, opacity);
    if response.clicked() {
        (callbacks.on_toggle_play)();
    }
    response
        .clone()
        .on_hover_text(if playing { "Pause" } else { "Play" });
    response
}

/// Previous/next track button. `forward` picks the direction.
#[allow(clippy::too_many_arguments)]
pub(crate) fn track_button(
    ui: &mut Ui,
    id: &str,
    center: Pos2,
    size: f32,
    forward: bool,
    color: Color32,
    opacity: f32,
    callbacks: &mut UiCallbacks,
) {
    let label = if forward { "Next" } else { "Previous" };
    let response = ui.interact(
        Rect::from_center_size(center, Vec2::splat(size)),
        ui.scope_id().with(id),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if response.hovered() {
        ui.painter()
            .circle_filled(center, size / 2.0, fade(theme::hover_wash(), opacity));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    draw_track_icon(ui.painter(), center, forward, fade(color, opacity));
    controls::focus_ring(ui, &response, size / 2.0, opacity);
    if response.clicked() {
        if forward {
            (callbacks.on_next)();
        } else {
            (callbacks.on_previous)();
        }
    }
    response.on_hover_text(label);
}

pub(crate) fn draw_track_icon(
    painter: &egui::Painter,
    center: Pos2,
    forward: bool,
    color: Color32,
) {
    let dir = if forward { 1.0 } else { -1.0 };
    let bar_x = center.x + dir * 8.0;
    painter.rect_filled(
        Rect::from_center_size(egui::pos2(bar_x, center.y), Vec2::new(2.5, 14.0)),
        1.0,
        color,
    );
    let tip = egui::pos2(center.x + dir * 4.0, center.y);
    let back = center.x - dir * 7.0;
    painter.add(egui::Shape::convex_polygon(
        vec![
            tip,
            egui::pos2(back, center.y - 7.0),
            egui::pos2(back, center.y + 7.0),
        ],
        color,
        Stroke::NONE,
    ));
}

/// "12:34 / 29:47" readout, left-aligned at `pos`; returns right edge.
pub(crate) fn time_readout(
    ui: &Ui,
    pos: Pos2,
    state: &PlaybackState,
    opacity: f32,
    color: Color32,
    total_color: Color32,
) -> f32 {
    let position = if state.position.is_finite() {
        state.position.max(0.0)
    } else {
        0.0
    };
    let font = theme::mono(12.0);
    let painter = ui.painter();
    let right = painter
        .text(
            pos,
            Align2::LEFT_CENTER,
            clock(position),
            font.clone(),
            fade(color, opacity),
        )
        .right();
    if state.duration.is_finite() && state.duration > 0.0 {
        painter
            .text(
                egui::pos2(right + 6.0, pos.y),
                Align2::LEFT_CENTER,
                format!("/ {}", clock(state.duration)),
                font,
                fade(total_color, opacity),
            )
            .right()
    } else {
        right
    }
}

/// Remaining time "-17:13", right-aligned ending at `pos`.
pub(crate) fn remaining_readout(ui: &Ui, pos: Pos2, state: &PlaybackState, opacity: f32) {
    if state.duration.is_finite() && state.duration > 0.0 {
        let remaining = (state.duration - state.position.max(0.0)).max(0.0);
        ui.painter().text(
            pos,
            Align2::RIGHT_CENTER,
            format!("-{}", clock(remaining)),
            theme::mono(12.0),
            fade(theme::secondary(), opacity),
        );
    }
}

/// Speed button with the shared speed popup.
pub(crate) fn speed_button(
    ui: &mut Ui,
    center: Pos2,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    let rect = Rect::from_center_size(center, Vec2::new(44.0, 32.0));
    let response = ui.interact(rect, ui.scope_id().with("speed"), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Playback speed"));
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 8.0, fade(theme::hover_wash(), ctx.opacity));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        controls::format_speed(ctx.state.speed),
        theme::mono(11.5),
        fade(theme::foreground(), ctx.opacity),
    );
    controls::focus_ring(ui, &response, 8.0, ctx.opacity);
    controls::speed_popup(ui, &response, ctx.state, ctx.custom_speed, callbacks);
    response.on_hover_text("Playback speed");
}

/// Fullscreen button.
pub(crate) fn fullscreen_button(
    ui: &mut Ui,
    center: Pos2,
    opacity: f32,
    callbacks: &mut UiCallbacks,
) {
    let response = icon_button(ui, "fullscreen", "Fullscreen", center, opacity);
    controls::draw_fullscreen(ui.painter(), center, fade(theme::foreground(), opacity));
    if response.clicked() {
        (callbacks.on_fullscreen)();
    }
}

/// Playlist button + popup (only when the playlist is non-empty).
pub(crate) fn playlist_button(
    ui: &mut Ui,
    center: Pos2,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    let response = icon_button(ui, "queue", "Playlist", center, ctx.opacity);
    controls::draw_list(ui.painter(), center, fade(theme::foreground(), ctx.opacity));
    controls::playlist_popup(
        ui,
        &response,
        ctx.playlist,
        ctx.shader_preset,
        callbacks,
        ctx.update_version,
    );
}

/// Subtitle (CC) button + popup, with active dot.
pub(crate) fn subtitles_button(
    ui: &mut Ui,
    center: Pos2,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    let response = icon_button(ui, "subtitles", "Subtitles", center, ctx.opacity);
    controls::draw_cc(ui.painter(), center, fade(theme::foreground(), ctx.opacity));
    if ctx.state.subtitles_shown() {
        ui.painter().circle_filled(
            center + Vec2::new(7.0, 7.0),
            2.0,
            fade(theme::accent(), ctx.opacity),
        );
    }
    controls::subtitle_popup(ui, &response, ctx.state, callbacks);
}

/// Audio-track button + popup.
pub(crate) fn audio_button(
    ui: &mut Ui,
    center: Pos2,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    let response = icon_button(ui, "audio-track", "Audio track", center, ctx.opacity);
    controls::draw_waveform(ui.painter(), center, fade(theme::foreground(), ctx.opacity));
    controls::audio_popup(ui, &response, ctx.state, callbacks);
}

/// Shuffle toggle.
pub(crate) fn shuffle_button(
    ui: &mut Ui,
    center: Pos2,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    let response = icon_button(ui, "shuffle", "Shuffle", center, ctx.opacity);
    let color = if ctx.state.shuffle {
        theme::accent()
    } else {
        theme::foreground()
    };
    controls::draw_shuffle(
        ui.painter(),
        center,
        ctx.state.shuffle,
        fade(color, ctx.opacity),
    );
    if response.clicked() {
        (callbacks.on_shuffle)(!ctx.state.shuffle);
    }
}

/// Loop button + popup.
pub(crate) fn loop_button(
    ui: &mut Ui,
    center: Pos2,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    let response = icon_button(ui, "loop", "Loop", center, ctx.opacity);
    let active = ctx.state.loop_mode != LoopMode::Off;
    let color = if active {
        theme::accent()
    } else {
        theme::foreground()
    };
    controls::draw_loop(
        ui.painter(),
        center,
        active,
        ctx.state.loop_mode == LoopMode::File,
        fade(color, ctx.opacity),
    );
    controls::loop_popup(ui, &response, ctx.state, callbacks);
}

/// Bookmarks panel button.
pub(crate) fn bookmarks_button(
    ui: &mut Ui,
    center: Pos2,
    opacity: f32,
    callbacks: &mut UiCallbacks,
) {
    let response = icon_button(ui, "bookmarks", "Bookmarks", center, opacity);
    draw_bookmark_icon(ui.painter(), center, fade(theme::foreground(), opacity));
    if response.clicked() {
        (callbacks.on_bookmarks)();
    }
}

pub(crate) fn draw_bookmark_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let rect = Rect::from_center_size(center, Vec2::new(11.0, 15.0));
    painter.add(egui::Shape::convex_polygon(
        vec![
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            egui::pos2(center.x, rect.bottom() - 4.5),
            rect.left_bottom(),
        ],
        Color32::TRANSPARENT,
        Stroke::new(1.5, color),
    ));
}

/// Settings gear button.
pub(crate) fn settings_button(
    ui: &mut Ui,
    center: Pos2,
    opacity: f32,
    callbacks: &mut UiCallbacks,
) {
    let response = icon_button(ui, "settings", "Settings", center, opacity);
    draw_gear_icon(ui.painter(), center, fade(theme::foreground(), opacity));
    if response.clicked() {
        (callbacks.on_settings)();
    }
}

pub(crate) fn draw_gear_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.circle_stroke(center, 3.2, Stroke::new(1.5, color));
    for i in 0..8 {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [center + dir * 5.5, center + dir * 8.5],
            Stroke::new(1.8, color),
        );
    }
}

/// Seek bar helper with a style, in theme colours.
pub(crate) fn seek(
    ui: &mut Ui,
    rect: Rect,
    ctx: &mut LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
    style: controls::SeekStyle,
) {
    seek_colored(
        ui,
        rect,
        ctx,
        callbacks,
        style,
        controls::BarColors::theme(),
    );
}

/// Seek bar helper for palette-locked layouts.
pub(crate) fn seek_colored(
    ui: &mut Ui,
    rect: Rect,
    ctx: &mut LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
    style: controls::SeekStyle,
    colors: controls::BarColors,
) {
    controls::seek_bar(
        ui,
        rect,
        ctx.state,
        ctx.opacity,
        callbacks,
        ctx.thumbnails,
        style,
        colors,
    );
}

/// Volume group ending at `right` (mute slot + slider, ~105pt wide).
pub(crate) fn volume(
    ui: &mut Ui,
    right: f32,
    row_y: f32,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    volume_colored(
        ui,
        right,
        row_y,
        ctx,
        callbacks,
        controls::BarColors::theme(),
    );
}

/// Volume group for palette-locked layouts.
pub(crate) fn volume_colored(
    ui: &mut Ui,
    right: f32,
    row_y: f32,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
    colors: controls::BarColors,
) {
    controls::volume(
        ui,
        right,
        row_y,
        ctx.state,
        ctx.opacity,
        callbacks,
        false,
        colors,
    );
}
