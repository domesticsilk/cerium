//! Bar layouts: cinema, top deck, chapters, TV, Omarchy.
//!
//! Every layout arranges the shared controls from `super` and paints with
//! theme colours at `ctx.opacity`, so each one follows the active palette
//! in dark and light appearance. The Omarchy layout is the deliberate
//! exception: it carries its own Tokyo Night palette (Day in light
//! appearance), like a tiling-WM desktop sitting over the picture.

use egui::{pos2, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

use super::{
    fullscreen_button, play_button, playlist_button, seek, speed_button, subtitles_button,
    track_button, volume, LayoutCtx,
};
use crate::time::clock;
use crate::ui::controls::{self, fade, SeekStyle};
use crate::ui::{theme, UiCallbacks};

fn elapsed(ctx: &LayoutCtx<'_>) -> f64 {
    if ctx.state.position.is_finite() {
        ctx.state.position.max(0.0)
    } else {
        0.0
    }
}

fn fit(ui: &Ui, text: &str, font: FontId, max_width: f32) -> String {
    controls::fit_display_text(ui.painter(), text, font, Color32::WHITE, max_width)
}

fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

/// "12:34 / 29:47" at `pos`; the total drops out rather than painting past
/// `bound`. Returns the right edge of what was painted.
fn time_pair(ui: &Ui, pos: Pos2, ctx: &LayoutCtx<'_>, bound: f32) -> f32 {
    let font = theme::mono(12.0);
    let painter = ui.painter();
    let right = painter
        .text(
            pos,
            Align2::LEFT_CENTER,
            clock(elapsed(ctx)),
            font.clone(),
            fade(theme::foreground(), ctx.opacity),
        )
        .right();
    if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        let total = format!("/ {}", clock(ctx.state.duration));
        if right + 6.0 + text_width(ui, &total, font.clone()) <= bound {
            return painter
                .text(
                    pos2(right + 6.0, pos.y),
                    Align2::LEFT_CENTER,
                    total,
                    font,
                    fade(theme::tertiary(), ctx.opacity),
                )
                .right();
        }
    }
    right
}

/// Width the shared right-hand group (volume, speed, subtitles, playlist,
/// fullscreen) will take at this window width; pieces drop out in that
/// order as the window narrows, fullscreen last.
fn planned_right_width(width: f32) -> f32 {
    // Mirror `right_group`'s conditions exactly (32pt slots, a 44pt speed
    // button, a 104pt volume group, 8pt gaps) so text laid out against
    // this width can never slide under a button that is actually drawn.
    let mut planned = 32.0; // fullscreen
    if width >= 640.0 {
        planned += 8.0 + 32.0; // playlist
        planned += 8.0 + 32.0; // subtitles
    }
    if width >= 520.0 {
        planned += 8.0 + 44.0; // speed
    }
    if width >= 880.0 {
        planned += 8.0 + 104.0; // volume
    }
    planned
}

/// Volume / speed / subtitles / playlist / fullscreen, right-aligned so the
/// fullscreen slot ends at `right`. Matches `planned_right_width`.
fn right_group(
    ui: &mut Ui,
    ctx: &LayoutCtx<'_>,
    callbacks: &mut UiCallbacks,
    right: f32,
    row_y: f32,
) {
    let width = ctx.area.width();
    let mut edge = right;
    fullscreen_button(ui, pos2(edge - 16.0, row_y), ctx.opacity, callbacks);
    edge -= 32.0;
    if width >= 640.0 {
        edge -= 8.0;
        playlist_button(ui, pos2(edge - 16.0, row_y), ctx, callbacks);
        edge -= 32.0;
    }
    if width >= 640.0 {
        edge -= 8.0;
        subtitles_button(ui, pos2(edge - 16.0, row_y), ctx, callbacks);
        edge -= 32.0;
    }
    if width >= 520.0 {
        edge -= 8.0;
        speed_button(ui, pos2(edge - 22.0, row_y), ctx, callbacks);
        edge -= 44.0;
    }
    if width >= 880.0 {
        edge -= 8.0;
        volume(ui, edge, row_y, ctx, callbacks);
    }
}

