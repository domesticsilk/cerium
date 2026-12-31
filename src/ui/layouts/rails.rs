//! Rail layouts: studio rail, vertical timeline, center cluster.
//!
//! The two rails sit against the right edge below the title bar, so the
//! window buttons in the top-right corner stay uncovered: panels start
//! at `top + 40` and content below `top + 48`. The title itself is
//! drawn by the root for all three layouts.

use egui::{Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::{
    audio_button, bookmarks_button, fullscreen_button, panel, playlist_button, seek,
    settings_button, speed_button, subtitles_button, time_readout, track_button, volume, LayoutCtx,
};
use crate::time::clock;
use crate::ui::controls::{self, fade};
use crate::ui::{theme, UiCallbacks};

/// Width the volume group (mute slot + slider) occupies ending at its
/// right edge.
const VOLUME_WIDTH: f32 = 105.0;
/// Width of the speed button.
const SPEED_WIDTH: f32 = 44.0;

/// Swallow clicks and drags on a surface's background. Rails and pills
/// are painted, not widgets, and the root's video-click rect runs
/// underneath them, so without this a click on empty rail or pill
/// toggles play and a drag moves the window. Registered before the
/// surface's controls: in egui the last widget registered wins
/// hit-testing, so controls stay clickable on top. Not focusable, so
/// background clicks never steal keyboard focus.
fn absorb(ui: &mut Ui, rect: Rect, id: &str) {
    ui.interact(rect, ui.scope_id().with(id), Sense::CLICK | Sense::DRAG);
}

/// Reserved width for the "12:34 / 29:47" readout, glyphs plus air.
/// An hour clock is wider on both sides of the slash.
fn readout_width(ctx: &LayoutCtx<'_>) -> f32 {
    let clock = |seconds: f64| -> f32 {
        if seconds.is_finite() && seconds >= 3600.0 {
            62.0
        } else {
            40.0
        }
    };
    if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        clock(ctx.state.position).max(clock(ctx.state.duration)) + 16.0 + clock(ctx.state.duration)
    } else {
        clock(ctx.state.position)
    }
}

/// Accent-filled play/pause disc. Painted here rather than through
/// `play_button` so hover and press can shift the disc colour; the
/// glyph sits in the background colour, which is the one pairing the
/// palette guarantees against the accent.
fn accent_play(
    ui: &mut Ui,
    center: Pos2,
    diameter: f32,
    icon_height: f32,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
) {
    let playing = ctx.state.playing;
    let response = ui.interact(
        Rect::from_center_size(center, Vec2::splat(diameter)),
        ui.scope_id().with("play"),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            if playing { "Pause" } else { "Play" },
        )
    });
    let fill = if response.is_pointer_button_down_on() {
        theme::accent_pressed()
    } else if response.hovered() {
        theme::accent_hover()
    } else {
        theme::accent()
    };
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    painter.circle_filled(center, diameter / 2.0, fade(fill, ctx.opacity));
    let glyph = fade(theme::background(), ctx.opacity);
    controls::draw_play_pause(
        ui,
        ui.scope_id().with("rail-play-morph"),
        center,
        icon_height,
        playing,
        glyph,
    );
    controls::focus_ring(ui, &response, diameter / 2.0, ctx.opacity);
    if response.clicked() {
        (callbacks.on_toggle_play)();
    }
    response.on_hover_text(if playing { "Pause" } else { "Play" });
}

/// Edge panel for a right-hand rail: square corners against the window
/// edge, one hairline where it meets the picture, and a soft shadow
/// strip on the picture side so the translucent fill does not end in a
/// hard vertical slab line.
fn rail_panel(ui: &mut Ui, rect: Rect, opacity: f32) {
    absorb(ui, rect, "rail-panel");
    let painter = ui.painter();
    theme::fade_strip(
        painter,
        Rect::from_min_max(
            egui::pos2(rect.left() - 20.0, rect.top()),
            egui::pos2(rect.left(), rect.bottom()),
        ),
        false,
        &[
            (0.0, egui::Color32::TRANSPARENT),
            (1.0, theme::shadow_color(opacity, 0.7)),
        ],
    );
    painter.rect_filled(rect, 0.0, fade(theme::panel_alpha(235), opacity));
    painter.line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0, fade(theme::edge(), opacity)),
    );
}

