//! Floating-panel layouts: island, glass, macOS, fluent, mini card, ambient.
//!
//! Every layout arranges the same real controls over the picture; only the
//! surface changes. Surfaces are translucent theme panels with a hairline
//! edge, so each layout reads in dark and light appearance without any
//! hardcoded colour. When a row runs out of width the degradation order is
//! always the same: the volume group goes first, then speed, then the
//! total-time suffix, and only then secondary buttons (which stay reachable
//! from the surface menu and the keyboard). Play, previous, next, seek and
//! fullscreen never drop.

use egui::{pos2, Align2, Color32, Rect, Sense, Stroke, Ui, Vec2};

use super::{
    audio_button, fullscreen_button, loop_button, panel, play_button, playlist_button,
    remaining_readout, seek, shuffle_button, speed_button, subtitles_button, time_readout,
    track_button, volume, LayoutCtx,
};
use crate::time::clock;
use crate::ui::controls::{fade, fit_display_text, SeekStyle};
use crate::ui::theme;
use crate::ui::UiCallbacks;

/// Icon slot hit size, shared by every helper button.
const SLOT: f32 = 32.0;
/// The one gap between neighbouring controls.
const GAP: f32 = 8.0;
/// Minimum breathing room between the left and right clusters of a row.
const CLUSTER_GAP: f32 = 16.0;
/// Width of the volume group (mute slot, gap, slider) the helper paints.
const VOLUME_W: f32 = 105.0;
/// Width of the speed button.
const SPEED_W: f32 = 44.0;
/// Height of the root title bar the macOS and fluent bands sit under.
const TITLE_BAR: f32 = 40.0;

/// Swallow clicks and drags on a panel's background. Panels are painted,
/// not widgets, and the root's video-click rect runs underneath them
/// (it ends 118pt above the bottom edge, above several panels' tops),
/// so without this a click on empty panel — the mini card's title, the
/// island's top strip — toggles play, and a drag moves the window.
/// Registered before the panel's controls: in egui the last widget
/// registered wins hit-testing, so controls stay clickable on top.
/// Not focusable, so panel clicks never steal keyboard focus.
fn absorb(ui: &mut Ui, rect: Rect, id: &str) {
    ui.interact(rect, ui.scope_id().with(id), Sense::CLICK | Sense::DRAG);
}

/// Reserved width for a mono clock readout, glyphs plus a little air.
/// "12:34" at 12pt mono is 36pt of glyph; an hour clock is 58pt.
fn clock_width(seconds: f64) -> f32 {
    if seconds.is_finite() && seconds >= 3600.0 {
        62.0
    } else {
        40.0
    }
}

/// Reserved width for the time readout, with or without the "/ total"
/// suffix. Conservative, so the right cluster is never painted over.
fn time_width(ctx: &LayoutCtx<'_>, full: bool) -> f32 {
    let position = clock_width(ctx.state.position);
    if full && ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        position.max(clock_width(ctx.state.duration)) + 16.0 + clock_width(ctx.state.duration)
    } else {
        position
    }
}

/// Elapsed time only, left-aligned at `pos`. The shared readout always
/// appends the total, which the macOS, fluent and mini rows do not want.
fn elapsed(ui: &Ui, pos: egui::Pos2, ctx: &LayoutCtx<'_>, color: egui::Color32) {
    let position = if ctx.state.position.is_finite() {
        ctx.state.position.max(0.0)
    } else {
        0.0
    };
    ui.painter().text(
        pos,
        Align2::LEFT_CENTER,
        clock(position),
        theme::mono(12.0),
        fade(color, ctx.opacity),
    );
}

/// Fitted title text (truncation before RTL reordering, as the root does).
fn title(
    ui: &Ui,
    pos: egui::Pos2,
    align: Align2,
    max_width: f32,
    ctx: &LayoutCtx<'_>,
    font: egui::FontId,
    color: egui::Color32,
) {
    if max_width < 24.0 {
        return;
    }
    let fitted = fit_display_text(ui.painter(), ctx.title, font.clone(), color, max_width);
    ui.painter()
        .text(pos, align, fitted, font, fade(color, ctx.opacity));
}