/// Full-width opaque band with a hairline on one edge and a soft
/// shadow strip on the picture side, so the flush edge sits on the
/// picture instead of ending in a hard slab line. Opaque on purpose:
/// a translucent fill lets the pillarbox/video seam show through the
/// band as a vertical stripe.
fn band(ui: &Ui, rect: Rect, opacity: f32, hairline_at_top: bool) {
    let painter = ui.painter();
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
    painter.rect_filled(rect, 0.0, fade(theme::surface(), opacity));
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

/// Minimal cinema: a hairline seek on the bottom edge and the two clocks.
/// Title, scrim and centre transport come from the root; everything else
/// lives in the surface menu and on the keyboard.
pub fn cinema(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    // Both clocks in the same size and ink: the shared remaining readout
    // is a size larger and painted in `secondary`, which all but vanishes
    // on the light-mode scrim fog over a dark picture.
    let clock_y = area.bottom() - 27.0;
    let ink = fade(theme::on_video(), ctx.opacity);
    ui.painter().text(
        pos2(area.left() + 16.0, clock_y),
        Align2::LEFT_CENTER,
        clock(elapsed(ctx)),
        theme::mono(11.5),
        ink,
    );
    if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        let remaining = (ctx.state.duration - elapsed(ctx)).max(0.0);
        ui.painter().text(
            pos2(area.right() - 16.0, clock_y),
            Align2::RIGHT_CENTER,
            format!("-{}", clock(remaining)),
            theme::mono(11.5),
            ink,
        );
    }
    // Centre the line 7pt above the bottom edge so the hover thumb
    // (r 5.5) is not clipped by the window, and inset the ends a touch
    // so bookmark markers at fraction 0/1 are not half cut off.
    let track = Rect::from_min_max(
        pos2(area.left() + 4.0, area.bottom() - 14.0),
        pos2(area.right() - 4.0, area.bottom()),
    );
    // The unplayed hairline needs help over the picture in both
    // appearances; pull it toward the foreground ink.
    let mut colors = controls::BarColors::theme();
    colors.track = theme::mix(theme::hairline_strong(), theme::foreground(), 0.35);
    super::seek_colored(ui, track, ctx, callbacks, SeekStyle::Thin, colors);
}

/// Top deck: one band across the top — title, transport and time on the
/// left, the shared right-hand group, seek along the band's bottom edge.
/// The title row leaves the top-right corner to the window buttons.
pub fn top_deck(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    let band_rect = Rect::from_min_size(area.min, Vec2::new(area.width(), 104.0));
    band(ui, band_rect, ctx.opacity, false);
    // Swallow clicks and drags on the band below the title row: that
    // strip sits inside the root's video-click rect, so without this an
    // empty-band click toggles play and a drag moves the window.
    // Registered before the band's controls so they stay on top.
    let _ = ui.interact(
        Rect::from_min_max(pos2(area.left(), area.top() + 40.0), band_rect.max),
        ui.scope_id().with("top-deck-band"),
        Sense::click_and_drag(),
    );

    // Title row, centred in the root's 40pt title bar. Reserve the
    // window buttons' 160pt plus a gap on the right (drawn by the root
    // over this band), so a long title never touches them.
    let reserve = if ctx.fullscreen { 24.0 } else { 172.0 };
    let title_font = theme::semibold(13.0);
    let title = fit(
        ui,
        ctx.title,
        title_font.clone(),
        (area.width() - 24.0 - reserve).max(0.0),
    );
    ui.painter().text(
        pos2(area.left() + 24.0, area.top() + 20.0),
        Align2::LEFT_CENTER,
        title,
        title_font,
        fade(theme::foreground(), ctx.opacity),
    );

    let row_y = area.top() + 68.0;
    let left = area.left() + 24.0;
    track_button(
        ui,
        "previous",
        pos2(left + 18.0, row_y),
        36.0,
        false,
        theme::foreground(),
        ctx.opacity,
        callbacks,
    );
    play_button(
        ui,
        "play",
        pos2(left + 62.0, row_y),
        40.0,
        16.0,
        theme::foreground(),
        ctx.opacity,
        callbacks,
        ctx.state.playing,
    );
    track_button(
        ui,
        "next",
        pos2(left + 106.0, row_y),
        36.0,
        true,
        theme::foreground(),
        ctx.opacity,
        callbacks,
    );
    let right = area.right() - 24.0;
    let bound = right - planned_right_width(area.width()) - 16.0;
    if bound > left + 140.0 {
        time_pair(ui, pos2(left + 138.0, row_y), ctx, bound);
    }
    right_group(ui, ctx, callbacks, right, row_y);

    // Seek rides the band's bottom edge, full width.
    let track = Rect::from_min_max(
        pos2(area.left(), band_rect.bottom() - 8.0),
        pos2(area.right(), band_rect.bottom() + 8.0),
    );
    seek(ui, track, ctx, callbacks, SeekStyle::Plain);
}

