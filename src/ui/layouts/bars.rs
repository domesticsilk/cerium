//! Bar layouts: cinema, top deck, chapters, TV, terminal.
//!
//! Every layout arranges the shared controls from `super` and paints with
//! theme colours at `ctx.opacity`, so each one follows the active palette
//! in dark and light appearance. The terminal layout is the deliberate
//! exception: its chrome stays green-on-black in both appearances, like a
//! real terminal window sitting over the picture.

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
    // 32pt slots, a 44pt speed button, a ~104pt volume group, 8pt gaps.
    if width >= 880.0 {
        104.0 + 8.0 + 44.0 + 8.0 + 32.0 + 8.0 + 32.0 + 8.0 + 32.0
    } else if width >= 760.0 {
        44.0 + 8.0 + 32.0 + 8.0 + 32.0 + 8.0 + 32.0
    } else if width >= 640.0 {
        44.0 + 8.0 + 32.0 + 8.0 + 32.0
    } else if width >= 520.0 {
        44.0 + 8.0 + 32.0
    } else {
        32.0
    }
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

/// Full-width translucent band with a hairline on one edge and a soft
/// shadow strip on the picture side, so the flush edge sits on the
/// picture instead of ending in a hard slab line.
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
    painter.rect_filled(rect, 0.0, fade(theme::panel_alpha(242), opacity));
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
    let clock_y = area.bottom() - 26.0;
    ui.painter().text(
        pos2(area.left() + 16.0, clock_y),
        Align2::LEFT_CENTER,
        clock(elapsed(ctx)),
        theme::mono(11.5),
        fade(theme::on_video(), ctx.opacity),
    );
    super::remaining_readout(
        ui,
        pos2(area.right() - 16.0, clock_y),
        ctx.state,
        ctx.opacity,
    );
    let track = Rect::from_min_max(
        pos2(area.left(), area.bottom() - 12.0),
        pos2(area.right(), area.bottom() + 2.0),
    );
    seek(ui, track, ctx, callbacks, SeekStyle::Thin);
}