/// Full-width translucent band for surfaces that run edge to edge
/// instead of floating. A flush band still needs a transition where it
/// meets the picture, or it reads as a hard-edged slab: opaque bands get
/// a hairline plus a soft shadow strip on the picture side, while the
/// glass band (`feather`) dissolves into the picture with a gradient
/// and no hairline at all.
fn band(ui: &Ui, rect: Rect, alpha: u8, opacity: f32, hairline_at_top: bool, feather: bool) {
    let painter = ui.painter();
    if feather {
        // Gradient reaching 36pt above the band, overlapping 8pt into it
        // so there is no seam where the solid fill takes over.
        let fade_rect = Rect::from_min_max(
            pos2(rect.left(), rect.top() - 36.0),
            pos2(rect.right(), rect.top() + 8.0),
        );
        theme::fade_strip(
            painter,
            fade_rect,
            true,
            &[
                (0.0, fade(theme::panel_alpha(0), opacity)),
                (0.55, fade(theme::panel_alpha(alpha / 3), opacity)),
                (1.0, fade(theme::panel_alpha(alpha), opacity)),
            ],
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(rect.left(), rect.top() + 8.0), rect.max),
            0.0,
            fade(theme::panel_alpha(alpha), opacity),
        );
        // Real backdrop blur dissolving at the top edge, over the
        // gradient fill (which remains the no-GL fallback).
        let frost_rect = Rect::from_min_max(pos2(rect.left(), rect.top() - 36.0), rect.max);
        theme::frost(painter, frost_rect, 0.0, opacity, 44.0);
        return;
    }
    // Shadow on the picture side of the hairline, strongest at the band.
    let shadow = theme::shadow_color(opacity, 0.7);
    if hairline_at_top {
        theme::fade_strip(
            painter,
            Rect::from_min_max(
                pos2(rect.left(), rect.top() - 20.0),
                pos2(rect.right(), rect.top()),
            ),
            true,
            &[(0.0, Color32::TRANSPARENT), (1.0, shadow)],
        );
    } else {
        theme::fade_strip(
            painter,
            Rect::from_min_max(
                pos2(rect.left(), rect.bottom()),
                pos2(rect.right(), rect.bottom() + 20.0),
            ),
            true,
            &[(0.0, shadow), (1.0, Color32::TRANSPARENT)],
        );
    }
    painter.rect_filled(rect, 0.0, fade(theme::panel_alpha(alpha), opacity));
    theme::frost(painter, rect, 0.0, opacity, 0.0);
    let y = if hairline_at_top {
        rect.top() + 0.5
    } else {
        rect.bottom() - 0.5
    };
    painter.line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(1.0, fade(theme::edge(), opacity)),
    );
}

/// Centre of the next control in a left-to-right row; advances the cursor.
fn give(edge: &mut f32, width: f32) -> f32 {
    let center = *edge + width / 2.0;
    *edge += width + GAP;
    center
}

/// Centre of the next control in a right-to-left row; advances the cursor.
/// Callers take centres in reverse visual order, then draw in visual order.
fn take(edge: &mut f32, width: f32) -> f32 {
    let center = *edge - width / 2.0;
    *edge -= width + GAP;
    center
}

/// Play, previous, next from `left`; returns the right edge of the cluster.
fn transport_play_first(
    ui: &mut Ui,
    left: f32,
    row_y: f32,
    ctx: &LayoutCtx<'_>,
    cb: &mut UiCallbacks,
) -> f32 {
    let mut edge = left;
    let play = give(&mut edge, 36.0);
    let previous = give(&mut edge, SLOT);
    let next = give(&mut edge, SLOT);
    play_button(
        ui,
        "play",
        pos2(play, row_y),
        36.0,
        15.0,
        theme::foreground(),
        ctx.opacity,
        cb,
        ctx.state.playing,
    );
    track_button(
        ui,
        "previous",
        pos2(previous, row_y),
        SLOT,
        false,
        theme::foreground(),
        ctx.opacity,
        cb,
    );
    track_button(
        ui,
        "next",
        pos2(next, row_y),
        SLOT,
        true,
        theme::foreground(),
        ctx.opacity,
        cb,
    );
    edge - GAP
}