/// Chapter segments: names above a segmented seek in a bottom panel, the
/// transport row underneath. Files without chapters get a plain seek and
/// the same row in a shorter panel.
pub fn chapters(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    let duration = if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        ctx.state.duration
    } else {
        0.0
    };
    let segmented = duration > 0.0 && ctx.state.chapters.len() > 1;
    let height = if segmented { 108.0 } else { 88.0 };
    let panel_rect = Rect::from_min_max(pos2(area.left(), area.bottom() - height), area.max);
    band(ui, panel_rect, ctx.opacity, true);

    let margin = if area.width() < 560.0 { 16.0 } else { 24.0 };
    let left = area.left() + margin;
    let right = area.right() - margin;
    let seek_y = panel_rect.top() + if segmented { 44.0 } else { 30.0 };
    let track = Rect::from_min_max(pos2(left, seek_y - 14.0), pos2(right, seek_y + 14.0));

    if segmented {
        chapter_labels(ui, ctx, track, duration);
    }
    seek(
        ui,
        track,
        ctx,
        callbacks,
        if segmented {
            SeekStyle::Segments
        } else {
            SeekStyle::Plain
        },
    );

    let row_y = area.bottom() - 28.0;
    play_button(
        ui,
        "play",
        pos2(left + 18.0, row_y),
        36.0,
        15.0,
        theme::foreground(),
        ctx.opacity,
        callbacks,
        ctx.state.playing,
    );
    track_button(
        ui,
        "previous",
        pos2(left + 60.0, row_y),
        36.0,
        false,
        theme::foreground(),
        ctx.opacity,
        callbacks,
    );
    track_button(
        ui,
        "next",
        pos2(left + 102.0, row_y),
        36.0,
        true,
        theme::foreground(),
        ctx.opacity,
        callbacks,
    );
    let bound = right - planned_right_width(area.width()) - 16.0;
    if bound > left + 132.0 {
        let mut edge = time_pair(ui, pos2(left + 132.0, row_y), ctx, bound);
        if let Some(chapter) = ctx.state.current_chapter() {
            let font = theme::sans(12.0);
            let max = bound - edge - 12.0;
            if max > 32.0 {
                let label = fit(ui, &format!("· {}", chapter.label()), font.clone(), max);
                edge = ui
                    .painter()
                    .text(
                        pos2(edge + 12.0, row_y),
                        Align2::LEFT_CENTER,
                        label,
                        font,
                        fade(theme::secondary(), ctx.opacity),
                    )
                    .right();
            }
        }
        let _ = edge;
    }
    right_group(ui, ctx, callbacks, right, row_y);
}

/// Chapter names above their segments, mirroring the segment geometry in
/// `controls::seek_bar`: starts sorted, a leading segment inserted when the
/// first chapter does not start at zero. Names truncate to their segment;
/// segments too narrow to read are left unlabelled.
fn chapter_labels(ui: &Ui, ctx: &LayoutCtx<'_>, track: Rect, duration: f64) {
    let mut starts: Vec<(f64, Option<&crate::state::Chapter>)> = ctx
        .state
        .chapters
        .iter()
        .filter(|chapter| {
            chapter.time.is_finite() && chapter.time >= 0.0 && chapter.time < duration
        })
        .map(|chapter| (chapter.time, Some(chapter)))
        .collect();
    starts.sort_by(|a, b| a.0.total_cmp(&b.0));
    starts.dedup_by(|a, b| a.0 == b.0);
    if starts.first().is_none_or(|first| first.0 > 0.0) {
        starts.insert(0, (0.0, None));
    }
    let position = elapsed(ctx);
    let label_y = track.top() - 6.0;
    for (index, (start, chapter)) in starts.iter().enumerate() {
        let end = starts.get(index + 1).map_or(duration, |(next, _)| *next);
        let x0 = track.left() + track.width() * (*start / duration) as f32;
        let x1 = track.left() + track.width() * (end / duration) as f32;
        let Some(chapter) = chapter else { continue };
        let current = position >= *start && position < end;
        // Never paint past the track's right edge: `fit` returns at
        // least an ellipsis, which would otherwise spill out of a
        // narrow final segment.
        let available = (x1 - x0 - 6.0).min(track.right() - x0 - 4.0);
        if available < 24.0 && !current {
            continue;
        }
        if available < 10.0 {
            continue;
        }
        let font = if current {
            theme::semibold(11.0)
        } else {
            theme::sans(11.0)
        };
        let color = if current {
            theme::accent()
        } else {
            theme::secondary()
        };
        let label = fit(ui, &chapter.label(), font.clone(), available.max(0.0));
        if label.is_empty() {
            continue;
        }
        ui.painter().text(
            pos2(x0 + 2.0, label_y),
            Align2::LEFT_CENTER,
            label,
            font,
            fade(color, ctx.opacity),
        );
    }
}

/// Scaled previous/next glyph (the shared one is drawn for 32pt slots).
fn draw_track_scaled(
    painter: &egui::Painter,
    center: Pos2,
    forward: bool,
    scale: f32,
    color: Color32,
) {
    let dir = if forward { 1.0 } else { -1.0 };
    painter.rect_filled(
        Rect::from_center_size(
            pos2(center.x + dir * 8.0 * scale, center.y),
            Vec2::new(2.5 * scale, 14.0 * scale),
        ),
        scale,
        color,
    );
    let back = center.x - dir * 7.0 * scale;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(center.x + dir * 4.0 * scale, center.y),
            pos2(back, center.y - 7.0 * scale),
            pos2(back, center.y + 7.0 * scale),
        ],
        color,
        Stroke::NONE,
    ));
}