/// Top deck: one band across the top — title, transport and time on the
/// left, the shared right-hand group, seek along the band's bottom edge.
/// The title row leaves the top-right corner to the window buttons.
pub fn top_deck(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    let band_rect = Rect::from_min_size(area.min, Vec2::new(area.width(), 104.0));
    band(ui, band_rect, ctx.opacity, false);

    // Title row, centred in the root's 40pt title bar. Reserve 160pt on
    // the right for the window buttons (drawn by the root over this band).
    let reserve = if ctx.fullscreen { 24.0 } else { 160.0 };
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
        pos2(left + 58.0, row_y),
        36.0,
        false,
        theme::foreground(),
        ctx.opacity,
        callbacks,
    );
    track_button(
        ui,
        "next",
        pos2(left + 98.0, row_y),
        36.0,
        true,
        theme::foreground(),
        ctx.opacity,
        callbacks,
    );
    let bound = right - planned_right_width(area.width()) - 16.0;
    if bound > left + 128.0 {
        let mut edge = time_pair(ui, pos2(left + 128.0, row_y), ctx, bound);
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
        let available = x1 - x0 - 6.0;
        if available < 24.0 && !current {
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
    painter.circle_stroke(center, 3.2 * scale, Stroke::new(1.5 * scale, color));
    for i in 0..8 {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [center + dir * 5.5 * scale, center + dir * 8.5 * scale],
            Stroke::new(1.8 * scale, color),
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
    controls::scrim(
        ui,
        Rect::from_min_max(pos2(area.left(), area.bottom() - 320.0), area.max),
        ctx.opacity,
        false,
        1.25,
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
    // line, markers and thumb over the middle of it.
    let track = Rect::from_min_max(pos2(left, seek_y - 14.0), pos2(right, seek_y + 14.0));
    let painter = ui.painter();
    painter.rect_filled(
        Rect::from_center_size(track.center(), Vec2::new(track.width(), 8.0)),
        4.0,
        fade(theme::hairline_strong(), ctx.opacity),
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
    seek(ui, track, ctx, callbacks, SeekStyle::Plain);

    // Buttons are 64pt hit targets; CC and settings drop out first when
    // the row would crowd the clock.
    let diameter = 64.0;
    let gap = 14.0;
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
    draw_track_scaled(ui.painter(), pos2(x, row_y), false, 1.6, glyph);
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
        23.0,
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
    draw_track_scaled(ui.painter(), pos2(x, row_y), true, 1.6, glyph);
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
        draw_gear_scaled(ui.painter(), pos2(x, row_y), 1.6, glyph);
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
    draw_fullscreen_scaled(ui.painter(), pos2(x, row_y), 1.6, glyph);
    if fullscreen.clicked() {
        (callbacks.on_fullscreen)();
    }
}

// Terminal chrome is green-on-black regardless of palette or appearance:
// a terminal window does not repaint itself for the room lighting. The
// seek keeps the theme accent, which stays readable on the black band.
const TERM_BG: Color32 = Color32::from_rgb(4, 10, 6);
const TERM_FG: Color32 = Color32::from_rgb(80, 255, 140);
const TERM_DIM: Color32 = Color32::from_rgb(38, 140, 78);

fn term_text(ui: &Ui, text: &str, x: f32, y: f32, color: Color32, opacity: f32) -> f32 {
    ui.painter()
        .text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            text,
            theme::mono(13.0),
            fade(color, opacity),
        )
        .right()
}

/// Monospace text button; hover inverts it, terminal-style. Returns the
/// response and the right edge.
fn term_button(
    ui: &mut Ui,
    id: &str,
    label: &str,
    text: &str,
    pos: Pos2,
    color: Color32,
    opacity: f32,
) -> (Response, f32) {
    let font = theme::mono(13.0);
    let width = text_width(ui, text, font.clone()) + 10.0;
    let rect = Rect::from_center_size(pos2(pos.x + width / 2.0, pos.y), Vec2::new(width, 30.0));
    let response = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let painter = ui.painter();
    let text_color = if response.hovered() || response.is_pointer_button_down_on() {
        painter.rect_filled(rect, 0.0, fade(TERM_FG, opacity));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        TERM_BG
    } else {
        color
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        fade(text_color, opacity),
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            0.0,
            Stroke::new(1.5, fade(TERM_FG, opacity)),
            egui::StrokeKind::Outside,
        );
    }
    response.clone().on_hover_text(label);
    (response, rect.right())
}

/// Terminal: `> cerium` and the title in a black strip top-left, a black
/// bottom band with the seek and a row of bracketed text buttons.
pub fn terminal(ui: &mut Ui, ctx: &mut LayoutCtx<'_>, callbacks: &mut UiCallbacks) {
    let area = ctx.area;
    let opacity = ctx.opacity;

    // Top strip sized to its text, so the window buttons keep the corner.
    let header_font = theme::mono(13.0);
    let header = if ctx.title.trim().is_empty() {
        "> cerium".to_string()
    } else {
        format!("> cerium  {}", ctx.title.trim())
    };
    let header = fit(
        ui,
        &header,
        header_font.clone(),
        (area.width() - 196.0).max(0.0),
    );
    if !header.is_empty() {
        let width = text_width(ui, &header, header_font.clone()) + 28.0;
        let strip = Rect::from_min_size(area.min, Vec2::new(width, 40.0));
        // A terminal window over the picture still casts a shadow; the
        // square corners stay, only the hard edge softens.
        theme::soft_shadow(ui.painter(), strip, 0.0, opacity);
        ui.painter().rect_filled(strip, 0.0, fade(TERM_BG, opacity));
        ui.painter().line_segment(
            [
                pos2(strip.left(), strip.bottom() - 0.5),
                pos2(strip.right(), strip.bottom() - 0.5),
            ],
            Stroke::new(1.0, fade(TERM_DIM, opacity)),
        );
        ui.painter().text(
            pos2(area.left() + 14.0, area.top() + 20.0),
            Align2::LEFT_CENTER,
            header,
            header_font,
            fade(TERM_FG, opacity),
        );
    }

    let band_rect = Rect::from_min_max(pos2(area.left(), area.bottom() - 86.0), area.max);
    theme::fade_strip(
        ui.painter(),
        Rect::from_min_max(
            pos2(area.left(), band_rect.top() - 20.0),
            pos2(area.right(), band_rect.top()),
        ),
        true,
        &[
            (0.0, Color32::TRANSPARENT),
            (1.0, theme::shadow_color(opacity, 0.7)),
        ],
    );
    ui.painter()
        .rect_filled(band_rect, 0.0, fade(TERM_BG, opacity));
    ui.painter().line_segment(
        [
            pos2(band_rect.left(), band_rect.top() + 0.5),
            pos2(band_rect.right(), band_rect.top() + 0.5),
        ],
        Stroke::new(1.0, fade(TERM_DIM, opacity)),
    );

    let track = Rect::from_min_max(
        pos2(area.left() + 16.0, band_rect.top() + 14.0),
        pos2(area.right() - 16.0, band_rect.top() + 38.0),
    );
    seek(ui, track, ctx, callbacks, SeekStyle::Plain);

    let row_y = area.bottom() - 24.0;
    let mut x = area.left() + 10.0;
    let gap = 12.0;

    let (previous, right) = term_button(
        ui,
        "previous",
        "Previous",
        "[<<]",
        pos2(x, row_y),
        TERM_FG,
        opacity,
    );
    if previous.clicked() {
        (callbacks.on_previous)();
    }
    x = right + gap;
    let play_text = if ctx.state.playing { "[||]" } else { "[>]" };
    let play_label = if ctx.state.playing { "Pause" } else { "Play" };
    let (play, right) = term_button(
        ui,
        "play",
        play_label,
        play_text,
        pos2(x, row_y),
        TERM_FG,
        opacity,
    );
    if play.clicked() {
        (callbacks.on_toggle_play)();
    }
    x = right + gap;
    let (next, right) = term_button(ui, "next", "Next", "[>>]", pos2(x, row_y), TERM_FG, opacity);
    if next.clicked() {
        (callbacks.on_next)();
    }
    x = right + gap + 6.0;

    let clock_text = if ctx.state.duration.is_finite() && ctx.state.duration > 0.0 {
        format!("{}/{}", clock(elapsed(ctx)), clock(ctx.state.duration))
    } else {
        clock(elapsed(ctx))
    };
    x = term_text(ui, &clock_text, x, row_y, TERM_FG, opacity) + gap + 6.0;

    // Volume: label toggles mute, [-]/[+] step it.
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
    if area.width() >= 620.0 {
        let percent = (volume / volume_max * 100.0).round() as i64;
        let vol_label = if ctx.state.muted {
            "VOL --%".to_string()
        } else {
            format!("VOL {percent}%")
        };
        let (vol, right) = term_button(
            ui,
            "mute",
            if ctx.state.muted { "Unmute" } else { "Mute" },
            &vol_label,
            pos2(x, row_y),
            if ctx.state.muted { TERM_DIM } else { TERM_FG },
            opacity,
        );
        if vol.clicked() {
            (callbacks.on_mute)();
        }
        x = right + 2.0;
        let (down, right) = term_button(
            ui,
            "volume-down",
            "Volume down",
            "[-]",
            pos2(x, row_y),
            TERM_FG,
            opacity,
        );
        if down.clicked() {
            (callbacks.on_volume)((volume - volume_max * 0.05).clamp(0.0, volume_max));
        }
        x = right + 2.0;
        let (up, right) = term_button(
            ui,
            "volume-up",
            "Volume up",
            "[+]",
            pos2(x, row_y),
            TERM_FG,
            opacity,
        );
        if up.clicked() {
            (callbacks.on_volume)((volume + volume_max * 0.05).clamp(0.0, volume_max));
        }
        x = right + gap;
    }

    if area.width() >= 520.0 {
        let sub_label = match ctx
            .state
            .subtitle_tracks
            .iter()
            .find(|track| Some(track.id) == ctx.state.subtitle_id)
        {
            Some(track) if !track.lang.trim().is_empty() => {
                format!("SUB {}", track.lang.trim())
            }
            Some(_) => "SUB on".to_string(),
            None => "SUB --".to_string(),
        };
        let (sub, right) = term_button(
            ui,
            "subtitles",
            "Subtitles",
            &sub_label,
            pos2(x, row_y),
            if ctx.state.subtitles_shown() {
                TERM_FG
            } else {
                TERM_DIM
            },
            opacity,
        );
        controls::subtitle_popup(ui, &sub, ctx.state, callbacks);
        x = right + gap;
    }

    if area.width() >= 460.0 {
        let (bookmark, right) = term_button(
            ui,
            "bookmarks",
            "Bookmarks",
            "[B]ookmark",
            pos2(x, row_y),
            TERM_FG,
            opacity,
        );
        if bookmark.clicked() {
            (callbacks.on_bookmarks)();
        }
        x = right + gap;
    }
    let _ = x;

    // Fullscreen pinned to the right edge.
    let fs_width = text_width(ui, "[ ]", theme::mono(13.0)) + 10.0;
    let (fullscreen, _) = term_button(
        ui,
        "fullscreen",
        "Fullscreen",
        "[ ]",
        pos2(area.right() - 10.0 - fs_width, row_y),
        TERM_FG,
        opacity,
    );
    if fullscreen.clicked() {
        (callbacks.on_fullscreen)();
    }
}