/// Previous, play, next centred on `center_x`, as QuickTime and the fluent
/// panel arrange them. Returns the cluster width for collision checks.
fn transport_centred(
    ui: &mut Ui,
    center_x: f32,
    row_y: f32,
    play_size: f32,
    ctx: &LayoutCtx<'_>,
    cb: &mut UiCallbacks,
) -> f32 {
    let offset = play_size / 2.0 + 12.0 + SLOT / 2.0;
    track_button(
        ui,
        "previous",
        pos2(center_x - offset, row_y),
        SLOT,
        false,
        theme::foreground(),
        ctx.opacity,
        cb,
    );
    play_button(
        ui,
        "play",
        pos2(center_x, row_y),
        play_size,
        play_size * 0.42,
        theme::foreground(),
        ctx.opacity,
        cb,
        ctx.state.playing,
    );
    track_button(
        ui,
        "next",
        pos2(center_x + offset, row_y),
        SLOT,
        true,
        theme::foreground(),
        ctx.opacity,
        cb,
    );
    SLOT + 12.0 + play_size + 12.0 + SLOT
}

/// Width of a right-hand cluster: `slots` icon buttons (fullscreen always
/// among them, so the count is never zero), plus the wider speed button
/// and volume group when present, gaps included. Arithmetic only; the
/// degradation checks run every frame and must not allocate.
fn cluster_width(slots: usize, speed: bool, volume: bool) -> f32 {
    let count = slots + usize::from(speed) + usize::from(volume);
    let widths = slots as f32 * SLOT
        + if speed { SPEED_W } else { 0.0 }
        + if volume { VOLUME_W } else { 0.0 };
    widths + GAP * (count - 1) as f32
}

/// The island pill, shared by the island and ambient layouts: seek inside
/// the top of the pill, then play, previous, next and time on the left,
/// volume, speed, subtitles, playlist and fullscreen on the right.
fn island_pill(
    ui: &mut Ui,
    ctx: &mut LayoutCtx<'_>,
    cb: &mut UiCallbacks,
    alpha: u8,
    radius: f32,
    width_cap: f32,
) {
    let area = ctx.area;
    let width = width_cap.min((area.width() - 32.0).max(0.0));
    if width < 240.0 || area.height() < 140.0 {
        return;
    }
    let rect = Rect::from_min_size(
        pos2(area.center().x - width / 2.0, area.bottom() - 24.0 - 88.0),
        Vec2::new(width, 88.0),
    );
    absorb(ui, rect, "island-panel");
    theme::soft_shadow(ui.painter(), rect, radius, ctx.opacity);
    panel(ui, rect, radius, alpha, ctx.opacity);
    seek(
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 24.0, rect.top() + 14.0),
            pos2(rect.right() - 24.0, rect.top() + 34.0),
        ),
        ctx,
        cb,
        SeekStyle::Plain,
    );

    let row_y = rect.top() + 62.0;
    let inner_left = rect.left() + 16.0;
    let inner_right = rect.right() - 16.0;
    let inner = inner_right - inner_left;
    let full_time_w = time_width(ctx, true);
    let elapsed_w = time_width(ctx, false);

    let mut show_volume = true;
    let mut show_speed = true;
    let mut full_time = true;
    let mut show_playlist = !ctx.playlist.is_empty();
    let mut show_subtitles = !ctx.state.subtitle_tracks.is_empty();
    let needed = |volume: bool, speed: bool, full: bool, playlist: bool, subtitles: bool| {
        let slots = 1 + usize::from(playlist) + usize::from(subtitles);
        112.0
            + 12.0
            + if full { full_time_w } else { elapsed_w }
            + CLUSTER_GAP
            + cluster_width(slots, speed, volume)
    };
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_volume = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_speed = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        full_time = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_playlist = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_subtitles = false;
    }

    let transport_right = transport_play_first(ui, inner_left, row_y, ctx, cb);
    if full_time {
        time_readout(
            ui,
            pos2(transport_right + 12.0, row_y),
            ctx.state,
            ctx.opacity,
            theme::foreground(),
            theme::tertiary(),
        );
    } else {
        elapsed(
            ui,
            pos2(transport_right + 12.0, row_y),
            ctx,
            theme::foreground(),
        );
    }

    let mut edge = inner_right;
    let fullscreen_x = take(&mut edge, SLOT);
    let playlist_x = show_playlist.then(|| take(&mut edge, SLOT));
    let subtitles_x = show_subtitles.then(|| take(&mut edge, SLOT));
    let speed_x = show_speed.then(|| take(&mut edge, SPEED_W));
    if show_volume {
        volume(ui, edge, row_y, ctx, cb);
    }
    if let Some(x) = speed_x {
        speed_button(ui, pos2(x, row_y), ctx, cb);
    }
    if let Some(x) = subtitles_x {
        subtitles_button(ui, pos2(x, row_y), ctx, cb);
    }
    if let Some(x) = playlist_x {
        playlist_button(ui, pos2(x, row_y), ctx, cb);
    }
    fullscreen_button(ui, pos2(fullscreen_x, row_y), ctx.opacity, cb);
}