fn draw_gear_scaled(painter: &egui::Painter, center: Pos2, scale: f32, color: Color32) {
    // Short, thick teeth around a clear ring: long thin spokes read as
    // a sun, not a gear, at leanback size.
    painter.circle_stroke(center, 4.0 * scale, Stroke::new(1.6 * scale, color));
    for i in 0..8 {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [center + dir * 6.0 * scale, center + dir * 8.2 * scale],
            Stroke::new(2.2 * scale, color),
        );
    }
}

fn draw_fullscreen_scaled(painter: &egui::Painter, center: Pos2, scale: f32, color: Color32) {
    let stroke = Stroke::new(1.5 * scale, color);
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = center + Vec2::new(sx * 7.0 * scale, sy * 7.0 * scale);
        painter.line_segment([corner, corner - Vec2::new(sx * 4.0 * scale, 0.0)], stroke);
        painter.line_segment([corner, corner - Vec2::new(0.0, sy * 4.0 * scale)], stroke);
    }
}

/// Large circular button for the TV layout; the caller draws the glyph and
/// handles the click or popup.
fn circle_button(
    ui: &mut Ui,
    id: &str,
    label: &str,
    center: Pos2,
    diameter: f32,
    fill: Color32,
    opacity: f32,
) -> Response {
    let response = ui.interact(
        Rect::from_center_size(center, Vec2::splat(diameter)),
        ui.scope_id().with(id),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let painter = ui.painter();
    // The discs float over the scrim; without a shadow their translucent
    // fill ends in a hard circle against the picture.
    theme::soft_shadow(
        painter,
        Rect::from_center_size(center, Vec2::splat(diameter)),
        diameter / 2.0,
        opacity,
    );
    painter.circle_filled(center, diameter / 2.0, fade(fill, opacity));
    if response.hovered() {
        painter.circle_filled(center, diameter / 2.0, fade(theme::hover_wash(), opacity));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.is_pointer_button_down_on() {
        painter.circle_filled(
            center,
            diameter / 2.0,
            fade(Color32::from_black_alpha(40), opacity),
        );
    }
    painter.circle_stroke(
        center,
        diameter / 2.0 - 0.5,
        Stroke::new(1.0, fade(theme::edge(), opacity)),
    );
    controls::focus_ring(ui, &response, diameter / 2.0, opacity);
    response.clone().on_hover_text(label);
    response
}

/// TV leanback: big title and meta line bottom-left, a thick seek, and a
/// row of large circular buttons with the clock on the right.
pub fn tv(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    // Always a dark scrim, leanback-style: the shared scrim is a white
    // wash in light appearance, which reads as a grey fog slab over the
    // pillarbox and leaves the near-white title invisible over bright
    // video. `on_scrim` ink is light in both appearances.
    let wash =
        |alpha: f32| Color32::from_black_alpha((alpha * ctx.opacity.clamp(0.0, 1.0)).round() as u8);
    theme::fade_strip(
        ui.painter(),
        Rect::from_min_max(
            pos2(area.left(), (area.bottom() - 320.0).max(area.top())),
            area.max,
        ),
        true,
        &[
            (0.0, Color32::TRANSPARENT),
            (0.42, wash(96.0)),
            (1.0, wash(198.0)),
        ],
    );
    let margin = if area.width() < 640.0 { 24.0 } else { 48.0 };
    let left = area.left() + margin;
    let right = area.right() - margin;
    let seek_y = area.bottom() - 122.0;
    let row_y = area.bottom() - 56.0;

    let title_size = if area.width() < 640.0 { 26.0 } else { 34.0 };
    let title_font = theme::display(title_size);
    let title = fit(ui, ctx.title, title_font.clone(), right - left);
    ui.painter().text(
        pos2(left, seek_y - 62.0),
        Align2::LEFT_CENTER,
        title,
        title_font,
        fade(theme::on_scrim(), ctx.opacity),
    );
    // The one time readout on this layout, tabular mono so the digits do
    // not jitter; the chapter name joins it when there is one.
    let mut meta = if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        format!("{} / {}", clock(elapsed(ctx)), clock(ctx.state.duration))
    } else {
        clock(elapsed(ctx))
    };
    if let Some(chapter) = ctx.state.current_chapter() {
        meta = format!("{meta}  ·  {}", chapter.label());
    }
    let meta = fit(ui, &meta, theme::mono(13.5), right - left);
    ui.painter().text(
        pos2(left, seek_y - 30.0),
        Align2::LEFT_CENTER,
        meta,
        theme::mono(13.5),
        fade(theme::on_scrim(), ctx.opacity * 0.75),
    );

    // Thick underlay in the seek's own colours; the shared seek paints its
    // line, markers and thumb over the middle of it. The unplayed colour
    // is pulled toward the foreground so it stays visible on the dark
    // scrim in both appearances.
    let track = Rect::from_min_max(pos2(left, seek_y - 14.0), pos2(right, seek_y + 14.0));
    let unplayed = theme::mix(theme::hairline_strong(), theme::foreground(), 0.3);
    let painter = ui.painter();
    painter.rect_filled(
        Rect::from_center_size(track.center(), Vec2::new(track.width(), 8.0)),
        4.0,
        fade(unplayed, ctx.opacity),
    );
    if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        let fraction = (elapsed(ctx) / ctx.state.duration).clamp(0.0, 1.0) as f32;
        if fraction > 0.0 {
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(track.left(), seek_y - 4.0),
                    Vec2::new(track.width() * fraction, 8.0),
                ),
                4.0,
                fade(theme::accent(), ctx.opacity),
            );
        }
    }
    let mut colors = controls::BarColors::theme();
    colors.track = unplayed;
    super::seek_colored(ui, track, ctx, callbacks, SeekStyle::Plain, colors);

    // Buttons are 64pt hit targets; CC and settings drop out first when
    // the row would crowd the clock, and the discs shrink on narrow
    // windows so fullscreen is never clipped off the right edge.
    let (diameter, gap) = if area.width() < 400.0 {
        (56.0, 10.0)
    } else {
        (64.0, 14.0)
    };
    let glyph_scale = diameter / 40.0;
    let show_extras = area.width() >= 640.0;
    let mut x = left + diameter / 2.0;
    let fill = theme::panel_alpha(215);
    let glyph = fade(theme::foreground(), ctx.opacity);

    let previous = circle_button(
        ui,
        "previous",
        "Previous",
        pos2(x, row_y),
        diameter,
        fill,
        ctx.opacity,
    );
    draw_track_scaled(ui.painter(), pos2(x, row_y), false, glyph_scale, glyph);
    if previous.clicked() {
        (callbacks.on_previous)();
    }
    x += diameter + gap;

    let play_center = pos2(x, row_y);
    let play_fill = theme::foreground();
    let play = circle_button(
        ui,
        "play",
        if ctx.state.playing { "Pause" } else { "Play" },
        play_center,
        diameter,
        play_fill,
        ctx.opacity,
    );
    if play.hovered() {
        // Accent fill for the focused disc; redraw the hairline the fill
        // covers so the edge stays crisp.
        ui.painter().circle_filled(
            play_center,
            diameter / 2.0,
            fade(theme::accent(), ctx.opacity),
        );
        ui.painter().circle_stroke(
            play_center,
            diameter / 2.0 - 0.5,
            Stroke::new(1.0, fade(theme::edge(), ctx.opacity)),
        );
    }
    let play_glyph = fade(theme::background(), ctx.opacity);
    controls::draw_play_pause(
        ui,
        ui.scope_id().with("tv-play-morph"),
        play_center,
        23.0 * diameter / 64.0,
        ctx.state.playing,
        play_glyph,
    );
    if play.clicked() {
        (callbacks.on_toggle_play)();
    }
    x += diameter + gap;

    let next = circle_button(
        ui,
        "next",
        "Next",
        pos2(x, row_y),
        diameter,
        fill,
        ctx.opacity,
    );
    draw_track_scaled(ui.painter(), pos2(x, row_y), true, glyph_scale, glyph);
    if next.clicked() {
        (callbacks.on_next)();
    }
    x += diameter + gap;

    if show_extras {
        let cc = circle_button(
            ui,
            "subtitles",
            "Subtitles",
            pos2(x, row_y),
            diameter,
            fill,
            ctx.opacity,
        );
        ui.painter().text(
            pos2(x, row_y),
            Align2::CENTER_CENTER,
            "CC",
            theme::semibold(15.0),
            glyph,
        );
        if ctx.state.subtitles_shown() {
            ui.painter().circle_filled(
                pos2(x + 14.0, row_y + 14.0),
                3.0,
                fade(theme::accent(), ctx.opacity),
            );
        }
        controls::subtitle_popup(ui, &cc, ctx.state, callbacks);
        x += diameter + gap;

        let settings = circle_button(
            ui,
            "settings",
            "Settings",
            pos2(x, row_y),
            diameter,
            fill,
            ctx.opacity,
        );
        draw_gear_scaled(ui.painter(), pos2(x, row_y), glyph_scale, glyph);
        if settings.clicked() {
            (callbacks.on_settings)();
        }
        x += diameter + gap;
    }

    let fullscreen = circle_button(
        ui,
        "fullscreen",
        "Fullscreen",
        pos2(x, row_y),
        diameter,
        fill,
        ctx.opacity,
    );
    draw_fullscreen_scaled(ui.painter(), pos2(x, row_y), glyph_scale, glyph);
    if fullscreen.clicked() {
        (callbacks.on_fullscreen)();
    }
}