/// Rounded tile behind a rail icon button.
fn tile(ui: &Ui, center: Pos2, size: f32, opacity: f32) {
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    let painter = ui.painter();
    painter.rect_filled(rect, 12.0, fade(theme::raised(), opacity));
    painter.rect_stroke(
        rect,
        12.0,
        Stroke::new(1.0, fade(theme::edge(), opacity)),
        StrokeKind::Inside,
    );
}

/// Studio rail: a vertical toolbar on the right, seek and readout in a
/// bottom bar that stops where the rail begins.
pub fn rail(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    let opacity = ctx.opacity;
    let rail_width = if area.width() < 440.0 { 64.0 } else { 76.0 };
    let rail_left = area.right() - rail_width;
    let center_x = rail_left + rail_width / 2.0;

    rail_panel(
        ui,
        Rect::from_min_max(
            egui::pos2(rail_left, area.top() + 40.0),
            area.right_bottom(),
        ),
        opacity,
    );

    // Bottom bar, spanning only the width the rail leaves behind.
    let bar_top = area.bottom() - 84.0;
    absorb(
        ui,
        Rect::from_min_max(
            egui::pos2(area.left(), bar_top),
            egui::pos2(rail_left, area.bottom()),
        ),
        "rail-bar",
    );
    let painter = ui.painter();
    theme::fade_strip(
        painter,
        Rect::from_min_max(
            egui::pos2(area.left(), bar_top - 20.0),
            egui::pos2(rail_left, bar_top),
        ),
        true,
        &[
            (0.0, egui::Color32::TRANSPARENT),
            (1.0, theme::shadow_color(opacity, 0.7)),
        ],
    );
    painter.rect_filled(
        Rect::from_min_max(
            egui::pos2(area.left(), bar_top),
            egui::pos2(rail_left, area.bottom()),
        ),
        0.0,
        fade(theme::panel_alpha(235), opacity),
    );
    painter.line_segment(
        [
            egui::pos2(area.left(), bar_top),
            egui::pos2(rail_left, bar_top),
        ],
        Stroke::new(1.0, fade(theme::edge(), opacity)),
    );

    let margin = 24.0;
    let left = area.left() + margin;
    let right = rail_left - 20.0;
    if right - left > 80.0 {
        seek(
            ui,
            Rect::from_min_max(
                egui::pos2(left, area.bottom() - 74.0),
                egui::pos2(right, area.bottom() - 44.0),
            ),
            ctx,
            callbacks,
            controls::SeekStyle::Plain,
        );
    }
    let row_y = area.bottom() - 24.0;
    let bar_width = right - left;
    // Degrade by fit beside the readout, volume first, then speed:
    // fixed width thresholds dropped both long before they collided.
    let readout = readout_width(ctx);
    let show_volume = readout + 16.0 + VOLUME_WIDTH + 10.0 + SPEED_WIDTH <= bar_width;
    let show_speed = readout + 16.0 + SPEED_WIDTH <= bar_width;
    time_readout(
        ui,
        egui::pos2(left, row_y),
        ctx.state,
        opacity,
        theme::foreground(),
        theme::tertiary(),
    );
    let mut edge = right;
    if show_speed {
        speed_button(
            ui,
            egui::pos2(edge - SPEED_WIDTH / 2.0, row_y),
            ctx,
            callbacks,
        );
        edge -= SPEED_WIDTH + 10.0;
    }
    if show_volume {
        volume(ui, edge, row_y, ctx, callbacks);
    }

    // Rail stack: play first, then the secondary actions that exist for
    // this file, fullscreen pinned to the bottom.
    #[derive(Clone, Copy)]
    enum Action {
        Subtitles,
        Audio,
        Bookmarks,
        Playlist,
        Settings,
    }
    let mut actions = Vec::with_capacity(5);
    if !ctx.state.subtitle_tracks.is_empty() {
        actions.push(Action::Subtitles);
    }
    if !ctx.state.audio_tracks.is_empty() {
        actions.push(Action::Audio);
    }
    actions.push(Action::Bookmarks);
    if !ctx.playlist.is_empty() {
        actions.push(Action::Playlist);
    }
    actions.push(Action::Settings);

    let play_diameter = if rail_width < 76.0 { 44.0 } else { 48.0 };
    let play_center = egui::pos2(center_x, area.top() + 54.0 + play_diameter / 2.0);
    accent_play(ui, play_center, play_diameter, 17.0, ctx, callbacks);

    let fullscreen_y = area.bottom() - 36.0;
    let first_y = play_center.y + play_diameter / 2.0 + 40.0;
    let last_y = fullscreen_y - 60.0;
    // On a short window the stack cannot hold every action at a usable
    // step: drop from the end (settings, playlist, …) rather than
    // painting tiles over the fullscreen button and off the bottom.
    // Dropped actions stay in the surface menu.
    let capacity = (((last_y - first_y) / 40.0).floor() as i32 + 1).max(0) as usize;
    actions.truncate(capacity);
    let step = if actions.len() > 1 {
        ((last_y - first_y) / (actions.len() - 1) as f32).clamp(40.0, 60.0)
    } else {
        60.0
    };
    // Centre the stack in the space between play and fullscreen
    // instead of anchoring it under play and leaving the lower half
    // of a tall rail empty.
    let stack_span = step * actions.len().saturating_sub(1) as f32;
    let first_y = first_y + ((last_y - first_y - stack_span) / 2.0).max(0.0);
    let tile_size = (rail_width - 32.0).clamp(36.0, 44.0).min(step - 8.0);
    for (index, action) in actions.iter().enumerate() {
        let center = egui::pos2(center_x, first_y + step * index as f32);
        tile(ui, center, tile_size, opacity);
        match action {
            Action::Subtitles => subtitles_button(ui, center, ctx, callbacks),
            Action::Audio => audio_button(ui, center, ctx, callbacks),
            Action::Bookmarks => bookmarks_button(ui, center, opacity, callbacks),
            Action::Playlist => playlist_button(ui, center, ctx, callbacks),
            Action::Settings => settings_button(ui, center, opacity, callbacks),
        }
    }

    let fullscreen_center = egui::pos2(center_x, fullscreen_y);
    tile(ui, fullscreen_center, tile_size, opacity);
    fullscreen_button(ui, fullscreen_center, opacity, callbacks);
}