/// Centred floating pill along the bottom edge.
pub fn island(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, cb: &mut UiCallbacks) {
    island_pill(ui, ctx, cb, 225, 26.0, 880.0);
}

/// Translucent band along the bottom edge carrying every core control.
/// The root already draws the title, the scrims and the centre transport
/// for this layout, so only the band is painted here.
pub fn glass(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, cb: &mut UiCallbacks) {
    let area = ctx.area;
    if area.width() < 240.0 || area.height() < 180.0 {
        return;
    }
    let rect = Rect::from_min_max(pos2(area.left(), area.bottom() - 120.0), area.max);
    absorb(ui, rect, "glass-band");
    band(ui, rect, 108, ctx.opacity, true, true);
    seek(
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 24.0, rect.top() + 24.0),
            pos2(rect.right() - 24.0, rect.top() + 48.0),
        ),
        ctx,
        cb,
        SeekStyle::Plain,
    );

    let row_y = rect.top() + 84.0;
    let inner_left = rect.left() + 24.0;
    let inner_right = rect.right() - 24.0;
    let inner = inner_right - inner_left;
    let full_time_w = time_width(ctx, true);
    let elapsed_w = time_width(ctx, false);
    let has_audio = !ctx.state.audio_tracks.is_empty();

    let mut show_volume = true;
    let mut show_speed = true;
    let mut full_time = true;
    let mut show_shuffle_loop = true;
    let mut show_audio = has_audio;
    let mut show_playlist = !ctx.playlist.is_empty();
    let mut show_subtitles = !ctx.state.subtitle_tracks.is_empty();
    // Flags in degradation order: volume, speed, full time, shuffle/loop,
    // audio, playlist, subtitles.
    let needed = |volume: bool,
                  speed: bool,
                  full: bool,
                  shuffle_loop: bool,
                  audio: bool,
                  playlist: bool,
                  subtitles: bool| {
        let slots = 1
            + usize::from(playlist)
            + 2 * usize::from(shuffle_loop)
            + usize::from(audio)
            + usize::from(subtitles);
        112.0
            + 12.0
            + if full { full_time_w } else { elapsed_w }
            + CLUSTER_GAP
            + cluster_width(slots, speed, volume)
    };
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_shuffle_loop,
        show_audio,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_volume = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_shuffle_loop,
        show_audio,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_speed = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_shuffle_loop,
        show_audio,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        full_time = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_shuffle_loop,
        show_audio,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_shuffle_loop = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_shuffle_loop,
        show_audio,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_audio = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_shuffle_loop,
        show_audio,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_playlist = false;
    }
    if needed(
        show_volume,
        show_speed,
        full_time,
        show_shuffle_loop,
        show_audio,
        show_playlist,
        show_subtitles,
    ) > inner
    {
        show_subtitles = false;
    }

    let transport_right = transport_play_first(ui, inner_left, row_y, ctx, cb);
    if full_time {
        time_readout(
            ui,
            pos2(transport_right + 12.0, row_y),
            ctx.state,
            ctx.opacity,
            theme::foreground(),
            theme::secondary(),
        );
    } else {
        elapsed(
            ui,
            pos2(transport_right + 12.0, row_y),
            ctx,
            theme::foreground(),
        );
    }

    // Visual order mirrors the classic bar's right cluster: volume,
    // subtitles, audio, shuffle, loop, speed, playlist, fullscreen.
    let mut edge = inner_right;
    let fullscreen_x = take(&mut edge, SLOT);
    let playlist_x = show_playlist.then(|| take(&mut edge, SLOT));
    let speed_x = show_speed.then(|| take(&mut edge, SPEED_W));
    let loop_x = show_shuffle_loop.then(|| take(&mut edge, SLOT));
    let shuffle_x = show_shuffle_loop.then(|| take(&mut edge, SLOT));
    let audio_x = show_audio.then(|| take(&mut edge, SLOT));
    let subtitles_x = show_subtitles.then(|| take(&mut edge, SLOT));
    if show_volume {
        volume(ui, edge, row_y, ctx, cb);
    }
    if let Some(x) = subtitles_x {
        subtitles_button(ui, pos2(x, row_y), ctx, cb);
    }
    if let Some(x) = audio_x {
        audio_button(ui, pos2(x, row_y), ctx, cb);
    }
    if let Some(x) = shuffle_x {
        shuffle_button(ui, pos2(x, row_y), ctx, cb);
    }
    if let Some(x) = loop_x {
        loop_button(ui, pos2(x, row_y), ctx, cb);
    }
    if let Some(x) = speed_x {
        speed_button(ui, pos2(x, row_y), ctx, cb);
    }
    if let Some(x) = playlist_x {
        playlist_button(ui, pos2(x, row_y), ctx, cb);
    }
    fullscreen_button(ui, pos2(fullscreen_x, row_y), ctx.opacity, cb);
}