// Omarchy chrome, after the real distro rather than the idea of it:
// a flat 28pt waybar (title left, clock centre, small icon modules
// right), a flat bottom band with a thin square seek bar and drawn
// glyph icons, Tokyo Night colours locked in both appearances (Day in
// light), sharp corners everywhere, hairline separators, and Hyprland's
// solid 2px focused-window border. No workspace numbers, no gradients,
// no glow, no bracketed text buttons: quiet, sparse, lots of air.
struct OmarchyPalette {
    bg: Color32,
    surface: Color32,
    border: Color32,
    fg: Color32,
    dim: Color32,
    track: Color32,
    accent: Color32,
    hover: Color32,
}

fn omarchy_palette() -> OmarchyPalette {
    // The accent comes from the theme's Omarchy slot so the seek, border
    // and dots match the shared popups (the light Day blue used to
    // differ). `dim` is lifted off the Tokyo Night comment colour,
    // which sits near 2.8:1 on the dark band at 12pt, and the seek /
    // volume track gets the brighter hairline-strong tone instead of
    // the border colour so the unplayed run stays visible.
    if theme::is_light() {
        // Tokyo Night Day.
        OmarchyPalette {
            bg: Color32::from_rgb(225, 226, 231),
            surface: Color32::from_rgb(213, 214, 219),
            border: Color32::from_rgb(168, 174, 203),
            fg: Color32::from_rgb(52, 59, 88),
            dim: Color32::from_rgb(80, 88, 120),
            track: Color32::from_rgb(140, 149, 184),
            accent: theme::accent(),
            hover: Color32::from_rgb(196, 200, 218),
        }
    } else {
        // Tokyo Night.
        OmarchyPalette {
            bg: Color32::from_rgb(26, 27, 38),
            surface: Color32::from_rgb(36, 40, 59),
            border: Color32::from_rgb(65, 72, 104),
            fg: Color32::from_rgb(169, 177, 214),
            dim: Color32::from_rgb(115, 122, 162),
            track: Color32::from_rgb(86, 95, 137),
            accent: theme::accent(),
            hover: Color32::from_rgb(41, 46, 66),
        }
    }
}

