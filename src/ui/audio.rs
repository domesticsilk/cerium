//! The audio presentation: sleeve, liner notes, transport and queue.
//!
//! It shares the one `PlaybackState`, `Playlist` and callback path with video
//! mode. Only the composition is different.

use egui::epaint::Mesh;
use egui::{Align, Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::controls::{self, fit_text, short};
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

/// 0 to 1 ease-out for the first frames of a new key, and 1.0 as soon as the
/// motion is off. Track changes and late artwork both arrive through here.
fn entrance(ui: &Ui, id: Id, key: &str, duration: f32) -> f32 {
    if super::reduced_motion(ui.ctx()) {
        return 1.0;
    }
    let now = ui.input(|input| input.time);
    let start = ui.data_mut(|data| match data.get_temp::<(String, f64)>(id) {
        Some((stored, at)) if stored == key => at,
        _ => {
            data.insert_temp(id, (key.to_owned(), now));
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
    let key = format!("{:?}|{mode:?}|{:?}", state.path, blur.id());
    let intro = entrance(ui, Id::unique("cerium-audio-backdrop-intro"), &key, 0.34);
    let painter = ui.painter();
    match mode {
        AudioBackdrop::Blur => {
            painter.image(
                blur.id(),
                area,
                cover_uv(blur.size_vec2(), area.size()),
                Color32::from_white_alpha((intro * 255.0).round() as u8),
            );
            // The veil is what keeps the title and transport readable over a
            // bright sleeve; it never fades, so the image emerges from the
            // theme instead of flashing.
            painter.rect_filled(area, 0.0, with_alpha(theme::background(), 0.76));
        }
        AudioBackdrop::Color => {
            let top = mix(tint, theme::background(), 0.82);
            let top = mix(theme::background(), top, intro);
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
    let scale = (area.x / texture.x).max(area.y / texture.y);
    let visible = area / scale;
    let u = (visible.x / texture.x).clamp(0.0, 1.0);
    let v = (visible.y / texture.y).clamp(0.0, 1.0);
    Rect::from_min_max(
        egui::pos2((1.0 - u) / 2.0, (1.0 - v) / 2.0),
        egui::pos2((1.0 + u) / 2.0, (1.0 + v) / 2.0),
    )
}

fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
    )
}

/// The quietest step from `role` toward the foreground that still clears
/// 4.5:1 on `surface`. A bright sleeve under the veil is a surface we do not
/// choose, so the ink moves instead.
fn readable_ink(role: Color32, surface: Color32) -> Color32 {
    let mut ink = role;
    for step in 1..=20 {
        if theme::contrast(ink, surface) >= 4.5 {
            break;
        }
        ink = mix(role, theme::foreground(), step as f32 / 20.0);
    }
    ink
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
                &path.to_string_lossy(),
                0.34,
            )
        })
        .unwrap_or(1.0);
    // A lit backdrop lifts the surface under the text; give the quiet roles
    // only as much brightness as the worst-case sleeve needs to stay legible.
    let lit = *backdrop != AudioBackdrop::Plain && media.backdrop(state.path.as_deref()).is_some();
    let (secondary_ink, tertiary_ink) = if lit {
        let surface = mix(theme::background(), Color32::WHITE, 0.24);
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
        callbacks,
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
    callbacks: &mut UiCallbacks,
    secondary_ink: Color32,
    tertiary_ink: Color32,
) {
    let Some(path) = state.path.as_deref() else {
        return;
    };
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

    let title = if state.track_title.trim().is_empty() {
        path.file_stem()
            .and_then(|name| name.to_str())
            .map(display_text)
            .map(|text| text.into_owned())
            .unwrap_or_default()
    } else {
        display_text(&state.track_title).into_owned()
    };
    let artist = display_text(&state.track_artist).into_owned();
    let album = display_text(&state.track_album).into_owned();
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
                fit_text(
                    painter,
                    eyebrow,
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
            fit_text(
                painter,
                title,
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
                fit_text(
                    painter,
                    artist,
                    theme::sans(12.5),
                    secondary_ink,
                    text_width,
                ),
                theme::sans(12.5),
                secondary_ink,
            );
        }
        let _ = callbacks;
        return;
    }

    // The liner notes hang off the artwork's centre, so the block does not
    // drift when the title is one line or two.
    let mut y = art_rect.center().y - 84.0;
    if !eyebrow.is_empty() {
        painter.text(
            egui::pos2(text_x, y),
            Align2::LEFT_TOP,
            fit_text(
                painter,
                eyebrow,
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
    let fitted = fit_text(
        painter,
        title,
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
            fit_text(
                painter,
                artist,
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
        fit_text(
            painter,
            technical,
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
        .and_then(|value| value.to_str())
        .map(display_text)
        .map(|text| text.into_owned())
        .unwrap_or_default();
    let meta = media.meta(next_path);
    let next_title = meta
        .map(|meta| meta.title.as_str())
        .filter(|title| !title.is_empty())
        .map(display_text)
        .map(|text| text.into_owned())
        .unwrap_or(name);
    let next_artist = meta
        .map(|meta| display_text(&meta.artist).into_owned())
        .unwrap_or_default();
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
        fit_text(
            painter,
            label,
            theme::sans(11.5),
            secondary_ink,
            text_width - 44.0,
        ),
        theme::sans(11.5),
        secondary_ink,
    );
    let _ = callbacks;
}

fn technical_line(state: &PlaybackState, extension: &str) -> String {
    let codec = state
        .audio_tracks
        .iter()
        .find(|track| Some(track.id) == state.audio_id)
        .or_else(|| state.audio_tracks.first())
        .map(|track| track.codec.trim().to_ascii_uppercase())
        .filter(|codec| !codec.is_empty())
        .unwrap_or_else(|| extension.to_string());
    let channels = state
        .audio_tracks
        .iter()
        .find(|track| Some(track.id) == state.audio_id)
        .or_else(|| state.audio_tracks.first())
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
            &format!("{:?}", texture.id()),
            0.3,
        ),
        _ => 1.0,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, theme::raised());
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Inside,
    );
    match cover {
        Artwork::Ready(texture) => {
            let mut painter = painter.clone();
            painter.multiply_opacity(appear);
            let size = texture.size_vec2();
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
    controls::seek_bar(ui, seek, state, 1.0, callbacks, thumbnails);
    let painter = ui.painter();
    painter.text(
        egui::pos2(left, bottom - 47.0),
        Align2::LEFT_CENTER,
        clock(state.position),
        theme::mono(11.0),
        tertiary_ink,
    );
    painter.text(
        egui::pos2(right, bottom - 47.0),
        Align2::RIGHT_CENTER,
        if state.duration > 0.0 {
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

    controls::volume(ui, right, row_y, state, 1.0, callbacks, compact);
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

fn queue_panel(
    ui: &mut Ui,
    panel: Rect,
    compact: bool,
    state: &PlaybackState,
    playlist: &Playlist,
    media: &mut Media,
    callbacks: &mut UiCallbacks,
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
        child.data_mut(|data| data.insert_temp(queue_open_id(), false));
        return;
    }

    let list = Rect::from_min_max(
        egui::pos2(panel.left() + 6.0, panel.top() + 44.0),
        egui::pos2(panel.right() - 6.0, panel.bottom() - 6.0),
    );
    let fresh = child.data(|data| data.get_temp::<bool>(queue_fresh_id()).unwrap_or(false));
    let mut current_rect: Option<Rect> = None;
    child.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("audio-queue-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if playlist.is_empty() {
                    ui.add_space(18.0);
                    ui.label(
                        egui::RichText::new("The queue is empty.")
                            .font(theme::sans(12.0))
                            .color(theme::tertiary()),
                    );
                    return;
                }
                for (index, path) in playlist.entries().iter().enumerate() {
                    let row = queue_row(ui, index, path, state, playlist, media, callbacks);
                    if index == playlist.index() {
                        current_rect = Some(row);
                    }
                }
            });
    });
    if fresh {
        if let Some(rect) = current_rect {
            child.scroll_to_rect(rect, Some(Align::Center));
            child.data_mut(|data| data.insert_temp(queue_fresh_id(), false));
        }
    }
}

fn queue_row(
    ui: &mut Ui,
    index: usize,
    path: &std::path::Path,
    state: &PlaybackState,
    playlist: &Playlist,
    media: &mut Media,
    callbacks: &mut UiCallbacks,
) -> Rect {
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
    let fallback = path
        .file_stem()
        .and_then(|value| value.to_str())
        .map(display_text)
        .map(|text| text.into_owned())
        .unwrap_or_default();
    let title = meta
        .as_ref()
        .map(|meta| meta.title.as_str())
        .filter(|title| !title.is_empty())
        .map(display_text)
        .map(|text| text.into_owned())
        .unwrap_or(fallback);
    let artist = meta
        .as_ref()
        .map(|meta| display_text(&meta.artist).into_owned())
        .unwrap_or_default();
    let album = meta
        .as_ref()
        .map(|meta| display_text(&meta.album).into_owned())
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
        .filter(|duration| *duration > 0.0);

    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), QUEUE_ROW), Sense::click());
    let label = if subtitle.is_empty() {
        title.clone()
    } else {
        format!("{title} · {subtitle}")
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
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
    let text_left = rect.left() + 14.0;
    let duration_width = 48.0;
    let text_right = rect.right() - 12.0 - duration_width;
    let title_font = theme::sans(13.0);
    painter.text(
        egui::pos2(text_left, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        fit_text(
            painter,
            title,
            title_font.clone(),
            if current {
                theme::accent()
            } else {
                theme::foreground()
            },
            text_right - text_left,
        ),
        title_font,
        if current {
            theme::accent()
        } else {
            theme::foreground()
        },
    );
    if !subtitle.is_empty() {
        let font = theme::sans(10.5);
        painter.text(
            egui::pos2(text_left, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            fit_text(
                painter,
                short(&subtitle, 64),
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
            egui::pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            clock(duration),
            theme::mono(10.5),
            theme::tertiary(),
        );
    }
    if response.clicked() {
        (callbacks.on_playlist_select)(index);
    }
    rect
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
    fn mix_hits_both_ends() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(200, 210, 220);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
    }

    #[test]
    fn backdrop_ink_stays_readable_over_a_white_sleeve() {
        // The lightest backdrop the veil can produce: a white cover under it.
        for palette in &theme::PALETTES {
            let surface = mix(palette.background, Color32::WHITE, 0.24);
            for role in [palette.secondary, palette.tertiary] {
                let ink = readable_ink(role, surface);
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