/// Toolbar band with a centred title, and a QuickTime-style floating bar:
/// seek flanked by elapsed and remaining time, transport centred, volume
/// on the left, subtitles, speed and fullscreen on the right. The root
/// draws the traffic lights at the left and the pin at the right.
pub fn macos(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, cb: &mut UiCallbacks) {
    let area = ctx.area;
    if area.width() < 240.0 || area.height() < 200.0 {
        return;
    }
    let toolbar = Rect::from_min_size(area.min, Vec2::new(area.width(), TITLE_BAR));
    band(ui, toolbar, 208, ctx.opacity, false, false);
    // Centred in the window, with the 96pt traffic-light reserve mirrored
    // on the right so a long title clears the 48pt pin reserve too.
    title(
        ui,
        pos2(area.center().x, area.top() + TITLE_BAR / 2.0),
        Align2::CENTER_CENTER,
        area.width() - 192.0,
        ctx,
        theme::semibold(12.5),
        theme::foreground(),
    );

    let width = 800.0_f32.min((area.width() - 48.0).max(0.0));
    let rect = Rect::from_min_size(
        pos2(area.center().x - width / 2.0, area.bottom() - 24.0 - 96.0),
        Vec2::new(width, 96.0),
    );
    absorb(ui, rect, "macos-panel");
    theme::soft_shadow(ui.painter(), rect, 18.0, ctx.opacity);
    panel(ui, rect, 18.0, 218, ctx.opacity);

    let seek_y = rect.top() + 28.0;
    let elapsed_w = clock_width(ctx.state.position);
    let remaining_w = if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        clock_width(ctx.state.duration) + 8.0
    } else {
        0.0
    };
    elapsed(
        ui,
        pos2(rect.left() + 24.0, seek_y),
        ctx,
        theme::secondary(),
    );
    remaining_readout(
        ui,
        pos2(rect.right() - 24.0, seek_y),
        ctx.state,
        ctx.opacity,
    );
    seek(
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 24.0 + elapsed_w + 12.0, seek_y - 10.0),
            pos2(
                rect.right() - 24.0 - remaining_w - if remaining_w > 0.0 { 12.0 } else { 0.0 },
                seek_y + 10.0,
            ),
        ),
        ctx,
        cb,
        SeekStyle::Plain,
    );

    let row_y = rect.top() + 68.0;
    let inner_left = rect.left() + 24.0;
    let inner_right = rect.right() - 24.0;
    let inner = inner_right - inner_left;
    // The transport stays centred; each side cluster must fit in the half
    // that remains beside it.
    let side = (inner - 136.0) / 2.0;
    // The two sides compete only with the transport, not with each other,
    // so each degrades on its own: volume on the left, then speed and
    // subtitles on the right.
    let show_volume = VOLUME_W + GAP <= side;
    let mut show_speed = true;
    let mut show_subtitles = !ctx.state.subtitle_tracks.is_empty();
    let right_fits = |speed: bool, subtitles: bool| {
        cluster_width(1 + usize::from(subtitles), speed, false) + GAP <= side
    };
    if !right_fits(show_speed, show_subtitles) {
        show_speed = false;
    }
    if !right_fits(show_speed, show_subtitles) {
        show_subtitles = false;
    }

    if show_volume {
        volume(ui, inner_left + VOLUME_W, row_y, ctx, cb);
    }
    transport_centred(ui, rect.center().x, row_y, 40.0, ctx, cb);
    let mut edge = inner_right;
    let fullscreen_x = take(&mut edge, SLOT);
    let speed_x = show_speed.then(|| take(&mut edge, SPEED_W));
    let subtitles_x = show_subtitles.then(|| take(&mut edge, SLOT));
    if let Some(x) = subtitles_x {
        subtitles_button(ui, pos2(x, row_y), ctx, cb);
    }
    if let Some(x) = speed_x {
        speed_button(ui, pos2(x, row_y), ctx, cb);
    }
    fullscreen_button(ui, pos2(fullscreen_x, row_y), ctx.opacity, cb);
}