impl OmarchyPalette {
    fn bar_colors(&self) -> controls::BarColors {
        controls::BarColors {
            track: self.track,
            accent: self.accent,
            fg: self.fg,
            dim: self.dim,
            surface: self.surface,
            edge: self.border,
            hover: self.hover,
            square: true,
        }
    }
}

/// Waybar-module icon button: flat square hit rect, hover is a subtle
/// surface lighten, no wash circle. The caller draws the glyph over it.
fn omarchy_module(
    ui: &mut Ui,
    id: &str,
    label: &str,
    rect: Rect,
    palette: &OmarchyPalette,
    opacity: f32,
) -> Response {
    let response = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if response.hovered() || response.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(rect, 0.0, fade(palette.hover, opacity));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    controls::focus_ring_colored(ui, &response, 0.0, opacity, palette.accent);
    response.clone().on_hover_text(label);
    response
}

/// Omarchy: flat waybar on top, flat band at the bottom, solid accent
/// border around the picture.
pub fn omarchy(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    let opacity = ctx.opacity;
    let palette = omarchy_palette();
    let painter = ui.painter().clone();
    let width = area.width();
    // The root draws the window buttons over the top-right corner.
    let reserve = if ctx.fullscreen { 12.0 } else { 168.0 };

    // Waybar: 28pt, flat, hairline underneath.
    let bar = Rect::from_min_max(area.min, pos2(area.right(), area.top() + 28.0));
    painter.rect_filled(bar, 0.0, fade(palette.bg, opacity));
    painter.line_segment(
        [
            pos2(area.left(), bar.bottom() - 0.5),
            pos2(area.right(), bar.bottom() - 0.5),
        ],
        Stroke::new(1.0, fade(palette.border, opacity)),
    );
    let bar_y = area.top() + 14.0;

    // Right modules first, so the title and clock can shrink around them:
    // speed readout, bookmark, playlist. Small, airy, waybar-sized.
    let mut right_edge = area.right() - reserve;
    if width >= 640.0 {
        let rect = Rect::from_center_size(pos2(right_edge - 14.0, bar_y), Vec2::splat(28.0));
        let playlist = omarchy_module(ui, "queue", "Playlist", rect, &palette, opacity);
        controls::draw_list(&painter, rect.center(), fade(palette.fg, opacity));
        controls::playlist_popup(
            ui,
            &playlist,
            ctx.playlist,
            ctx.shader_preset,
            callbacks,
            ctx.update_version,
        );
        right_edge = rect.left() - 4.0;

        let rect = Rect::from_center_size(pos2(right_edge - 14.0, bar_y), Vec2::splat(28.0));
        let bookmark = omarchy_module(ui, "bookmarks", "Bookmarks", rect, &palette, opacity);
        super::draw_bookmark_icon(&painter, rect.center(), fade(palette.fg, opacity));
        if bookmark.clicked() {
            (callbacks.on_bookmarks)();
        }
        right_edge = rect.left() - 4.0;
    }
    if width >= 520.0 {
        let speed_text = controls::format_speed(ctx.state.speed);
        let speed_width = text_width(ui, &speed_text, theme::mono(12.0)) + 16.0;
        let rect = Rect::from_center_size(
            pos2(right_edge - speed_width / 2.0, bar_y),
            Vec2::new(speed_width, 28.0),
        );
        let speed = omarchy_module(ui, "speed", "Playback speed", rect, &palette, opacity);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            speed_text,
            theme::mono(12.0),
            fade(palette.fg, opacity),
        );
        controls::speed_popup(ui, &speed, ctx.state, ctx.custom_speed, callbacks);
        right_edge = rect.left() - 4.0;
    }

    // Centre clock: elapsed / total, mono, like waybar's clock module.
    let clock_font = theme::mono(12.0);
    let elapsed_text = clock(elapsed(ctx));
    let total_text = if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        format!("/ {}", clock(ctx.state.duration))
    } else {
        String::new()
    };
    let clock_width = text_width(ui, &elapsed_text, clock_font.clone())
        + if total_text.is_empty() {
            0.0
        } else {
            6.0 + text_width(ui, &total_text, clock_font.clone())
        };
    let show_clock = width >= 560.0 && area.center().x + clock_width / 2.0 + 16.0 < right_edge;
    if show_clock {
        let x = painter
            .text(
                pos2(area.center().x - clock_width / 2.0, bar_y),
                Align2::LEFT_CENTER,
                &elapsed_text,
                clock_font.clone(),
                fade(palette.fg, opacity),
            )
            .right();
        if !total_text.is_empty() {
            painter.text(
                pos2(x + 6.0, bar_y),
                Align2::LEFT_CENTER,
                total_text,
                clock_font,
                fade(palette.dim, opacity),
            );
        }
    }

    // Title on the left, mono, truncated clear of the clock and modules.
    let title_bound = if show_clock {
        area.center().x - clock_width / 2.0 - 16.0
    } else {
        right_edge - 12.0
    };
    let title = if ctx.title.trim().is_empty() {
        "cerium"
    } else {
        ctx.title.trim()
    };
    let title = fit(
        ui,
        title,
        theme::mono(12.0),
        (title_bound - area.left() - 12.0).max(0.0),
    );
    if !title.is_empty() {
        painter.text(
            pos2(area.left() + 12.0, bar_y),
            Align2::LEFT_CENTER,
            title,
            theme::mono(12.0),
            fade(palette.fg, opacity),
        );
    }

    // Bottom band: flat, hairline on top, thin square seek, glyph row.
    let band = Rect::from_min_max(pos2(area.left(), area.bottom() - 64.0), area.max);
    painter.rect_filled(band, 0.0, fade(palette.bg, opacity));
    painter.line_segment(
        [
            pos2(area.left(), band.top() + 0.5),
            pos2(area.right(), band.top() + 0.5),
        ],
        Stroke::new(1.0, fade(palette.border, opacity)),
    );
    let track = Rect::from_min_max(
        pos2(area.left() + 12.0, band.top() + 8.0),
        pos2(area.right() - 12.0, band.top() + 28.0),
    );
    super::seek_colored(
        ui,
        track,
        ctx,
        callbacks,
        SeekStyle::Flat,
        palette.bar_colors(),
    );

    let row_y = area.bottom() - 18.0;
    let mut x = area.left() + 8.0;

    // Transport: drawn glyphs, 32pt modules with air between them.
    let previous_rect = Rect::from_center_size(pos2(x + 16.0, row_y), Vec2::splat(32.0));
    let previous = omarchy_module(ui, "previous", "Previous", previous_rect, &palette, opacity);
    super::draw_track_icon(
        &painter,
        previous_rect.center(),
        false,
        fade(palette.fg, opacity),
    );
    if previous.clicked() {
        (callbacks.on_previous)();
    }
    x = previous_rect.right() + 6.0;

    let play_rect = Rect::from_center_size(pos2(x + 16.0, row_y), Vec2::splat(32.0));
    let play_label = if ctx.state.playing { "Pause" } else { "Play" };
    let play = omarchy_module(ui, "play", play_label, play_rect, &palette, opacity);
    controls::draw_play_pause(
        ui,
        ui.scope_id().with("play").with("morph"),
        play_rect.center(),
        14.0,
        ctx.state.playing,
        fade(palette.fg, opacity),
    );
    if play.clicked() {
        (callbacks.on_toggle_play)();
    }
    x = play_rect.right() + 6.0;

    let next_rect = Rect::from_center_size(pos2(x + 16.0, row_y), Vec2::splat(32.0));
    let next = omarchy_module(ui, "next", "Next", next_rect, &palette, opacity);
    super::draw_track_icon(
        &painter,
        next_rect.center(),
        true,
        fade(palette.fg, opacity),
    );
    if next.clicked() {
        (callbacks.on_next)();
    }
    x = next_rect.right();

    // Current chapter, quiet dim text after the transport. Reserve
    // exactly what the right group below will take (margin, fullscreen,
    // volume percent + slider, audio, subtitles) instead of a flat
    // guess that truncated the label early.
    if width >= 760.0 {
        if let Some(chapter) = ctx.state.current_chapter() {
            let font = theme::sans(12.0);
            let mut reserve = 8.0 + 32.0 + 6.0;
            if width >= 560.0 {
                reserve += 32.0 + 8.0 + 104.0 + 7.0;
            }
            if width >= 640.0 && !ctx.state.audio_tracks.is_empty() {
                reserve += 32.0 + 6.0;
            }
            if width >= 520.0 {
                reserve += 32.0;
            }
            let max = area.right() - reserve - 16.0 - (x + 16.0);
            if max > 40.0 {
                let label = fit(ui, &chapter.label(), font.clone(), max);
                if !label.is_empty() {
                    painter.text(
                        pos2(x + 16.0, row_y),
                        Align2::LEFT_CENTER,
                        label,
                        font,
                        fade(palette.dim, opacity),
                    );
                }
            }
        }
    }

    // Right group: subtitles, audio, volume with percent, fullscreen.
    let mut edge = area.right() - 8.0;
    let fullscreen_rect = Rect::from_center_size(pos2(edge - 16.0, row_y), Vec2::splat(32.0));
    let fullscreen = omarchy_module(
        ui,
        "fullscreen",
        "Fullscreen",
        fullscreen_rect,
        &palette,
        opacity,
    );
    controls::draw_fullscreen(
        &painter,
        fullscreen_rect.center(),
        fade(palette.fg, opacity),
    );
    if fullscreen.clicked() {
        (callbacks.on_fullscreen)();
    }
    edge = fullscreen_rect.left() - 6.0;

    if width >= 560.0 {
        // Volume percent, mono, right of the slider like a waybar module.
        let volume_max = if ctx.state.volume_max.is_finite() {
            ctx.state.volume_max.max(1.0)
        } else {
            100.0
        };
        let volume = if ctx.state.volume.is_finite() {
            ctx.state.volume.clamp(0.0, volume_max)
        } else {
            0.0
        };
        let percent = if ctx.state.muted {
            "--%".to_string()
        } else {
            format!("{}%", (volume / volume_max * 100.0).round() as i64)
        };
        let percent_width = text_width(ui, &percent, theme::mono(12.0));
        painter.text(
            pos2(edge - percent_width, row_y),
            Align2::LEFT_CENTER,
            percent,
            theme::mono(12.0),
            fade(
                if ctx.state.muted {
                    palette.dim
                } else {
                    palette.fg
                },
                opacity,
            ),
        );
        edge -= percent_width + 8.0;
        // Mute slot + 70pt slider ending at `edge`.
        super::volume_colored(ui, edge, row_y, ctx, callbacks, palette.bar_colors());
        edge -= 70.0 + 35.0 + 6.0;
    }

    if width >= 640.0 && !ctx.state.audio_tracks.is_empty() {
        let rect = Rect::from_center_size(pos2(edge - 16.0, row_y), Vec2::splat(32.0));
        let audio = omarchy_module(ui, "audio-track", "Audio track", rect, &palette, opacity);
        controls::draw_waveform(&painter, rect.center(), fade(palette.fg, opacity));
        controls::audio_popup(ui, &audio, ctx.state, callbacks);
        edge = rect.left() - 6.0;
    }

    if width >= 520.0 {
        let rect = Rect::from_center_size(pos2(edge - 16.0, row_y), Vec2::splat(32.0));
        let subtitles = omarchy_module(ui, "subtitles", "Subtitles", rect, &palette, opacity);
        let cc_color = if ctx.state.subtitles_shown() {
            palette.fg
        } else {
            palette.dim
        };
        controls::draw_cc(&painter, rect.center(), fade(cc_color, opacity));
        if ctx.state.subtitles_shown() {
            painter.rect_filled(
                Rect::from_center_size(rect.center() + Vec2::new(9.0, 8.0), Vec2::splat(3.0)),
                0.0,
                fade(palette.accent, opacity),
            );
        }
        controls::subtitle_popup(ui, &subtitles, ctx.state, callbacks);
    }

    // Hyprland focused-window border: solid 2px accent, nothing else.
    painter.rect_stroke(
        area.shrink(1.0),
        0.0,
        Stroke::new(2.0, fade(palette.accent, opacity)),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::planned_right_width;

    #[test]
    fn planned_right_width_matches_drawn_group() {
        // Fullscreen only, then speed, then playlist + subtitles, then
        // volume; each step adds the slot plus its 8pt gap.
        assert_eq!(planned_right_width(400.0), 32.0);
        assert_eq!(planned_right_width(519.0), 32.0);
        assert_eq!(planned_right_width(520.0), 84.0);
        assert_eq!(planned_right_width(639.0), 84.0);
        assert_eq!(planned_right_width(640.0), 164.0);
        assert_eq!(planned_right_width(879.0), 164.0);
        assert_eq!(planned_right_width(880.0), 276.0);
        assert_eq!(planned_right_width(1280.0), 276.0);
    }
}