/// Vertical timeline: elapsed time and a vertical seek in a right rail,
/// transport stacked under it, readout and volume in a pill at the
/// bottom left.
pub fn vertical(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    let opacity = ctx.opacity;
    let rail_width = if area.width() < 440.0 { 76.0 } else { 92.0 };
    let rail_left = area.right() - rail_width;
    let center_x = rail_left + rail_width / 2.0;

    rail_panel(
        ui,
        Rect::from_min_max(
            egui::pos2(rail_left, area.top() + 40.0),
            area.right_bottom(),
        ),
        opacity,
    );

    let position = if ctx.state.position.is_finite() {
        ctx.state.position.max(0.0)
    } else {
        0.0
    };
    // Short windows cannot hold readout + seek + transport stack:
    // the elapsed readout goes first (the pill repeats it), then the
    // play disc shrinks, so the seek never paints over the transport.
    let compact = area.height() < 340.0;
    if !compact {
        ui.painter().text(
            egui::pos2(center_x, area.top() + 66.0),
            Align2::CENTER_CENTER,
            clock(position),
            theme::mono(12.5),
            fade(theme::foreground(), opacity),
        );
    }

    // Transport block pinned to the bottom of the rail; the seek takes
    // whatever height is left between the elapsed readout and play.
    let fullscreen_y = area.bottom() - 36.0;
    let track_y = area.bottom() - if compact { 84.0 } else { 92.0 };
    let play_diameter = if compact {
        44.0
    } else if rail_width < 92.0 {
        48.0
    } else {
        52.0
    };
    let play_y = area.bottom() - if compact { 140.0 } else { 156.0 };
    let seek_top = area.top() + if compact { 52.0 } else { 92.0 };
    let seek_bottom = play_y - play_diameter / 2.0 - if compact { 10.0 } else { 22.0 };
    if seek_bottom - seek_top >= 32.0 {
        controls::seek_bar_vertical(
            ui,
            Rect::from_min_max(
                egui::pos2(center_x - 18.0, seek_top),
                egui::pos2(center_x + 18.0, seek_bottom),
            ),
            ctx.state,
            opacity,
            callbacks,
        );
    }

    accent_play(
        ui,
        egui::pos2(center_x, play_y),
        play_diameter,
        18.0,
        ctx,
        callbacks,
    );
    // Keep the 40pt hit rects inside the rail on the narrow width.
    let track_offset = (rail_width / 2.0 - 20.0).clamp(16.0, 24.0);
    track_button(
        ui,
        "previous",
        egui::pos2(center_x - track_offset, track_y),
        40.0,
        false,
        theme::foreground(),
        opacity,
        callbacks,
    );
    track_button(
        ui,
        "next",
        egui::pos2(center_x + track_offset, track_y),
        40.0,
        true,
        theme::foreground(),
        opacity,
        callbacks,
    );
    fullscreen_button(ui, egui::pos2(center_x, fullscreen_y), opacity, callbacks);

    // Bottom-left pill: time, volume, speed. Sized from the measured
    // readout so hour-long files do not push the controls out.
    let readout = if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        format!("{} / {}", clock(position), clock(ctx.state.duration))
    } else {
        clock(position)
    };
    let readout_width = ui
        .painter()
        .layout_no_wrap(readout, theme::mono(12.0), theme::foreground())
        .size()
        .x;
    let available = rail_left - area.left() - 32.0;
    let show_volume = available >= readout_width + VOLUME_WIDTH + SPEED_WIDTH + 64.0;
    let show_speed = available >= readout_width + SPEED_WIDTH + 48.0;
    let mut pill_width = 36.0 + readout_width;
    if show_volume {
        pill_width += 14.0 + VOLUME_WIDTH;
    }
    if show_speed {
        pill_width += 10.0 + SPEED_WIDTH;
    }
    let pill = Rect::from_min_max(
        egui::pos2(area.left() + 16.0, area.bottom() - 60.0),
        egui::pos2(
            (area.left() + 16.0 + pill_width).min(rail_left - 16.0),
            area.bottom() - 16.0,
        ),
    );
    absorb(ui, pill, "vertical-pill");
    theme::soft_shadow(ui.painter(), pill, 22.0, opacity);
    panel(ui, pill, 22.0, 225, opacity);
    let row_y = pill.center().y;
    time_readout(
        ui,
        egui::pos2(pill.left() + 18.0, row_y),
        ctx.state,
        opacity,
        theme::foreground(),
        theme::tertiary(),
    );
    let mut edge = pill.right() - 14.0;
    if show_speed {
        speed_button(
            ui,
            egui::pos2(edge - SPEED_WIDTH / 2.0, row_y),
            ctx,
            callbacks,
        );
        edge -= SPEED_WIDTH + 10.0;
    }
    if show_volume {
        volume(ui, edge, row_y, ctx, callbacks);
    }
}