/// Title bar band with the title on the left (the root draws the window
/// buttons on the right), and a centred mica panel: seek, elapsed time on
/// the left, transport centred, volume, speed and fullscreen on the right.
pub fn fluent(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, cb: &mut UiCallbacks) {
    let area = ctx.area;
    if area.width() < 240.0 || area.height() < 200.0 {
        return;
    }
    let title_bar = Rect::from_min_size(area.min, Vec2::new(area.width(), TITLE_BAR));
    band(ui, title_bar, 232, ctx.opacity, false, false);
    // Reserve the root's window buttons (pin, minimise, maximise, close).
    let buttons_reserve = if ctx.fullscreen { 16.0 } else { 160.0 };
    title(
        ui,
        pos2(area.left() + 16.0, area.top() + TITLE_BAR / 2.0),
        Align2::LEFT_CENTER,
        area.width() - 16.0 - buttons_reserve,
        ctx,
        theme::sans(12.5),
        theme::secondary(),
    );

    let width = 640.0_f32.min((area.width() - 48.0).max(0.0));
    let rect = Rect::from_min_size(
        pos2(area.center().x - width / 2.0, area.bottom() - 24.0 - 88.0),
        Vec2::new(width, 88.0),
    );
    absorb(ui, rect, "fluent-panel");
    theme::soft_shadow(ui.painter(), rect, 10.0, ctx.opacity);
    panel(ui, rect, 10.0, 225, ctx.opacity);
    seek(
        ui,
        Rect::from_min_max(
            pos2(rect.left() + 24.0, rect.top() + 18.0),
            pos2(rect.right() - 24.0, rect.top() + 38.0),
        ),
        ctx,
        cb,
        SeekStyle::Plain,
    );

    let row_y = rect.top() + 62.0;
    let inner_left = rect.left() + 24.0;
    let inner_right = rect.right() - 24.0;
    let inner = inner_right - inner_left;
    let side = (inner - 124.0) / 2.0;
    let elapsed_w = clock_width(ctx.state.position);
    let mut show_volume = true;
    let mut show_speed = true;
    let fits = |volume: bool, speed: bool| cluster_width(1, speed, volume) + GAP <= side;
    if !fits(show_volume, show_speed) {
        show_volume = false;
    }
    if !fits(show_volume, show_speed) {
        show_speed = false;
    }

    if elapsed_w + GAP <= side {
        elapsed(ui, pos2(inner_left, row_y), ctx, theme::foreground());
    }
    transport_centred(ui, rect.center().x, row_y, 36.0, ctx, cb);
    let mut edge = inner_right;
    let fullscreen_x = take(&mut edge, SLOT);
    let speed_x = show_speed.then(|| take(&mut edge, SPEED_W));
    if show_volume {
        volume(ui, edge, row_y, ctx, cb);
    }
    if let Some(x) = speed_x {
        speed_button(ui, pos2(x, row_y), ctx, cb);
    }
    fullscreen_button(ui, pos2(fullscreen_x, row_y), ctx.opacity, cb);
}

