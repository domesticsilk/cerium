//! The audio presentation: sleeve, liner notes, transport and queue.
//!
//! It shares the one `PlaybackState`, `Playlist` and callback path with video
//! mode. Only the composition is different.

use egui::epaint::Mesh;
use egui::{Align, Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use std::hash::{Hash, Hasher};

use super::controls::{self, fit_text};
use super::{display_text, theme, UiCallbacks};
use crate::playlist::Playlist;
use crate::probe::{Artwork, Media, TrackMeta};
use crate::settings::AudioBackdrop;
use crate::state::PlaybackState;
use crate::thumbs::Thumbnailer;
use crate::time::clock;

const TRANSPORT: f32 = 104.0;
const QUEUE_ROW: f32 = 50.0;

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn entrance_key(parts: impl Hash) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

/// 0 to 1 ease-out for the first frames of a new key, and 1.0 as soon as the
/// motion is off. Track changes and late artwork both arrive through here.
/// The key is a hash, not a formatted string: this runs every frame.
fn entrance(ui: &Ui, id: Id, key: u64, duration: f32) -> f32 {
    if super::reduced_motion(ui.ctx()) || duration.is_nan() || duration <= 0.0 {
        return 1.0;
    }
    let now = ui.input(|input| input.time);
    let start = ui.data_mut(|data| match data.get_temp::<(u64, f64)>(id) {
        Some((stored, at)) if stored == key => at,
        _ => {
            data.insert_temp(id, (key, now));
            now
        }
    });
    let progress = ((now - start) as f32 / duration).clamp(0.0, 1.0);
    if progress < 1.0 {
        ui.ctx().request_repaint();
    }
    egui::emath::easing::cubic_out(progress)
}

pub(crate) fn queue_open_id() -> Id {
    Id::unique("cerium-audio-queue")
}

fn queue_fresh_id() -> Id {
    Id::unique("cerium-audio-queue-fresh")
}

/// The window-wide backdrop behind the sleeve. Painted by `root_ui` before the
/// title bar so chrome stays readable on top.
pub(crate) fn backdrop(
    ui: &Ui,
    area: Rect,
    state: &PlaybackState,
    media: &Media,
    mode: AudioBackdrop,
) {
    if mode == AudioBackdrop::Plain || state.path.is_none() {
        return;
    }
    let Some((blur, tint)) = media.backdrop(state.path.as_deref()) else {
        return;
    };
    let key = entrance_key((state.path.as_deref(), mode.label(), blur.id()));
    let intro = entrance(ui, Id::unique("cerium-audio-backdrop-intro"), key, 0.34);
    let painter = ui.painter();
    match mode {
        AudioBackdrop::Blur => {
            painter.image(
                blur.id(),
                area,
                cover_uv(blur.size_vec2(), area.size()),
                Color32::from_white_alpha((intro * 255.0).round() as u8),
            );
            // The veil is what keeps the title and transport readable over
            // an extreme sleeve; it never fades, so the image emerges from
            // the theme instead of flashing. A light veil over a dark
            // sleeve needs to be stronger than a dark veil over a bright
            // one for the foreground to keep 4.5:1 (Catppuccin Latte is
            // the binding palette); `backdrop_worst_surface` mirrors this.
            let veil = if theme::is_light() { 0.82 } else { 0.76 };
            painter.rect_filled(area, 0.0, with_alpha(theme::background(), veil));
        }
        AudioBackdrop::Color => {
            let top = theme::mix(tint, theme::background(), 0.82);
            let top = theme::mix(theme::background(), top, intro);
            paint_gradient(painter, area, top, theme::background());
        }
        AudioBackdrop::Plain => {}
    }
}

fn paint_gradient(painter: &egui::Painter, area: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(area.left_top(), top);
    mesh.colored_vertex(area.right_top(), top);
    mesh.colored_vertex(area.left_bottom(), bottom);
    mesh.colored_vertex(area.right_bottom(), bottom);
    mesh.indices.extend([0, 1, 2, 2, 1, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

fn cover_uv(texture: Vec2, area: Vec2) -> Rect {
    // A zero or non-finite dimension would poison the UVs with inf/NaN.
    if [texture.x, texture.y, area.x, area.y]
        .iter()
        .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    }
    let scale = (area.x / texture.x).max(area.y / texture.y);
    let visible = area / scale;
    let u = (visible.x / texture.x).clamp(0.0, 1.0);
    let v = (visible.y / texture.y).clamp(0.0, 1.0);
    Rect::from_min_max(
        egui::pos2((1.0 - u) / 2.0, (1.0 - v) / 2.0),
        egui::pos2((1.0 + u) / 2.0, (1.0 + v) / 2.0),
    )
}

/// Fit logical text to `max_width`, then reorder it for display. Truncating
/// after `display_text` would cut the visual right end, which for RTL text
/// is its beginning; truncating the logical string drops its true end and
/// the ellipsis lands on the correct side after reordering.
fn fit_display(
    painter: &egui::Painter,
    logical: &str,
    font: egui::FontId,
    color: Color32,
    max_width: f32,
) -> String {
    if max_width.is_nan() || max_width <= 0.0 {
        return String::new();
    }
    let fitted = fit_text(painter, logical.to_string(), font, color, max_width);
    display_text(&fitted).into_owned()
}

/// The quietest step from `role` toward the foreground that still clears
/// 4.5:1 on `surface`. An extreme sleeve under the veil is a surface we do
/// not choose, so the ink moves instead.
fn readable_ink(role: Color32, surface: Color32) -> Color32 {
    readable_ink_toward(role, surface, theme::foreground())
}

/// Pure form of `readable_ink`, so every palette can be tested without
/// mutating the global theme.
fn readable_ink_toward(role: Color32, surface: Color32, foreground: Color32) -> Color32 {
    let mut ink = role;
    for step in 1..=20 {
        if theme::contrast(ink, surface) >= 4.5 {
            return ink;
        }
        ink = theme::mix(role, foreground, step as f32 / 20.0);
    }
    // Mid-tone palettes (Everforest, One Dark) can leave even the
    // foreground short over an extreme sleeve; keep going toward the
    // appearance extreme so the ink always clears 4.5:1.
    let extreme =
        if theme::contrast(Color32::WHITE, surface) >= theme::contrast(Color32::BLACK, surface) {
            Color32::WHITE
        } else {
            Color32::BLACK
        };
    for step in 1..=20 {
        if theme::contrast(ink, surface) >= 4.5 {
            break;
        }
        ink = theme::mix(foreground, extreme, step as f32 / 20.0);
    }
    ink
}

/// The most extreme surface the backdrop can put under the text: a white
/// sleeve under the dark veil, or a black sleeve under the light veil.
/// The mix factors are the veil's complement in `backdrop`.
fn backdrop_worst_surface(background: Color32, light: bool) -> Color32 {
    if light {
        theme::mix(background, Color32::BLACK, 0.18)
    } else {
        theme::mix(background, Color32::WHITE, 0.24)
    }
}

/// The whole audio screen below the title bar.
#[allow(clippy::too_many_arguments)]
pub fn audio_view(
    ui: &mut Ui,
    area: Rect,
    state: &PlaybackState,
    playlist: &Playlist,
    media: &mut Media,
    callbacks: &mut UiCallbacks,
    thumbnails: &mut Thumbnailer,
    backdrop: &mut AudioBackdrop,
    update_version: Option<&str>,
) {
    if state.path.is_none() {
        return;
    }
    let content = Rect::from_min_max(
        egui::pos2(area.left(), area.top() + super::TITLE_BAR),
        area.max,
    );
    let compact = content.width() < 620.0 || content.height() < 300.0;
    let margin = if compact { 16.0 } else { 32.0 };
    let stage = Rect::from_min_max(
        egui::pos2(content.left() + margin, content.top() + 12.0),
        egui::pos2(content.right() - margin, content.bottom() - TRANSPORT),
    );

    // Wide windows give the queue its own column so notes are never hidden
    // under it; compact windows cannot spare the width, so the panel becomes
    // a sheet over the sleeve. The panel's arrival also drives the notes
    // width, so opening it squeezes the liner notes instead of cutting them.
    let open = ui.data(|data| data.get_temp::<bool>(queue_open_id()).unwrap_or(false));
    let appear = super::motion(
        ui.ctx(),
        queue_open_id().with("appear"),
        open,
        if compact { 0.26 } else { 0.22 },
    );
    if !open && appear <= 0.001 {
        // Fully closed: no stale filter or half-finished drag next time.
        ui.data_mut(|data| {
            data.remove::<String>(queue_filter_id());
            data.remove::<(usize, Option<usize>)>(queue_drag_id());
        });
    }
    // A compact queue is a full sheet under the title bar: one row above the
    // transport would be useless at 260 px tall, and insets would let the
    // sleeve peek around the edge.
    let panel = (open || appear > 0.001).then(|| {
        if compact {
            Rect::from_min_max(content.min, content.max)
        } else {
            let width = (content.width() * 0.4).min(360.0);
            Rect::from_min_max(
                egui::pos2(stage.right() - width, stage.top()),
                egui::pos2(stage.right(), content.bottom() - TRANSPORT),
            )
        }
    });
    let mut notes = stage;
    if let Some(panel) = panel {
        if !compact {
            let width = stage.right() - panel.left();
            notes = notes.with_max_x(stage.right() - width * appear - 12.0 * appear);
        }
    }

    let intro = state
        .path
        .as_deref()
        .map(|path| {
            entrance(
                ui,
                Id::unique("cerium-audio-track-intro"),
                entrance_key(path),
                0.34,
            )
        })
        .unwrap_or(1.0);
    // A lit backdrop shifts the surface under the text toward the sleeve;
    // give the quiet roles only as much help as the worst-case sleeve
    // (bright in dark appearance, dark in light) needs to stay legible.
    let lit = *backdrop != AudioBackdrop::Plain && media.backdrop(state.path.as_deref()).is_some();
    let (secondary_ink, tertiary_ink) = if lit {
        let surface = backdrop_worst_surface(theme::background(), theme::is_light());
        (
            readable_ink(theme::secondary(), surface),
            readable_ink(theme::tertiary(), surface),
        )
    } else {
        (theme::secondary(), theme::tertiary())
    };
    ui.set_opacity(intro);
    artwork_block(
        ui,
        notes.translate(Vec2::new(0.0, (1.0 - intro) * 8.0)),
        state,
        compact || (panel.is_some() && notes.width() < 460.0),
        media,
        playlist,
        secondary_ink,
        tertiary_ink,
    );
    ui.set_opacity(1.0);
    // The compact sheet covers the transport completely; skipping it keeps
    // invisible controls from taking clicks meant for an empty queue area.
    if !(compact && panel.is_some()) {
        transport(
            ui,
            content,
            compact,
            margin,
            state,
            callbacks,
            thumbnails,
            backdrop,
            tertiary_ink,
        );
    }
    if let Some(panel) = panel {
        let (slide, opacity) = if compact {
            // The sheet is opaque while it rises: a fading full-screen panel
            // would let the sleeve and title read through it.
            (Vec2::new(0.0, (1.0 - appear) * 36.0), 1.0)
        } else {
            (
                Vec2::new((1.0 - appear) * 20.0, 0.0),
                (appear * 1.8).min(1.0),
            )
        };
        ui.set_opacity(opacity);
        queue_panel(
            ui,
            panel.translate(slide),
            compact,
            state,
            playlist,
            media,
            callbacks,
            update_version,
        );
        ui.set_opacity(1.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn artwork_block(
    ui: &mut Ui,
    stage: Rect,
    state: &PlaybackState,
    compact: bool,
    media: &mut Media,
    playlist: &Playlist,
    secondary_ink: Color32,
    tertiary_ink: Color32,
) {
    let Some(path) = state.path.as_deref() else {
        return;
    };
    if !(stage.width() > 0.0 && stage.height() > 0.0) {
        return;
    }
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_uppercase();

    let art = if compact {
        stage.height().clamp(64.0, 128.0).min(stage.width() * 0.32)
    } else {
        let room = (stage.height() - 8.0).max(120.0);
        room.min(380.0).min(stage.width() * 0.44).max(120.0)
    };
    let gap = if compact { 20.0 } else { 40.0 };
    let text_width = if compact {
        (stage.width() - art - gap).max(120.0)
    } else {
        (stage.width() - art - gap).min(520.0)
    };
    let group = art + gap + text_width;
    let left = if compact {
        stage.left()
    } else {
        stage.center().x - group / 2.0
    };
    let art_rect = Rect::from_min_size(
        egui::pos2(left, stage.center().y - art / 2.0),
        Vec2::splat(art),
    );
    let cover = media.artwork(Some(path), state.has_cover);
    cover_tile(ui, art_rect, cover, &extension);

    // Logical order throughout; `fit_display` reorders only at paint time,
    // so truncation and the screen-reader label see the real text.
    let title = if state.track_title.trim().is_empty() {
        path.file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        state.track_title.clone()
    };
    let artist = state.track_artist.clone();
    let album = state.track_album.clone();
    let technical = technical_line(state, &extension);
    // The metadata is painted, so without this node a screen reader would
    // never announce what is playing.
    let now_playing = {
        let mut parts = vec![title.as_str()];
        if !artist.is_empty() {
            parts.push(&artist);
        }
        if !album.is_empty() {
            parts.push(&album);
        }
        if !technical.is_empty() {
            parts.push(&technical);
        }
        format!("Now playing: {}", parts.join(" · "))
    };
    let eyebrow = if album.is_empty() {
        extension.clone()
    } else {
        album
    };
    let text_x = art_rect.right() + gap;
    let spoken = ui.interact(
        Rect::from_min_max(
            egui::pos2(text_x, art_rect.top()),
            egui::pos2(text_x + text_width, art_rect.bottom()),
        ),
        ui.scope_id().with("audio-now-playing"),
        Sense::hover(),
    );
    spoken.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, now_playing.clone()));
    let painter = ui.painter();

    if compact {
        let mut y = art_rect.top() + 2.0;
        if !eyebrow.is_empty() {
            painter.text(
                egui::pos2(text_x, y),
                Align2::LEFT_TOP,
                fit_display(
                    painter,
                    &eyebrow,
                    theme::mono(10.0),
                    tertiary_ink,
                    text_width,
                ),
                theme::mono(10.0),
                tertiary_ink,
            );
            y += 19.0;
        }
        let font = theme::display(19.0);
        painter.text(
            egui::pos2(text_x, y),
            Align2::LEFT_TOP,
            fit_display(
                painter,
                &title,
                font.clone(),
                theme::foreground(),
                text_width,
            ),
            font,
            theme::foreground(),
        );
        y += 27.0;
        if !artist.is_empty() {
            painter.text(
                egui::pos2(text_x, y),
                Align2::LEFT_TOP,
                fit_display(
                    painter,
                    &artist,
                    theme::sans(12.5),
                    secondary_ink,
                    text_width,
                ),
                theme::sans(12.5),
                secondary_ink,
            );
        }
        return;
    }

    // The liner notes hang off the artwork's centre, so the block does not
    // drift when the title is one line or two.
    let mut y = art_rect.center().y - 84.0;
    if !eyebrow.is_empty() {
        painter.text(
            egui::pos2(text_x, y),
            Align2::LEFT_TOP,
            fit_display(
                painter,
                &eyebrow,
                theme::mono(11.0),
                tertiary_ink,
                text_width,
            ),
            theme::mono(11.0),
            tertiary_ink,
        );
        y += 24.0;
    }
    let font = theme::display(34.0);
    let fitted = fit_display(
        painter,
        &title,
        font.clone(),
        theme::foreground(),
        text_width,
    );
    painter.text(
        egui::pos2(text_x, y),
        Align2::LEFT_TOP,
        fitted,
        font,
        theme::foreground(),
    );
    y += 46.0;
    if !artist.is_empty() {
        painter.text(
            egui::pos2(text_x, y),
            Align2::LEFT_TOP,
            fit_display(
                painter,
                &artist,
                theme::sans(15.0),
                secondary_ink,
                text_width,
            ),
            theme::sans(15.0),
            secondary_ink,
        );
        y += 30.0;
    }
    y += 18.0;
    painter.hline(
        text_x..=(text_x + text_width),
        y,
        Stroke::new(1.0, theme::hairline()),
    );
    y += 16.0;
    painter.text(
        egui::pos2(text_x, y),
        Align2::LEFT_TOP,
        fit_display(
            painter,
            &technical,
            theme::mono(10.5),
            tertiary_ink,
            text_width,
        ),
        theme::mono(10.5),
        tertiary_ink,
    );

    // The next track is part of the liner notes when there is one and shuffle
    // is off; with shuffle on the order would be a lie.
    if state.shuffle {
        return;
    }
    let Some(next) = playlist
        .index()
        .checked_add(1)
        .filter(|index| *index < playlist.len())
    else {
        return;
    };
    let next_path = playlist.entries()[next].as_path();
    media.request_meta(next_path);
    let name = next_path
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let meta = media.meta(next_path);
    let next_title = meta
        .map(|meta| meta.title.as_str())
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or(name);
    let next_artist = meta.map(|meta| meta.artist.clone()).unwrap_or_default();
    y += 30.0;
    painter.text(
        egui::pos2(text_x, y),
        Align2::LEFT_TOP,
        "NEXT",
        theme::mono(9.5),
        tertiary_ink,
    );
    let label = if next_artist.is_empty() {
        next_title
    } else {
        format!("{next_title} · {next_artist}")
    };
    painter.text(
        egui::pos2(text_x + 44.0, y - 1.0),
        Align2::LEFT_TOP,
        fit_display(
            painter,
            &label,
            theme::sans(11.5),
            secondary_ink,
            text_width - 44.0,
        ),
        theme::sans(11.5),
        secondary_ink,
    );
}

fn technical_line(state: &PlaybackState, extension: &str) -> String {
    // Only the selected track: falling back to the first would describe a
    // track that is not playing when audio is disabled or not yet synced.
    let track = state
        .audio_tracks
        .iter()
        .find(|track| Some(track.id) == state.audio_id);
    let codec = track
        .map(|track| track.codec.trim().to_ascii_uppercase())
        .filter(|codec| !codec.is_empty())
        .unwrap_or_else(|| extension.to_string());
    let channels = track
        .map(|track| track.channels)
        .filter(|channels| *channels > 0);
    match channels {
        Some(channels) => format!("{codec} · {channels} CH"),
        None => codec,
    }
}

fn cover_tile(ui: &mut Ui, rect: Rect, cover: Artwork<'_>, extension: &str) {
    // Artwork arrives asynchronously, so it settles in instead of popping.
    let appear = match &cover {
        Artwork::Ready(texture) => entrance(
            ui,
            Id::unique("cerium-audio-cover-intro"),
            entrance_key(texture.id()),
            0.3,
        ),
        _ => 1.0,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::radius_sm(), theme::raised());
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Inside,
    );
    match cover {
        Artwork::Ready(texture) => {
            let size = texture.size_vec2();
            // A zero-sized texture or tile would make the scale inf/NaN.
            if size.x > 0.0 && size.y > 0.0 && rect.width() > 0.0 && rect.height() > 0.0 {
                let mut painter = painter.clone();
                painter.multiply_opacity(appear);
                let settle = 1.0 + (1.0 - appear) * 0.02;
                let scale = (rect.width() / size.x).min(rect.height() / size.y) * settle;
                let fitted = Rect::from_center_size(rect.center(), size * scale);
                painter.image(
                    texture.id(),
                    fitted,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
        Artwork::Loading => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Loading artwork…",
                theme::mono(10.0),
                theme::tertiary(),
            );
        }
        Artwork::Missing | Artwork::Failed => {
            let mark = rect.width().min(rect.height()) * 0.34;
            let arc = theme::tertiary().gamma_multiply(0.45);
            let tick = theme::accent().gamma_multiply(0.55);
            crate::brand::mark(painter, rect.center(), mark, arc, tick);
            let label = if matches!(cover, Artwork::Failed) {
                "Artwork unavailable"
            } else {
                extension
            };
            if !label.is_empty() {
                painter.text(
                    egui::pos2(rect.left() + 12.0, rect.bottom() - 12.0),
                    Align2::LEFT_BOTTOM,
                    label,
                    theme::mono(9.0),
                    theme::tertiary(),
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn transport(
    ui: &mut Ui,
    content: Rect,
    compact: bool,
    margin: f32,
    state: &PlaybackState,
    callbacks: &mut UiCallbacks,
    thumbnails: &mut Thumbnailer,
    backdrop: &mut AudioBackdrop,
    tertiary_ink: Color32,
) {
    let left = content.left() + margin;
    let right = content.right() - margin;
    let bottom = content.bottom() - 18.0;
    let seek = Rect::from_min_max(
        egui::pos2(left, bottom - 86.0),
        egui::pos2(right, bottom - 58.0),
    );
    controls::seek_bar(
        ui,
        seek,
        state,
        1.0,
        callbacks,
        thumbnails,
        controls::SeekStyle::Plain,
        controls::BarColors::theme(),
    );
    let painter = ui.painter();
    painter.text(
        egui::pos2(left, bottom - 47.0),
        Align2::LEFT_CENTER,
        clock(if state.position.is_finite() {
            state.position.max(0.0)
        } else {
            0.0
        }),
        theme::mono(11.0),
        tertiary_ink,
    );
    painter.text(
        egui::pos2(right, bottom - 47.0),
        Align2::RIGHT_CENTER,
        if state.duration.is_finite() && state.duration > 0.0 {
            clock(state.duration)
        } else {
            "--:--".to_string()
        },
        theme::mono(11.0),
        tertiary_ink,
    );

    let row_y = bottom - 16.0;
    let center = content.center().x;

    let shuffle = controls::slot(
        ui,
        "audio-shuffle",
        "Shuffle",
        egui::pos2(left + 16.0, row_y),
    );
    controls::draw_slot(ui, &shuffle, 1.0);
    controls::draw_shuffle(
        ui.painter(),
        shuffle.rect.center(),
        state.shuffle,
        if state.shuffle {
            theme::accent()
        } else {
            theme::foreground()
        },
    );
    if shuffle.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if shuffle.clicked() {
        (callbacks.on_shuffle)(!state.shuffle);
    }
    shuffle.on_hover_text(if state.shuffle {
        "Shuffle: on"
    } else {
        "Shuffle: off"
    });

    let loop_slot = controls::slot(
        ui,
        "audio-loop",
        "Repeat",
        egui::pos2(left + 16.0 + if compact { 36.0 } else { 42.0 }, row_y),
    );
    controls::draw_slot(ui, &loop_slot, 1.0);
    let loop_active = state.loop_mode != crate::state::LoopMode::Off;
    controls::draw_loop(
        ui.painter(),
        loop_slot.rect.center(),
        loop_active,
        state.loop_mode == crate::state::LoopMode::File,
        if loop_active {
            theme::accent()
        } else {
            theme::foreground()
        },
    );
    if loop_slot.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if loop_slot.clicked() {
        (callbacks.on_loop)(state.loop_mode.next());
    }
    let repeat_center = loop_slot.rect.center();
    loop_slot.on_hover_text(match state.loop_mode {
        crate::state::LoopMode::Off => "Repeat: off",
        crate::state::LoopMode::File => "Repeat: file",
        crate::state::LoopMode::Playlist => "Repeat: queue",
    });

    let backdrop_center = egui::pos2(repeat_center.x + 40.0, row_y);
    let backdrop_label = format!("Backdrop: {}", backdrop.label());
    let backdrop_slot = ui.interact(
        Rect::from_center_size(backdrop_center, Vec2::splat(32.0)),
        ui.scope_id().with("audio-backdrop"),
        Sense::click(),
    );
    backdrop_slot
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &backdrop_label));
    controls::draw_slot(ui, &backdrop_slot, 1.0);
    draw_backdrop(
        ui.painter(),
        backdrop_slot.rect.center(),
        theme::foreground(),
    );
    if backdrop_slot.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if backdrop_slot.clicked() {
        *backdrop = backdrop.next_mode();
    }
    backdrop_slot.on_hover_text(&backdrop_label);

    let step = if compact { 36.0 } else { 48.0 };
    let previous = controls::slot(
        ui,
        "audio-previous",
        "Previous",
        egui::pos2(center - step, row_y),
    );
    controls::draw_slot(ui, &previous, 1.0);
    draw_skip(
        ui.painter(),
        previous.rect.center(),
        true,
        theme::foreground(),
    );
    if previous.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if previous.clicked() {
        (callbacks.on_previous)();
    }
    previous.on_hover_text("Previous");

    let play = play_button(ui, egui::pos2(center, row_y), state.playing, compact);
    if play.clicked() {
        (callbacks.on_toggle_play)();
    }

    let next = controls::slot(ui, "audio-next", "Next", egui::pos2(center + step, row_y));
    controls::draw_slot(ui, &next, 1.0);
    draw_skip(ui.painter(), next.rect.center(), false, theme::foreground());
    if next.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if next.clicked() {
        (callbacks.on_next)();
    }
    next.on_hover_text("Next");

    // Volume sits at the edge, the queue two pixels inside the mute slot; the
    // three 32 px targets never overlap, even at the 360 px minimum width.
    let volume_width = if compact { 36.0 } else { 70.0 };
    let queue_x = right - volume_width - 53.0;
    let open = ui.data(|data| data.get_temp::<bool>(queue_open_id()).unwrap_or(false));
    let queue = controls::slot(ui, "audio-queue", "Queue", egui::pos2(queue_x, row_y));
    controls::draw_slot(ui, &queue, 1.0);
    controls::draw_list(ui.painter(), queue.rect.center(), theme::foreground());
    if queue.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if queue.clicked() {
        ui.data_mut(|data| {
            data.insert_temp(queue_open_id(), !open);
            data.insert_temp(queue_fresh_id(), !open);
        });
    }
    queue.on_hover_text(if open { "Close queue" } else { "Open queue" });

    controls::volume(
        ui,
        right,
        row_y,
        state,
        1.0,
        callbacks,
        compact,
        controls::BarColors::theme(),
    );
}

fn play_button(ui: &mut Ui, center: egui::Pos2, playing: bool, compact: bool) -> egui::Response {
    let id = ui.scope_id().with("audio-play");
    let size = if compact { 36.0 } else { 44.0 };
    let response = ui.interact(
        Rect::from_center_size(center, Vec2::splat(size)),
        id,
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            if playing { "Pause" } else { "Play" },
        )
    });
    let hover = super::motion(ui.ctx(), id.with("hover"), response.hovered(), 0.12);
    let press = super::motion(
        ui.ctx(),
        id.with("press"),
        response.is_pointer_button_down_on(),
        0.09,
    );
    let blend = super::motion(ui.ctx(), id.with("playing"), playing, 0.18);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let radius = size / 2.0 + hover * 1.0 - press * 1.2;
    painter.circle_filled(center, radius, theme::raised());
    painter.circle_stroke(
        center,
        radius - 0.5,
        Stroke::new(1.0, theme::hairline_strong()),
    );
    if blend < 0.999 {
        controls::draw_play(
            painter,
            center + Vec2::new(1.0, 0.0),
            size * 0.38,
            controls::fade(theme::foreground(), 1.0 - blend),
        );
    }
    if blend > 0.001 {
        controls::draw_pause(
            painter,
            center,
            size * 0.34,
            controls::fade(theme::foreground(), blend),
        );
    }
    if response.has_focus() {
        painter.circle_stroke(center, radius + 3.0, Stroke::new(1.5, theme::accent()));
    }
    response.on_hover_text(if playing { "Pause" } else { "Play" })
}

fn draw_skip(painter: &egui::Painter, center: egui::Pos2, previous: bool, color: Color32) {
    let height = 7.0;
    let width = 6.0;
    let direction = if previous { -1.0 } else { 1.0 };
    let tip = center + Vec2::new(direction * width * 0.55, 0.0);
    let base = center - Vec2::new(direction * width * 0.45, 0.0);
    painter.add(egui::Shape::convex_polygon(
        vec![
            tip,
            base + Vec2::new(0.0, -height),
            base + Vec2::new(0.0, height),
        ],
        color,
        Stroke::NONE,
    ));
    painter.rect_filled(
        Rect::from_center_size(
            center + Vec2::new(direction * (width * 0.55 + 2.0), 0.0),
            Vec2::new(2.0, height * 2.0),
        ),
        1.0,
        color,
    );
}

fn draw_backdrop(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let back = Rect::from_center_size(center + Vec2::new(-2.0, -2.0), Vec2::new(12.0, 10.0));
    painter.rect_stroke(
        back,
        2.0,
        Stroke::new(1.0, color.gamma_multiply(0.55)),
        StrokeKind::Inside,
    );
    let front = Rect::from_center_size(center + Vec2::new(2.0, 2.0), Vec2::new(12.0, 10.0));
    painter.rect_filled(front, 2.0, color);
}

fn queue_filter_id() -> Id {
    Id::unique("cerium-audio-queue-filter")
}

fn queue_drag_id() -> Id {
    Id::unique("cerium-audio-queue-drag")
}

/// One footer action row in the queue panel, in the panel's own grammar.
/// These are the actions audio mode could not reach at all before: they
/// existed only in the video playlist popup.
fn queue_action(ui: &mut Ui, rect: Rect, label: &str) -> bool {
    let response = ui.interact(
        rect,
        ui.scope_id().with(("queue-action", label)),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let hover = super::motion(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        0.12,
    );
    if hover > 0.001 {
        ui.painter()
            .rect_filled(rect, 6.0, with_alpha(theme::raised(), hover));
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    controls::focus_ring(ui, &response, 6.0, 1.0);
    ui.painter().text(
        egui::pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::sans(12.0),
        theme::secondary(),
    );
    response.clicked()
}

#[allow(clippy::too_many_arguments)]
fn queue_panel(
    ui: &mut Ui,
    panel: Rect,
    compact: bool,
    state: &PlaybackState,
    playlist: &Playlist,
    media: &mut Media,
    callbacks: &mut UiCallbacks,
    update_version: Option<&str>,
) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(panel)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    let painter = child.painter().clone();
    let corner = if compact { 0.0 } else { 10.0 };
    painter.rect_filled(panel, corner, theme::surface());
    painter.rect_stroke(
        panel,
        corner,
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Inside,
    );

    let header_y = panel.top() + 24.0;
    painter.text(
        egui::pos2(panel.left() + 16.0, header_y),
        Align2::LEFT_CENTER,
        "Queue",
        theme::sans(14.0),
        theme::foreground(),
    );
    painter.text(
        egui::pos2(panel.left() + 62.0, header_y + 1.0),
        Align2::LEFT_CENTER,
        if playlist.len() == 1 {
            "1 track".to_string()
        } else {
            format!("{} tracks", playlist.len())
        },
        theme::mono(10.0),
        theme::tertiary(),
    );
    let close_rect = Rect::from_center_size(
        egui::pos2(panel.right() - 22.0, header_y),
        Vec2::splat(28.0),
    );
    let close = child.interact(close_rect, child.scope_id().with("close"), Sense::click());
    close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close queue"));
    let close_hover = super::motion(child.ctx(), close.id.with("hover"), close.hovered(), 0.12);
    if close_hover > 0.001 {
        child.painter().circle_filled(
            close_rect.center(),
            13.0,
            with_alpha(theme::raised(), close_hover),
        );
    }
    if close.hovered() {
        child.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    controls::draw_close(child.painter(), close_rect.center(), theme::secondary());
    controls::focus_ring(&child, &close, 7.0, 1.0);
    if close.clicked() {
        child.data_mut(|data| {
            data.insert_temp(queue_open_id(), false);
            data.remove::<String>(queue_filter_id());
            data.remove::<(usize, Option<usize>)>(queue_drag_id());
        });
        return;
    }

    // Filter, in the same frame grammar as the video playlist popup.
    let mut filter = child
        .data(|data| data.get_temp::<String>(queue_filter_id()))
        .unwrap_or_default();
    let mut list_top = panel.top() + 44.0;
    if !playlist.is_empty() {
        let filter_rect = Rect::from_min_max(
            egui::pos2(panel.left() + 12.0, panel.top() + 40.0),
            egui::pos2(panel.right() - 12.0, panel.top() + 68.0),
        );
        child.scope_builder(egui::UiBuilder::new().max_rect(filter_rect), |ui| {
            egui::Frame::new()
                .fill(theme::sunken())
                .stroke(Stroke::new(1.0, theme::hairline()))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut filter)
                            .hint_text("Filter queue…")
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY),
                    );
                });
        });
        child.data_mut(|data| data.insert_temp(queue_filter_id(), filter.clone()));
        list_top = panel.top() + 76.0;
    }
    let query = filter.trim().to_lowercase();
    let indices: Vec<usize> = playlist
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, path)| {
            query.is_empty()
                || path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_lowercase().contains(&query))
                    .unwrap_or(false)
        })
        .map(|(index, _)| index)
        .collect();

    // Footer actions audio mode previously could not reach.
    let mut actions: Vec<String> = Vec::new();
    if !playlist.is_empty() {
        actions.push("Export playlist…".to_string());
    }
    actions.push("Playback profiles…".to_string());
    actions.push(
        if cfg!(windows) {
            "Choose default apps…"
        } else {
            "Set as default player…"
        }
        .to_string(),
    );
    if let Some(version) = update_version {
        actions.push(format!("Update to v{version}…"));
    }
    let footer_height = actions.len() as f32 * 30.0 + 14.0;
    let footer_top = panel.bottom() - footer_height;

    let list = Rect::from_min_max(
        egui::pos2(panel.left() + 6.0, list_top),
        egui::pos2(panel.right() - 6.0, footer_top - 4.0),
    );
    if list.height() > 0.0 && list.width() > 0.0 {
        if playlist.is_empty() || indices.is_empty() {
            painter.text(
                egui::pos2(list.left() + 10.0, list.top() + 18.0),
                Align2::LEFT_CENTER,
                if playlist.is_empty() {
                    "The queue is empty."
                } else {
                    "No matches."
                },
                theme::sans(12.0),
                theme::tertiary(),
            );
        } else {
            let fresh = child.data(|data| data.get_temp::<bool>(queue_fresh_id()).unwrap_or(false));
            let mut drag =
                child.data(|data| data.get_temp::<(usize, Option<usize>)>(queue_drag_id()));
            let mut drag_stopped = false;
            let spacing = child.spacing().item_spacing.y;
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt("audio-queue-list")
                .auto_shrink([false, false]);
            if fresh {
                // Virtualised rows are not all laid out, so centre the
                // current track by offset instead of scrolling to its rect.
                if let Some(position) = indices.iter().position(|index| *index == playlist.index())
                {
                    let offset = position as f32 * (QUEUE_ROW + spacing) + QUEUE_ROW / 2.0
                        - list.height() / 2.0;
                    scroll = scroll.vertical_scroll_offset(offset.max(0.0));
                }
                child.data_mut(|data| data.insert_temp(queue_fresh_id(), false));
            }
            child.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
                scroll.show_rows(ui, QUEUE_ROW, indices.len(), |ui, range| {
                    for position in range {
                        let index = indices[position];
                        let path = playlist.entries()[index].as_path();
                        queue_row(
                            ui,
                            index,
                            path,
                            state,
                            playlist,
                            media,
                            callbacks,
                            &mut drag,
                            &mut drag_stopped,
                        );
                    }
                });
            });
            let released = child.input(|input| input.pointer.any_released());
            if let Some((from, to)) = drag {
                if drag_stopped || released {
                    if let Some(to) = to {
                        if from != to {
                            (callbacks.on_playlist_move)(from, to);
                        }
                    }
                    drag = None;
                }
            }
            child.data_mut(|data| {
                if let Some(value) = drag {
                    data.insert_temp(queue_drag_id(), value);
                } else {
                    data.remove::<(usize, Option<usize>)>(queue_drag_id());
                }
            });
        }
    }

    painter.hline(
        (panel.left() + 12.0)..=(panel.right() - 12.0),
        footer_top,
        Stroke::new(1.0, theme::hairline()),
    );
    for (row, label) in actions.iter().enumerate() {
        let rect = Rect::from_min_max(
            egui::pos2(panel.left() + 6.0, footer_top + 7.0 + row as f32 * 30.0),
            egui::pos2(
                panel.right() - 6.0,
                footer_top + 7.0 + (row + 1) as f32 * 30.0,
            ),
        );
        if queue_action(&mut child, rect, label) {
            match label.as_str() {
                "Export playlist…" => (callbacks.on_playlist_export)(),
                "Playback profiles…" => (callbacks.on_profiles)(),
                "Set as default player…" | "Choose default apps…" => {
                    (callbacks.on_set_default)()
                }
                _ => (callbacks.on_install_update)(),
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn queue_row(
    ui: &mut Ui,
    index: usize,
    path: &std::path::Path,
    state: &PlaybackState,
    playlist: &Playlist,
    media: &mut Media,
    callbacks: &mut UiCallbacks,
    drag: &mut Option<(usize, Option<usize>)>,
    drag_stopped: &mut bool,
) {
    let current = index == playlist.index();
    if !current {
        media.request_meta(path);
    }
    let meta: Option<TrackMeta> = if current {
        Some(TrackMeta {
            title: state.track_title.clone(),
            artist: state.track_artist.clone(),
            album: state.track_album.clone(),
            duration: state.duration,
        })
    } else {
        media.meta(path).cloned()
    };
    // Logical order; fit_display reorders at paint time so RTL titles
    // truncate from their true end.
    let fallback = path
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let title = meta
        .as_ref()
        .map(|meta| meta.title.as_str())
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback);
    let artist = meta
        .as_ref()
        .map(|meta| meta.artist.clone())
        .unwrap_or_default();
    let album = meta
        .as_ref()
        .map(|meta| meta.album.clone())
        .unwrap_or_default();
    let subtitle = if artist.is_empty() {
        album
    } else if album.is_empty() {
        artist
    } else {
        format!("{artist} · {album}")
    };
    let duration = meta
        .as_ref()
        .map(|meta| meta.duration)
        .filter(|duration| duration.is_finite() && *duration > 0.0);

    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), QUEUE_ROW),
        Sense::click_and_drag(),
    );
    let remove_rect = Rect::from_center_size(
        egui::pos2(rect.right() - 16.0, rect.center().y),
        Vec2::splat(24.0),
    );
    let remove = ui.interact(
        remove_rect,
        ui.scope_id().with(("queue-remove", index)),
        Sense::click(),
    );
    let label = if subtitle.is_empty() {
        title.clone()
    } else {
        format!("{title} · {subtitle}")
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    remove.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Remove {title}"))
    });
    if response.drag_started() {
        *drag = Some((index, Some(index)));
    }
    if let Some((from, _)) = *drag {
        if ui
            .ctx()
            .pointer_interact_pos()
            .is_some_and(|pos| rect.contains(pos))
        {
            *drag = Some((from, Some(index)));
        }
    }
    *drag_stopped |= response.drag_stopped();
    let dragging = drag.is_some_and(|(from, _)| from == index);
    let hover = super::motion(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered() || remove.hovered(),
        0.12,
    );
    if hover > 0.001 {
        ui.painter()
            .rect_filled(rect, 6.0, with_alpha(theme::raised(), hover));
    }
    if response.hovered() || remove.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    controls::focus_ring(ui, &response, 6.0, 1.0);
    controls::focus_ring(ui, &remove, 6.0, 1.0);
    let marker = super::motion(ui.ctx(), response.id.with("current"), current, 0.2);
    let painter = ui.painter();
    if marker > 0.001 {
        painter.rect_filled(
            Rect::from_min_max(
                egui::pos2(rect.left() + 2.0, rect.top() + 10.0),
                egui::pos2(rect.left() + 4.0, rect.bottom() - 10.0),
            ),
            1.0,
            with_alpha(theme::accent(), marker),
        );
    }
    if let Some((from, Some(to))) = *drag {
        if to == index && from != index {
            let y = if from > index {
                rect.top()
            } else {
                rect.bottom()
            };
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 4.0, y),
                    egui::pos2(rect.right() - 32.0, y),
                ],
                Stroke::new(2.0, theme::accent()),
            );
        }
    }
    let text_left = rect.left() + 14.0;
    let duration_width = 48.0;
    let text_right = rect.right() - 32.0 - duration_width;
    let title_font = theme::sans(13.0);
    let title_color = if dragging {
        theme::tertiary()
    } else if current {
        theme::accent()
    } else {
        theme::foreground()
    };
    let fitted_title = fit_display(
        painter,
        &title,
        title_font.clone(),
        title_color,
        text_right - text_left,
    );
    let truncated = fitted_title != display_text(&title).as_ref();
    painter.text(
        egui::pos2(text_left, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        fitted_title,
        title_font,
        title_color,
    );
    if !subtitle.is_empty() {
        let font = theme::sans(10.5);
        painter.text(
            egui::pos2(text_left, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            fit_display(
                painter,
                &subtitle,
                font.clone(),
                theme::tertiary(),
                text_right - text_left,
            ),
            font,
            theme::tertiary(),
        );
    }
    if let Some(duration) = duration {
        painter.text(
            egui::pos2(rect.right() - 32.0, rect.center().y),
            Align2::RIGHT_CENTER,
            clock(duration),
            theme::mono(10.5),
            theme::tertiary(),
        );
    }
    // Always painted (quietly), so the click target is never invisible.
    controls::draw_close(
        painter,
        remove_rect.center(),
        with_alpha(theme::secondary(), 0.35 + 0.65 * hover),
    );
    if remove.clicked() {
        (callbacks.on_playlist_remove)(index);
    } else if response.clicked() {
        (callbacks.on_playlist_select)(index);
    }
    if truncated {
        response.on_hover_text(label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_uv_crops_a_wide_cover_instead_of_stretching() {
        let uv = cover_uv(Vec2::new(1000.0, 500.0), Vec2::splat(300.0));
        assert!((uv.min.x - 0.25).abs() < 0.001);
        assert!((uv.max.x - 0.75).abs() < 0.001);
        assert!(uv.min.y.abs() < 0.001);
        assert!((uv.max.y - 1.0).abs() < 0.001);
    }

    #[test]
    fn cover_uv_crops_a_tall_cover() {
        let uv = cover_uv(Vec2::new(500.0, 1000.0), Vec2::splat(300.0));
        assert!(uv.min.x.abs() < 0.001);
        assert!((uv.max.x - 1.0).abs() < 0.001);
        assert!((uv.min.y - 0.25).abs() < 0.001);
        assert!((uv.max.y - 0.75).abs() < 0.001);
    }

    #[test]
    fn cover_uv_survives_zero_and_non_finite_dimensions() {
        let unit = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        for (texture, area) in [
            (Vec2::ZERO, Vec2::splat(300.0)),
            (Vec2::new(100.0, 0.0), Vec2::splat(300.0)),
            (Vec2::splat(300.0), Vec2::ZERO),
            (Vec2::new(f32::NAN, 100.0), Vec2::splat(300.0)),
            (Vec2::splat(300.0), Vec2::new(f32::INFINITY, 300.0)),
        ] {
            assert_eq!(cover_uv(texture, area), unit, "{texture:?} into {area:?}");
        }
    }

    #[test]
    fn entrance_keys_are_stable_and_distinct() {
        let path = std::path::Path::new("/music/song.flac");
        assert_eq!(entrance_key(path), entrance_key(path));
        assert_ne!(
            entrance_key(path),
            entrance_key(std::path::Path::new("/music/other.flac"))
        );
        assert_ne!(
            entrance_key((Some(path), "Cover blur")),
            entrance_key((Some(path), "Plain"))
        );
    }

    #[test]
    fn mix_hits_both_ends() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(200, 210, 220);
        assert_eq!(theme::mix(a, b, 0.0), a);
        assert_eq!(theme::mix(a, b, 1.0), b);
    }

    #[test]
    fn backdrop_ink_stays_readable_over_an_extreme_sleeve() {
        // The most extreme backdrop the veil can produce in each
        // appearance: a white cover under the dark veil, a black cover
        // under the light one. The foreground itself (title, transport
        // icons) must clear 4.5:1 there too, since it is not adjusted.
        for palette in &theme::PALETTES {
            let surface = backdrop_worst_surface(palette.background, palette.light);
            for role in [palette.foreground, palette.secondary, palette.tertiary] {
                let ink = readable_ink_toward(role, surface, palette.foreground);
                let ratio = theme::contrast(ink, surface);
                assert!(
                    ratio >= 4.5,
                    "{}: {ratio:.2}:1, ink {ink:?} on {surface:?}",
                    palette.name
                );
            }
        }
    }
}