/// Center cluster: transport in a centred pill, seek and secondary
/// controls along the bottom edge. Scrim and title come from the root.
pub fn center_cluster(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    let opacity = ctx.opacity;

    let pill_width = 380.0_f32.min((area.width() - 32.0).max(200.0));
    let pill_height = 104.0_f32.min((area.height() - 200.0).max(72.0));
    // Window centre, pulled up only on short windows so the pill
    // never crowds the seek bar or the title bar.
    let center_y = area
        .center()
        .y
        .min(area.bottom() - 100.0 - pill_height / 2.0)
        .max(area.top() + 40.0 + pill_height / 2.0);
    let center = egui::pos2(area.center().x, center_y);
    let pill = Rect::from_center_size(center, Vec2::new(pill_width, pill_height));
    absorb(ui, pill, "cluster-pill");
    // The bottom row is a bar, not picture: clicks between its
    // controls must not toggle play (the classic bar's footer zone
    // behaves the same way).
    absorb(
        ui,
        Rect::from_min_max(
            egui::pos2(area.left(), area.bottom() - 96.0),
            area.right_bottom(),
        ),
        "cluster-bar",
    );
    if theme::is_light() {
        // The root's light scrim is a weak white wash; over a dark
        // picture the row's dark glyphs sit on mid-grey and vanish.
        // Strengthen the wash behind the seek and row only, feathered
        // out above them. Dark mode's black scrim already carries
        // its light glyphs.
        theme::fade_strip(
            ui.painter(),
            Rect::from_min_max(
                egui::pos2(area.left(), area.bottom() - 120.0),
                area.right_bottom(),
            ),
            true,
            &[
                (0.0, egui::Color32::from_white_alpha(0)),
                (
                    0.45,
                    egui::Color32::from_white_alpha((120.0 * opacity) as u8),
                ),
                (
                    1.0,
                    egui::Color32::from_white_alpha((205.0 * opacity) as u8),
                ),
            ],
        );
    }
    theme::soft_shadow(ui.painter(), pill, pill_height / 2.0, opacity);
    panel(ui, pill, pill_height / 2.0, 218, opacity);

    let track_offset = (pill_width / 2.0 - 52.0).clamp(58.0, 118.0);
    track_button(
        ui,
        "previous",
        egui::pos2(center.x - track_offset, center.y),
        48.0,
        false,
        theme::foreground(),
        opacity,
        callbacks,
    );
    accent_play(ui, center, 60.0, 21.0, ctx, callbacks);
    track_button(
        ui,
        "next",
        egui::pos2(center.x + track_offset, center.y),
        48.0,
        true,
        theme::foreground(),
        opacity,
        callbacks,
    );

    let margin = 24.0;
    let left = area.left() + margin;
    let right = area.right() - margin;
    if right - left > 80.0 {
        seek(
            ui,
            Rect::from_min_max(
                egui::pos2(left, area.bottom() - 78.0),
                egui::pos2(right, area.bottom() - 46.0),
            ),
            ctx,
            callbacks,
            controls::SeekStyle::Plain,
        );
    }
    let row_y = area.bottom() - 26.0;
    time_readout(
        ui,
        egui::pos2(left, row_y),
        ctx.state,
        opacity,
        theme::on_video(),
        // Tertiary on the light wash is illegible; secondary is not.
        if theme::is_light() {
            theme::secondary()
        } else {
            theme::tertiary()
        },
    );

    // Right-hand row, reserved from the edge inward. Degrade by fit
    // beside the readout — volume first, then speed, then the track
    // buttons — instead of fixed width thresholds that dropped speed
    // and volume while they still fit.
    let readout = readout_width(ctx);
    let row_width = right - left;
    let track_slots =
        usize::from(!ctx.playlist.is_empty()) + usize::from(!ctx.state.subtitle_tracks.is_empty());
    let fits = |volume: bool, speed: bool, tracks: bool| {
        let slots = 1 + if tracks { track_slots } else { 0 };
        readout
            + 16.0
            + slots as f32 * 32.0
            + if speed { SPEED_WIDTH + 10.0 } else { 0.0 }
            + if volume { VOLUME_WIDTH + 10.0 } else { 0.0 }
            + (slots - 1) as f32 * 10.0
            <= row_width
    };
    let mut show_volume = true;
    let mut show_speed = true;
    let mut show_tracks = true;
    if !fits(show_volume, show_speed, show_tracks) {
        show_volume = false;
    }
    if !fits(show_volume, show_speed, show_tracks) {
        show_speed = false;
    }
    if !fits(show_volume, show_speed, show_tracks) {
        show_tracks = false;
    }
    let mut edge = right;
    fullscreen_button(ui, egui::pos2(edge - 16.0, row_y), opacity, callbacks);
    edge -= 32.0 + 10.0;
    if show_tracks && !ctx.playlist.is_empty() {
        playlist_button(ui, egui::pos2(edge - 16.0, row_y), ctx, callbacks);
        edge -= 32.0 + 10.0;
    }
    if show_tracks && !ctx.state.subtitle_tracks.is_empty() {
        subtitles_button(ui, egui::pos2(edge - 16.0, row_y), ctx, callbacks);
        edge -= 32.0 + 10.0;
    }
    if show_speed {
        speed_button(
            ui,
            egui::pos2(edge - SPEED_WIDTH / 2.0, row_y),
            ctx,
            callbacks,
        );
        edge -= SPEED_WIDTH + 10.0;
    }
    if show_volume {
        volume(ui, edge, row_y, ctx, callbacks);
    }
}