/// Small card in the bottom-right corner: title, seek, then transport and
/// elapsed time on the left, volume and fullscreen on the right.
/// Secondary actions stay in the surface menu.
pub fn mini_card(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, cb: &mut UiCallbacks) {
    let area = ctx.area;
    if area.width() < 240.0 || area.height() < 200.0 {
        return;
    }
    let margin = if area.width() >= 416.0 { 24.0 } else { 16.0 };
    let width = 368.0_f32.min((area.width() - 2.0 * margin).max(0.0));
    let rect = Rect::from_min_size(
        pos2(
            area.right() - margin - width,
            area.bottom() - margin - 144.0,
        ),
        Vec2::new(width, 144.0),
    );
    absorb(ui, rect, "mini-card");
    theme::soft_shadow(ui.painter(), rect, 18.0, ctx.opacity);
    panel(ui, rect, 18.0, 232, ctx.opacity);

    let inner_left = rect.left() + 20.0;
    let inner_right = rect.right() - 20.0;
    let inner = inner_right - inner_left;
    title(
        ui,
        pos2(inner_left, rect.top() + 28.0),
        Align2::LEFT_CENTER,
        inner,
        ctx,
        theme::semibold(13.0),
        theme::foreground(),
    );
    seek(
        ui,
        Rect::from_min_max(
            pos2(inner_left, rect.top() + 54.0),
            pos2(inner_right, rect.top() + 74.0),
        ),
        ctx,
        cb,
        SeekStyle::Plain,
    );

    let row_y = rect.top() + 108.0;
    let elapsed_w = clock_width(ctx.state.position);
    // The card is sized so volume fits beside an elapsed readout; an
    // hour-long clock or a narrow window drops the volume group.
    let show_volume = 112.0 + 12.0 + elapsed_w + CLUSTER_GAP + VOLUME_W + GAP + SLOT <= inner;
    let transport_right = transport_play_first(ui, inner_left, row_y, ctx, cb);
    elapsed(
        ui,
        pos2(transport_right + 12.0, row_y),
        ctx,
        theme::secondary(),
    );
    let mut edge = inner_right;
    let fullscreen_x = take(&mut edge, SLOT);
    if show_volume {
        volume(ui, edge, row_y, ctx, cb);
    }
    fullscreen_button(ui, pos2(fullscreen_x, row_y), ctx.opacity, cb);
}

/// Halo around the picture with an island pill over it.
///
/// The playback state carries no sampled frame colour, so this is an
/// approximation: an accent glow along every edge, strongest at
/// the window edge and dissolving inward. It
/// follows the theme (and any custom accent) rather than the picture.
/// Each edge is one vertex-colour gradient — layered translucent rects
/// band and leave hard inner edges, which is exactly what a glow must
/// not do. The corners overlap and glow a little stronger, like light
/// spilling round a corner; with true gradients there is no seam.
pub fn ambient(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, cb: &mut UiCallbacks) {
    let area = ctx.area;
    if area.width() >= 240.0 && area.height() >= 180.0 {
        let side_w = 140.0_f32.min(area.width() * 0.12);
        let bottom_h = 130.0_f32.min(area.height() * 0.18);
        let top_h = 110.0_f32.min(area.height() * 0.15);
        let painter = ui.painter();
        let accent = theme::accent();
        // Peak alpha at the window edge; the stops below shape a soft
        // shoulder rather than a straight ramp.
        let peak = if theme::is_light() { 24.0 } else { 34.0 } * ctx.opacity.clamp(0.0, 1.0);
        let glow = |fraction: f32| {
            Color32::from_rgba_unmultiplied(
                accent.r(),
                accent.g(),
                accent.b(),
                (peak * fraction).round() as u8,
            )
        };
        // Edge-first stop profile, mirrored per side below.
        let inward = [
            (0.0, glow(1.0)),
            (0.38, glow(0.30)),
            (0.72, glow(0.08)),
            (1.0, glow(0.0)),
        ];
        let outward = [
            (0.0, glow(0.0)),
            (0.28, glow(0.08)),
            (0.62, glow(0.30)),
            (1.0, glow(1.0)),
        ];
        theme::fade_strip(
            painter,
            Rect::from_min_size(area.min, Vec2::new(side_w, area.height())),
            false,
            &inward,
        );
        theme::fade_strip(
            painter,
            Rect::from_min_size(
                pos2(area.right() - side_w, area.top()),
                Vec2::new(side_w, area.height()),
            ),
            false,
            &outward,
        );
        // Top edge too: without it the side glows start abruptly at
        // the top corners and the halo reads as a U, not a halo.
        theme::fade_strip(
            painter,
            Rect::from_min_size(area.min, Vec2::new(area.width(), top_h)),
            true,
            &inward,
        );
        theme::fade_strip(
            painter,
            Rect::from_min_size(
                pos2(area.left(), area.bottom() - bottom_h),
                Vec2::new(area.width(), bottom_h),
            ),
            true,
            &outward,
        );
    }
    island_pill(ui, ctx, cb, 202, 32.0, 760.0);
}
