pub mod audio;
pub mod controls;
pub mod gallery;
pub mod layouts;
pub mod settings;
pub mod shortcuts;
pub mod theme;

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Id, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

use crate::bookmarks::Bookmark;
use crate::playlist::Playlist;
use crate::probe::Media;
use crate::render::RenderSession;
use crate::session::RecentFile;
use crate::settings::{AudioBackdrop, PlaybackProfile, PlayerLayout, Settings, ShaderPreset};
use crate::state::{
    view_for_state, AspectMode, AudioDevice, ErrorKind, LoopMode, MediaInfo, Phase, Picture,
    PlaybackState, SubtitleStyle, View,
};
use crate::thumbs::Thumbnailer;
use crate::time::clock;
use crate::update::UpdateState;

use controls::{fade, short};

type TrackCallback = Box<dyn FnMut(&str, i64)>;

pub struct UiCallbacks {
    pub on_toggle_play: Box<dyn FnMut()>,
    pub on_next: Box<dyn FnMut()>,
    pub on_previous: Box<dyn FnMut()>,
    pub on_seek: Box<dyn FnMut(f64)>,
    pub on_volume: Box<dyn FnMut(f64)>,
    pub on_mute: Box<dyn FnMut()>,
    pub on_speed: Box<dyn FnMut(f64)>,
    pub on_custom_speed: Box<dyn FnMut(f64)>,
    pub on_loop: Box<dyn FnMut(LoopMode)>,
    pub on_shuffle: Box<dyn FnMut(bool)>,
    pub on_rotate: Box<dyn FnMut()>,
    pub on_flip_h: Box<dyn FnMut()>,
    pub on_flip_v: Box<dyn FnMut()>,
    pub on_aspect: Box<dyn FnMut(AspectMode)>,
    pub on_crop: Box<dyn FnMut(AspectMode)>,
    pub on_audio_delay: Box<dyn FnMut(f64)>,
    pub on_subtitle_delay: Box<dyn FnMut(f64)>,
    pub on_audio_delay_reset: Box<dyn FnMut()>,
    pub on_subtitle_delay_reset: Box<dyn FnMut()>,
    pub on_loop_ab_start: Box<dyn FnMut()>,
    pub on_loop_ab_end: Box<dyn FnMut()>,
    pub on_loop_ab_clear: Box<dyn FnMut()>,
    pub on_fullscreen: Box<dyn FnMut()>,
    pub on_stop: Box<dyn FnMut()>,
    pub on_screenshot: Box<dyn FnMut()>,
    pub on_media_info: Box<dyn FnMut()>,
    pub on_picture: Box<dyn FnMut()>,
    pub on_picture_change: Box<dyn FnMut(Picture)>,
    pub on_pin: Box<dyn FnMut()>,
    pub on_playlist_select: Box<dyn FnMut(usize)>,
    pub on_playlist_remove: Box<dyn FnMut(usize)>,
    pub on_playlist_move: Box<dyn FnMut(usize, usize)>,
    pub on_playlist_export: Box<dyn FnMut()>,
    pub on_track: TrackCallback,
    pub on_audio_devices: Box<dyn FnMut() -> Vec<AudioDevice>>,
    pub on_audio_device: Box<dyn FnMut(String)>,
    pub on_external_audio: Box<dyn FnMut()>,
    pub on_subtitle_style: Box<dyn FnMut(SubtitleStyle)>,
    pub on_shader_preset: Box<dyn FnMut(ShaderPreset)>,
    pub on_maximize: Box<dyn FnMut()>,
    pub on_minimize: Box<dyn FnMut()>,
    pub on_close: Box<dyn FnMut()>,
    pub on_copy_details: Box<dyn FnMut()>,
    pub on_open_file: Box<dyn FnMut()>,
    pub on_recent: Box<dyn FnMut(usize)>,
    pub on_clear_history: Box<dyn FnMut()>,
    pub on_shortcuts: Box<dyn FnMut()>,
    pub on_settings: Box<dyn FnMut()>,
    pub on_about: Box<dyn FnMut()>,
    pub on_set_default: Box<dyn FnMut()>,
    pub on_profiles: Box<dyn FnMut()>,
    pub on_bookmark_add: Box<dyn FnMut()>,
    pub on_bookmarks: Box<dyn FnMut()>,
    pub on_open_config: Box<dyn FnMut()>,
    pub on_retry: Box<dyn FnMut()>,
    pub on_install_update: Box<dyn FnMut()>,
}

const FADE_AFTER: Duration = Duration::from_millis(2200);
const CORNER: f32 = 12.0;
const TITLE_BAR: f32 = 40.0;
const WINDOW_BUTTON: f32 = 40.0;
const FOOTER: f32 = 118.0;
const RESIZE_MARGIN: f32 = 8.0;

fn reduced_motion_id() -> Id {
    Id::unique("cerium-reduced-motion")
}

pub fn set_reduced_motion(ctx: &egui::Context, reduced: bool) {
    ctx.data_mut(|data| data.insert_temp(reduced_motion_id(), reduced));
}

pub fn reduced_motion(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(reduced_motion_id()).unwrap_or(false))
}

/// Animation value that snaps when the reduced-motion setting is on. The
/// ease-out curve is what separates motion from a hard cut.
pub fn motion(ctx: &egui::Context, id: Id, on: bool, time: f32) -> f32 {
    if reduced_motion(ctx) {
        if on {
            1.0
        } else {
            0.0
        }
    } else {
        ctx.animate_bool_with_time_and_easing(id, on, time, egui::emath::easing::cubic_out)
    }
}

/// Fade-in factor for a modal panel. Call with `open == false` on frames
/// the panel is closed so the next open animates again.
fn panel_fade(ctx: &egui::Context, name: &str, open: bool) -> f32 {
    motion(ctx, Id::unique(name).with("fade-in"), open, 0.18)
}

/// Shared modal frame: skin radius/alpha in every ecosystem panel.
fn modal_frame(fade_in: f32) -> egui::Frame {
    egui::Frame::new()
        .fill(fade(theme::panel_alpha(theme::skin().menu_alpha), fade_in))
        .stroke(Stroke::new(1.0, fade(theme::hairline(), fade_in)))
        .corner_radius(egui::CornerRadius::same(
            (theme::radius() + 2.0).round() as u8
        ))
        .inner_margin(egui::Margin::same(20))
}

/// Modal content width: preferred cap, but never wider than the window
/// (the old 320pt floor overflowed the 360pt minimum window once the
/// 40pt of frame margin was added).
pub(crate) fn modal_width(ctx: &egui::Context, cap: f32) -> f32 {
    modal_width_for(ctx.content_rect().width(), cap)
}

fn modal_width_for(window_width: f32, cap: f32) -> f32 {
    (window_width - 72.0)
        .clamp(200.0, cap)
        .min(window_width - 56.0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowButton {
    Pin,
    Minimize,
    Maximize,
    Close,
}

const PIN_BUTTONS: [WindowButton; 4] = [
    WindowButton::Pin,
    WindowButton::Minimize,
    WindowButton::Maximize,
    WindowButton::Close,
];
const PLAIN_BUTTONS: [WindowButton; 3] = [
    WindowButton::Minimize,
    WindowButton::Maximize,
    WindowButton::Close,
];

fn window_buttons_for(pin_supported: bool) -> &'static [WindowButton] {
    if pin_supported {
        &PIN_BUTTONS
    } else {
        &PLAIN_BUTTONS
    }
}

fn title_drag_rect(area: Rect, buttons: usize) -> Rect {
    let width = (area.width() - WINDOW_BUTTON * buttons as f32).max(0.0);
    Rect::from_min_size(area.min, Vec2::new(width, TITLE_BAR))
}

fn window_button_rect(area: Rect, index: usize, buttons: usize) -> Rect {
    let left = area.right() - WINDOW_BUTTON * (buttons - index) as f32;
    Rect::from_min_size(egui::pos2(left, area.top()), Vec2::splat(WINDOW_BUTTON))
}

fn stage_rect(area: Rect) -> Rect {
    Rect::from_min_max(
        egui::pos2(area.left() + 24.0, area.top() + TITLE_BAR),
        egui::pos2(area.right() - 24.0, area.bottom() - FOOTER),
    )
}

/// Whether a click on the picture may toggle play/fullscreen. While any
/// popup/menu is open the click's job is to dismiss it; while a modal is
/// up the picture is not interactive at all.
fn surface_click_toggles(popup_open: bool, modal_open: bool) -> bool {
    !popup_open && !modal_open
}

fn video_click_rect(area: Rect) -> Rect {
    Rect::from_min_max(
        egui::pos2(area.left(), area.top() + TITLE_BAR),
        egui::pos2(area.right(), area.bottom() - FOOTER),
    )
}

fn resize_direction(pos: egui::Pos2, area: Rect) -> Option<egui::viewport::ResizeDirection> {
    use egui::viewport::ResizeDirection as D;
    if !area.contains(pos) {
        return None;
    }
    let west = pos.x < area.left() + RESIZE_MARGIN;
    let east = pos.x > area.right() - RESIZE_MARGIN;
    let north = pos.y < area.top() + RESIZE_MARGIN;
    let south = pos.y > area.bottom() - RESIZE_MARGIN;
    match (north, south, west, east) {
        (true, _, true, _) => Some(D::NorthWest),
        (true, _, _, true) => Some(D::NorthEast),
        (_, true, true, _) => Some(D::SouthWest),
        (_, true, _, true) => Some(D::SouthEast),
        (true, _, _, _) => Some(D::North),
        (_, true, _, _) => Some(D::South),
        (_, _, true, _) => Some(D::West),
        (_, _, _, true) => Some(D::East),
        _ => None,
    }
}

fn resize_cursor(direction: egui::viewport::ResizeDirection) -> egui::CursorIcon {
    use egui::viewport::ResizeDirection as D;
    use egui::CursorIcon as C;
    match direction {
        D::North | D::South => C::ResizeVertical,
        D::East | D::West => C::ResizeHorizontal,
        D::NorthEast | D::SouthWest => C::ResizeNeSw,
        D::NorthWest | D::SouthEast => C::ResizeNwSe,
    }
}

fn resize_zones(area: Rect) -> [(egui::viewport::ResizeDirection, Rect); 8] {
    use egui::viewport::ResizeDirection as D;
    let m = RESIZE_MARGIN;
    let (l, r, t, b) = (area.left(), area.right(), area.top(), area.bottom());
    let corner = Vec2::splat(m);
    [
        (
            D::North,
            Rect::from_min_size(
                egui::pos2(l + m, t),
                Vec2::new((area.width() - 2.0 * m).max(0.0), m),
            ),
        ),
        (
            D::South,
            Rect::from_min_size(
                egui::pos2(l + m, b - m),
                Vec2::new((area.width() - 2.0 * m).max(0.0), m),
            ),
        ),
        (
            D::West,
            Rect::from_min_size(
                egui::pos2(l, t + m),
                Vec2::new(m, (area.height() - 2.0 * m).max(0.0)),
            ),
        ),
        (
            D::East,
            Rect::from_min_size(
                egui::pos2(r - m, t + m),
                Vec2::new(m, (area.height() - 2.0 * m).max(0.0)),
            ),
        ),
        (D::NorthWest, Rect::from_min_size(egui::pos2(l, t), corner)),
        (
            D::NorthEast,
            Rect::from_min_size(egui::pos2(r - m, t), corner),
        ),
        (
            D::SouthWest,
            Rect::from_min_size(egui::pos2(l, b - m), corner),
        ),
        (
            D::SouthEast,
            Rect::from_min_size(egui::pos2(r - m, b - m), corner),
        ),
    ]
}

/// Edge/corner resize for the frameless window. `buttons` is how many
/// window buttons occupy the top-right corner; their rects are carved out
/// of the north/east zones so a click on Close never starts a resize.
fn handle_resize(ui: &Ui, area: Rect, enabled: bool, buttons: usize) {
    if !enabled {
        return;
    }
    // No resizing under a popup or modal: the edge click belongs to them.
    if egui::Popup::is_any_open(ui.ctx())
        || !ui
            .ctx()
            .memory(|memory| memory.allows_interaction(ui.layer_id()))
    {
        return;
    }
    let buttons_left = if buttons > 0 {
        window_button_rect(area, 0, buttons).left()
    } else {
        area.right()
    };
    for (direction, zone) in resize_zones(area) {
        use egui::viewport::ResizeDirection as D;
        let zone = match direction {
            // The north strip stops where the window buttons start.
            D::North => Rect::from_min_max(
                zone.min,
                egui::pos2(zone.right().min(buttons_left), zone.bottom()),
            ),
            // The east strip starts below the title bar.
            D::East if buttons > 0 => Rect::from_min_max(
                egui::pos2(zone.left(), zone.top().max(area.top() + TITLE_BAR)),
                zone.max,
            ),
            // The north-east corner is the Close button when buttons show.
            D::NorthEast if buttons > 0 => continue,
            _ => zone,
        };
        if zone.width() <= 0.0 || zone.height() <= 0.0 {
            continue;
        }
        let response = ui.interact(
            zone,
            ui.scope_id().with(("resize", direction as u8)),
            Sense::click(),
        );
        // Primary button only: right/middle clicks on an edge are not a
        // resize (right-click opens the surface menu).
        let pressed = ui.input(|input| input.pointer.primary_pressed());
        if response.is_pointer_button_down_on() && pressed {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
    if let Some(pointer) = ui.ctx().pointer_latest_pos() {
        let over_buttons =
            buttons > 0 && pointer.x >= buttons_left && pointer.y < area.top() + TITLE_BAR;
        if !over_buttons {
            if let Some(direction) = resize_direction(pointer, area) {
                ui.ctx().set_cursor_icon(resize_cursor(direction));
            }
        }
    }
}

fn draw_window_icon(
    painter: &egui::Painter,
    rect: Rect,
    kind: WindowButton,
    maximized: bool,
    color: Color32,
) {
    let center = rect.center();
    let stroke = Stroke::new(1.5, color);
    let segment = |a: egui::Pos2, b: egui::Pos2| painter.line_segment([a, b], stroke);
    match kind {
        WindowButton::Pin => {
            painter.circle_stroke(egui::pos2(center.x, center.y - 4.0), 3.5, stroke);
            segment(
                egui::pos2(center.x, center.y - 0.5),
                egui::pos2(center.x, center.y + 4.5),
            );
            segment(
                egui::pos2(center.x - 4.5, center.y + 5.0),
                egui::pos2(center.x + 4.5, center.y + 5.0),
            );
        }
        WindowButton::Minimize => {
            segment(
                egui::pos2(center.x - 6.0, center.y + 3.0),
                egui::pos2(center.x + 6.0, center.y + 3.0),
            );
        }
        WindowButton::Maximize if maximized => {
            painter.rect_stroke(
                Rect::from_min_size(egui::pos2(center.x - 6.0, center.y - 6.0), Vec2::splat(9.0)),
                1.0,
                stroke,
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_size(egui::pos2(center.x - 3.0, center.y - 3.0), Vec2::splat(9.0)),
                1.0,
                stroke,
                StrokeKind::Inside,
            );
        }
        WindowButton::Maximize => {
            painter.rect_stroke(
                Rect::from_center_size(center, Vec2::splat(11.0)),
                1.0,
                stroke,
                StrokeKind::Inside,
            );
        }
        WindowButton::Close => {
            let d = 5.0;
            segment(
                egui::pos2(center.x - d, center.y - d),
                egui::pos2(center.x + d, center.y + d),
            );
            segment(
                egui::pos2(center.x + d, center.y - d),
                egui::pos2(center.x - d, center.y + d),
            );
        }
    }
}

fn window_buttons(
    ui: &mut Ui,
    area: Rect,
    maximized: bool,
    pinned: bool,
    pin_supported: bool,
    opacity: f32,
    callbacks: &mut UiCallbacks,
) {
    if opacity < 0.05 {
        return;
    }
    let painter = ui.painter().clone();
    if theme::is_light() && !theme::skin().omarchy {
        // Dark icons vanish over a dark letterbox; back the group with a chip.
        // Omarchy's own bar is already light, so no chip there.
        let count = window_buttons_for(pin_supported).len();
        let chip = Rect::from_min_max(
            egui::pos2(
                area.right() - WINDOW_BUTTON * count as f32 - 4.0,
                area.top() + 4.0,
            ),
            egui::pos2(area.right() - 4.0, area.top() + WINDOW_BUTTON - 4.0),
        );
        painter.rect_filled(
            chip,
            theme::radius_lg(),
            fade(theme::panel_alpha(225), opacity),
        );
        theme::frost(&painter, chip, theme::radius_lg(), opacity, 0.0);
        painter.rect_stroke(
            chip,
            theme::radius_lg(),
            Stroke::new(1.0, fade(theme::edge(), opacity)),
            StrokeKind::Inside,
        );
    }
    let buttons = window_buttons_for(pin_supported);
    let count = buttons.len();
    for (index, kind) in buttons.iter().copied().enumerate() {
        let rect = window_button_rect(area, index, count);
        let id = ui.scope_id().with(("window-button", index));
        let response = ui.interact(rect, id, Sense::click());
        let label = match kind {
            WindowButton::Pin => "Always on top",
            WindowButton::Minimize => "Minimize",
            WindowButton::Maximize => "Maximize",
            WindowButton::Close => "Close",
        };
        if kind == WindowButton::Pin {
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, pinned, label)
            });
        } else {
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        }
        let close = kind == WindowButton::Close;
        let hover = motion(ui.ctx(), id.with("hover"), response.hovered(), 0.12);
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if kind == WindowButton::Pin && pinned {
            painter.rect_filled(
                rect,
                theme::radius_sm(),
                fade(theme::accent_soft(), opacity),
            );
        }
        let press = motion(
            ui.ctx(),
            id.with("press"),
            response.is_pointer_button_down_on(),
            0.09,
        );
        if hover > 0.01 {
            let background = if close {
                theme::danger_soft()
            } else {
                theme::raised()
            };
            painter.rect_filled(
                rect.shrink(press * 2.0),
                theme::radius_sm(),
                fade(background, opacity * hover),
            );
        }
        let color = if close && hover > 0.5 {
            theme::danger()
        } else if kind == WindowButton::Pin && pinned {
            theme::accent()
        } else {
            theme::foreground()
        };
        draw_window_icon(&painter, rect, kind, maximized, fade(color, opacity));
        controls::focus_ring(ui, &response, 0.0, opacity);
        if response.clicked() {
            match kind {
                WindowButton::Pin => (callbacks.on_pin)(),
                WindowButton::Minimize => (callbacks.on_minimize)(),
                WindowButton::Maximize => (callbacks.on_maximize)(),
                WindowButton::Close => (callbacks.on_close)(),
            }
        }
        if kind == WindowButton::Pin {
            response.on_hover_text(if pinned {
                "Unpin always on top"
            } else {
                "Always on top"
            });
        }
    }
}

/// macOS traffic lights: close / minimize / maximize at the top-left.
/// Glyphs appear on hover, like the real thing.
fn traffic_light_buttons(ui: &mut Ui, area: Rect, opacity: f32, callbacks: &mut UiCallbacks) {
    if opacity < 0.05 {
        return;
    }
    let painter = ui.painter().clone();
    let kinds = [
        (WindowButton::Close, Color32::from_rgb(255, 95, 87), "Close"),
        (
            WindowButton::Minimize,
            Color32::from_rgb(254, 188, 46),
            "Minimize",
        ),
        (
            WindowButton::Maximize,
            Color32::from_rgb(40, 200, 64),
            "Maximize",
        ),
    ];
    let group = Rect::from_min_size(
        egui::pos2(area.left() + 12.0, area.top() + 12.0),
        Vec2::new(72.0, 16.0),
    );
    let group_hovered = ui
        .ctx()
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pos| group.expand(6.0).contains(pos));
    let glyphs = motion(
        ui.ctx(),
        Id::unique("cerium-traffic-glyphs"),
        group_hovered,
        0.12,
    );
    for (index, (kind, color, label)) in kinds.into_iter().enumerate() {
        let center = egui::pos2(area.left() + 20.0 + index as f32 * 26.0, area.top() + 20.0);
        let rect = Rect::from_center_size(center, Vec2::splat(20.0));
        let response = ui.interact(
            rect,
            ui.scope_id().with(("traffic-light", index)),
            Sense::click(),
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hover = motion(
            ui.ctx(),
            response.id.with("hover"),
            response.hovered(),
            0.12,
        );
        let radius = 7.5 + hover * 0.8;
        painter.circle_filled(center, radius, fade(color, opacity));
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(0.5, fade(Color32::from_black_alpha(60), opacity)),
        );
        if glyphs > 0.01 {
            let glyph = fade(Color32::from_black_alpha(150), opacity * glyphs);
            let stroke = Stroke::new(1.4, glyph);
            match kind {
                WindowButton::Close => {
                    let d = 2.8;
                    painter.line_segment(
                        [center + Vec2::new(-d, -d), center + Vec2::new(d, d)],
                        stroke,
                    );
                    painter.line_segment(
                        [center + Vec2::new(d, -d), center + Vec2::new(-d, d)],
                        stroke,
                    );
                }
                WindowButton::Minimize => {
                    painter.line_segment(
                        [center + Vec2::new(-3.5, 0.0), center + Vec2::new(3.5, 0.0)],
                        stroke,
                    );
                }
                _ => {
                    painter.rect_stroke(
                        Rect::from_center_size(center, Vec2::splat(6.0)),
                        1.0,
                        stroke,
                        StrokeKind::Inside,
                    );
                }
            }
        }
        controls::focus_ring(ui, &response, 10.0, opacity);
        if response.clicked() {
            match kind {
                WindowButton::Close => (callbacks.on_close)(),
                WindowButton::Minimize => (callbacks.on_minimize)(),
                _ => (callbacks.on_maximize)(),
            }
        }
        response.on_hover_text(label);
    }
}

/// Standalone always-on-top pin at the top-right (macOS layout, where the
/// traffic lights replace the normal window buttons).
fn pin_button(ui: &mut Ui, area: Rect, pinned: bool, opacity: f32, callbacks: &mut UiCallbacks) {
    if opacity < 0.05 {
        return;
    }
    let rect = Rect::from_min_size(
        egui::pos2(area.right() - WINDOW_BUTTON, area.top()),
        Vec2::splat(WINDOW_BUTTON),
    );
    let response = ui.interact(rect, ui.scope_id().with("pin-button"), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, pinned, "Always on top")
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hover = motion(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        0.12,
    );
    if hover > 0.01 {
        ui.painter().rect_filled(
            rect,
            theme::radius_sm(),
            fade(theme::hover_wash(), opacity * hover),
        );
    }
    if pinned {
        ui.painter().rect_filled(
            rect,
            theme::radius_sm(),
            fade(theme::accent_soft(), opacity),
        );
    }
    let color = if pinned {
        theme::accent()
    } else {
        theme::foreground()
    };
    draw_window_icon(
        ui.painter(),
        rect,
        WindowButton::Pin,
        false,
        fade(color, opacity),
    );
    controls::focus_ring(ui, &response, 0.0, opacity);
    if response.clicked() {
        (callbacks.on_pin)();
    }
    response.on_hover_text(if pinned {
        "Unpin always on top"
    } else {
        "Always on top"
    });
}

fn last_input_id() -> Id {
    Id::unique("cerium_last_input")
}

fn opacity_id() -> Id {
    Id::unique("cerium_opacity")
}

/// True when the playback chrome has faded out completely. The player can then
/// repaint on mpv frames alone instead of at the display refresh rate.
pub fn chrome_hidden(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<f32>(opacity_id()).unwrap_or(1.0)) < 0.02
}

fn lerp_opacity(current: f32, target: f32, dt: f32) -> f32 {
    let step = 1.0 - (-dt / 0.11).exp();
    current + (target - current) * step.clamp(0.0, 1.0)
}

/// Real input wakes the chrome; focus/modifier churn and the pointer
/// leaving the window must not, or a background window would keep
/// animating and the controls would flash back as the mouse leaves.
fn event_wakes_chrome(event: &egui::Event) -> bool {
    !matches!(
        event,
        egui::Event::WindowFocused(_) | egui::Event::ModifiersChanged(_) | egui::Event::PointerGone
    )
}

fn chrome_opacity(ctx: &egui::Context, state: &PlaybackState, reduced_motion: bool) -> f32 {
    // The audio deck is the whole interface, not chrome over a picture; it
    // never fades out.
    if view_for_state(state) == View::AudioOnly {
        ctx.data_mut(|data| data.insert_temp(opacity_id(), 1.0));
        return 1.0;
    }
    let now = Instant::now();
    // Real input wakes the chrome; focus and modifier churn must not, or a
    // window playing in the background would keep animating.
    let waking =
        ctx.input(|input| input.pointer.any_down() || input.events.iter().any(event_wakes_chrome));
    if waking {
        ctx.data_mut(|data| data.insert_temp(last_input_id(), now));
    }
    let last = ctx
        .data(|data| data.get_temp::<Instant>(last_input_id()))
        .unwrap_or(now);
    let idle = now.duration_since(last) > FADE_AFTER;
    let keep = !state.playing
        || state.phase == Phase::Loading
        || state.path.is_none()
        || state.error.is_some()
        || egui::Popup::is_any_open(ctx)
        || !idle;
    if keep && !idle && state.playing && state.error.is_none() {
        // Wake up when the idle countdown elapses so the fade actually
        // starts even if nothing else repaints (static frame, low fps).
        let elapsed = now.duration_since(last);
        if elapsed < FADE_AFTER {
            ctx.request_repaint_after(FADE_AFTER - elapsed + Duration::from_millis(10));
        }
    }

    let current = ctx
        .data(|data| data.get_temp::<f32>(opacity_id()))
        .unwrap_or(1.0);
    if reduced_motion {
        let target = if keep { 1.0 } else { 0.0 };
        ctx.data_mut(|data| data.insert_temp(opacity_id(), target));
        return target;
    }
    let dt = ctx.input(|input| input.stable_dt);
    let target = if keep { 1.0 } else { 0.0 };
    let next = lerp_opacity(current, target, dt);
    // Snap the last step so the fade terminates instead of repainting
    // forever on an asymptote. Repaint every frame while fading (the old
    // 80ms cadence made the fade visibly step); the exponential reaches
    // the snap band in about half a second, so this is strictly bounded.
    let next = if (next - target).abs() <= 0.01 {
        target
    } else {
        next
    };
    ctx.data_mut(|data| data.insert_temp(opacity_id(), next));
    if next != target {
        ctx.request_repaint();
    }
    next
}

#[allow(clippy::too_many_arguments)]
pub fn root_ui(
    ui: &mut Ui,
    state: &PlaybackState,
    playlist: &Playlist,
    shader_preset: ShaderPreset,
    custom_speed: f64,
    callbacks: &mut UiCallbacks,
    render: Option<&Arc<RenderSession>>,
    fullscreen: bool,
    pinned: bool,
    pin_supported: bool,
    recents: &[RecentFile],
    thumbnails: &mut Thumbnailer,
    media: &mut Media,
    reduced_motion: bool,
    audio_backdrop: &mut AudioBackdrop,
    update_version: Option<&str>,
    layout: PlayerLayout,
    macos_traffic_lights: bool,
) {
    let ctx = ui.ctx().clone();
    media.poll(&ctx);
    let area = ui.available_rect_before_wrap();
    let stage = stage_rect(area);
    let view = view_for_state(state);
    let hovering = ctx.input(|input| input.raw.hovered_files.len());
    let opacity = chrome_opacity(&ctx, state, reduced_motion);
    set_reduced_motion(&ctx, reduced_motion);

    if opacity < 0.02 && state.playing {
        ctx.set_cursor_icon(egui::CursorIcon::None);
    }

    let keep_frame = keeps_last_frame(state);
    let video_surface = render.is_some() && (view == View::Video || keep_frame);
    if !video_surface {
        ui.painter().rect_filled(area, 0.0, theme::background());
    }

    if view == View::AudioOnly {
        audio::backdrop(ui, area, state, media, *audio_backdrop);
    }

    // Drag the empty surface of every non-player view to move the frameless
    // window; buttons added later keep their own clicks and drags.
    if !fullscreen && !matches!(view, View::Video | View::AudioOnly) {
        let surface = ui.interact(area, ui.scope_id().with("surface-drag"), Sense::drag());
        if surface.drag_started() && !egui::Popup::is_any_open(&ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }

    if video_surface {
        if let Some(session) = render {
            ui.painter().add(session.paint(area));
        }
    }
    // Frosted skins sample the video texture; without a video surface
    // they keep their translucent fills.
    crate::render::set_frost_context(if video_surface { render } else { None }, area);

    // A file is hovering: replace the whole window with the drop target so no
    // control sits under a drop it cannot accept.
    if hovering > 0 {
        drop_overlay(ui, area, hovering);
        if !fullscreen {
            mask_corners(ui, area);
            ui.painter().rect_stroke(
                area,
                CORNER,
                Stroke::new(1.0, fade(theme::edge(), 0.9)),
                StrokeKind::Inside,
            );
        }
        return;
    }
    // Let the drop overlay's entrance reset so the next drag animates in.
    let _ = motion(&ctx, Id::unique("cerium-drop-overlay"), false, 0.18);

    if opacity > 0.01
        && view == View::Video
        && matches!(
            layout,
            PlayerLayout::Classic
                | PlayerLayout::Cinema
                | PlayerLayout::Glass
                | PlayerLayout::Chapters
                | PlayerLayout::CenterCluster
                | PlayerLayout::Ambient
        )
    {
        // Scrims travel with the chrome they back: top wash exits upward,
        // bottom wash downward, matching the bar/title slide.
        let slide = (1.0 - opacity) * 24.0;
        controls::scrim(
            ui,
            Rect::from_min_size(
                egui::pos2(area.left(), area.top() - slide),
                Vec2::new(area.width(), 124.0),
            ),
            opacity,
            true,
            0.9,
        );
        controls::scrim(
            ui,
            Rect::from_min_size(
                egui::pos2(area.left(), area.bottom() - 210.0 + slide),
                Vec2::new(area.width(), 210.0),
            ),
            opacity,
            false,
            1.3,
        );
    }

    let title_font = theme::semibold(12.5);
    let button_count = window_buttons_for(pin_supported).len();
    let title_room =
        (window_button_rect(area, 0, button_count).left() - area.left() - 36.0).max(48.0);
    let fitted_title = controls::fit_display_text(
        ui.painter(),
        &short(&title(state), 64),
        title_font.clone(),
        theme::tertiary(),
        title_room,
    );
    if view == View::Empty {
        ui.painter().text(
            egui::pos2(area.left() + 24.0, area.top() + TITLE_BAR / 2.0),
            Align2::LEFT_CENTER,
            &fitted_title,
            title_font,
            fade(theme::tertiary(), 0.9),
        );
    } else if opacity > 0.01 && layouts::wants_root_title(layout) {
        if theme::is_light() {
            // Dark letterbox would swallow dark title text; give it a chip.
            let width = ui
                .painter()
                .layout_no_wrap(
                    fitted_title.clone(),
                    title_font.clone(),
                    theme::foreground(),
                )
                .size()
                .x;
            let chip = Rect::from_min_size(
                egui::pos2(area.left() + 12.0, area.top() + 6.0 - (1.0 - opacity) * 8.0),
                Vec2::new(width + 24.0, 28.0),
            );
            ui.painter().rect_filled(
                chip,
                theme::radius_lg(),
                fade(theme::panel_alpha(225), opacity),
            );
            theme::frost(ui.painter(), chip, theme::radius_lg(), opacity, 0.0);
            ui.painter().rect_stroke(
                chip,
                theme::radius_lg(),
                Stroke::new(1.0, fade(theme::edge(), opacity)),
                StrokeKind::Inside,
            );
        }
        shadowed_text(
            ui.painter(),
            egui::pos2(
                area.left() + 24.0,
                area.top() + TITLE_BAR / 2.0 - (1.0 - opacity) * 8.0,
            ),
            &fitted_title,
            title_font,
            fade(theme::foreground(), 0.86 * opacity),
            opacity,
        );
    }

    if view == View::Video {
        let clickable = video_click_rect(area);
        let click = ui.interact(
            clickable,
            ui.scope_id().with("video-click"),
            Sense::click_and_drag(),
        );
        // A click that dismisses an open menu/popup (or lands while a
        // modal is up) only closes it; it must not also toggle play,
        // fullscreen, or start a window drag.
        let dismissing = !surface_click_toggles(
            egui::Popup::is_any_open(&ctx),
            !ctx.memory(|memory| memory.allows_interaction(ui.layer_id())),
        );
        if click.drag_started() && !fullscreen && !dismissing {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let center_clicked = layouts::wants_center_transport(layout)
            && controls::center_transport(ui, stage.center(), state.playing, opacity, callbacks);
        if click.clicked() && !center_clicked && !dismissing {
            (callbacks.on_toggle_play)();
        }
        if click.double_clicked() && !center_clicked && !dismissing {
            (callbacks.on_fullscreen)();
        }
        surface_menu(
            &click,
            state,
            shader_preset,
            fullscreen,
            pinned,
            pin_supported,
            playlist.is_empty(),
            update_version,
            callbacks,
        );
    } else if view == View::AudioOnly {
        let background = ui.interact(
            area,
            ui.scope_id().with("audio-background"),
            Sense::click_and_drag(),
        );
        let dismissing = !surface_click_toggles(
            egui::Popup::is_any_open(&ctx),
            !ctx.memory(|memory| memory.allows_interaction(ui.layer_id())),
        );
        if background.drag_started() && !fullscreen && !dismissing {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if background.double_clicked() && !dismissing {
            (callbacks.on_fullscreen)();
        }
        audio::audio_view(
            ui,
            area,
            state,
            playlist,
            media,
            callbacks,
            thumbnails,
            audio_backdrop,
            update_version,
        );
        surface_menu(
            &background,
            state,
            shader_preset,
            fullscreen,
            pinned,
            pin_supported,
            playlist.is_empty(),
            update_version,
            callbacks,
        );
    } else if view == View::Loading {
        loading_state(ui, area, state);
    } else if view == View::Empty {
        empty_state(ui, area, callbacks, recents);
    } else {
        error_state(ui, area, state, callbacks, keep_frame);
    }

    // Title drag registers before layout chrome so top-bar controls
    // (Omarchy waybar modules) stay clickable; empty title area drags.
    if !fullscreen {
        let drag = ui.interact(
            title_drag_rect(area, button_count),
            ui.scope_id().with("title-bar"),
            Sense::click_and_drag(),
        );
        if drag.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        if drag.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if drag.drag_started() && !egui::Popup::is_any_open(&ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() && !egui::Popup::is_any_open(&ctx) {
            (callbacks.on_maximize)();
        }
    }

    if view == View::Video {
        if layout == PlayerLayout::Classic {
            controls::bottom_bar(
                ui,
                area,
                state,
                playlist,
                shader_preset,
                custom_speed,
                opacity,
                callbacks,
                thumbnails,
                update_version,
            );
        } else {
            let title_text = title(state);
            let mut layout_ctx = layouts::LayoutCtx {
                area,
                state,
                playlist,
                shader_preset,
                custom_speed,
                opacity,
                thumbnails,
                update_version,
                title: &title_text,
                fullscreen,
            };
            layouts::chrome(ui, layout, &mut layout_ctx, callbacks);
        }
    }

    volume_osd(ui, area, state, view == View::Video);

    if let Some(notice) = &state.notice {
        // Every view: startup notices land during Loading, and one
        // suppressed there would surface stale (or never) afterwards.
        notice_chip(ui, area, notice, state.notice_id);
    }

    if !fullscreen {
        let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
        // Top chrome slides up as it fades; hit rects translate with the
        // paint so clicks still land on the drawn buttons.
        let top_area = area.translate(Vec2::new(0.0, -(1.0 - opacity) * 10.0));
        if layout == PlayerLayout::Macos && macos_traffic_lights {
            traffic_light_buttons(ui, top_area, opacity, callbacks);
            // Pin keeps its normal slot at the top-right in macOS layout.
            if pin_supported {
                pin_button(ui, top_area, pinned, opacity, callbacks);
            }
        } else {
            window_buttons(
                ui,
                top_area,
                maximized,
                pinned,
                pin_supported,
                opacity,
                callbacks,
            );
        }
    }

    if !fullscreen {
        mask_corners(ui, area);
        ui.painter().rect_stroke(
            area,
            CORNER,
            Stroke::new(1.0, fade(theme::edge(), 0.9)),
            StrokeKind::Inside,
        );
    }

    let maximized = fullscreen || ctx.input(|input| input.viewport().maximized.unwrap_or(false));
    // When the chrome has faded the buttons are not clickable, so the
    // whole edge is resize again.
    let buttons = if opacity >= 0.05 { button_count } else { 0 };
    handle_resize(ui, area, !maximized, buttons);
}

fn delay_menu(
    ui: &mut Ui,
    name: &str,
    value: f64,
    callback: &mut dyn FnMut(f64),
    reset: &mut dyn FnMut(),
) {
    controls::submenu_row(
        ui,
        &format!("{name} {}", crate::session::format_delay(value)),
        false,
        |ui| {
            ui.set_width(controls::popup_width(ui, 190.0));
            for (text, delta) in [("-0.5 s", -0.5), ("-0.1 s", -0.1)] {
                if controls::menu_row(ui, text, false) {
                    callback(delta);
                    ui.close();
                }
            }
            if controls::menu_row(ui, "Reset", value.abs() < 0.001) {
                reset();
                ui.close();
            }
            for (text, delta) in [("+0.1 s", 0.1), ("+0.5 s", 0.5)] {
                if controls::menu_row(ui, text, false) {
                    callback(delta);
                    ui.close();
                }
            }
        },
    );
}

/// Right-click on the picture: the actions a viewer reaches for, flat and real.
#[allow(clippy::too_many_arguments)]
fn surface_menu(
    response: &egui::Response,
    state: &PlaybackState,
    shader_preset: ShaderPreset,
    fullscreen: bool,
    pinned: bool,
    pin_supported: bool,
    playlist_empty: bool,
    update_version: Option<&str>,
    callbacks: &mut UiCallbacks,
) {
    let fade_in = controls::popup_fade(&response.ctx, response);
    egui::Popup::context_menu(response).show(|ui| {
        ui.set_opacity(fade_in);
        ui.set_width(controls::popup_width(ui, 190.0));
        let frost = controls::frost_popup(ui);
        ui.spacing_mut().button_padding = egui::vec2(20.0, 4.0);
        // On a music-sized window the full menu is taller than the window;
        // scroll it rather than letting it run off the edge.
        let max_height = (ui.ctx().content_rect().height() - 24.0).max(120.0);
        egui::ScrollArea::vertical()
            .max_height(max_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if controls::menu_row(ui, if state.playing { "Pause" } else { "Play" }, false) {
                    (callbacks.on_toggle_play)();
                    ui.close();
                }
                if controls::menu_row(ui, "Stop", false) {
                    (callbacks.on_stop)();
                    ui.close();
                }
                if controls::menu_row(ui, "Open file…", false) {
                    (callbacks.on_open_file)();
                    ui.close();
                }
                if state.has_video && controls::menu_row(ui, "Take screenshot", false) {
                    (callbacks.on_screenshot)();
                    ui.close();
                }
                if state.path.is_some() && controls::menu_row(ui, "Media information", false) {
                    (callbacks.on_media_info)();
                    ui.close();
                }
                ui.separator();
                controls::track_menus(ui, state, callbacks);
                if state.has_video {
                    controls::submenu_row(ui, "Video", false, |ui| {
                        ui.set_width(controls::popup_width(ui, 200.0));
                        if controls::menu_row(ui, "Rotate 90° right", state.rotation != 0) {
                            (callbacks.on_rotate)();
                            ui.close();
                        }
                        if controls::menu_row(ui, "Flip horizontal", state.flip_h) {
                            (callbacks.on_flip_h)();
                            ui.close();
                        }
                        if controls::menu_row(ui, "Flip vertical", state.flip_v) {
                            (callbacks.on_flip_v)();
                            ui.close();
                        }
                        controls::submenu_row(ui, "Aspect ratio", false, |ui| {
                            ui.set_width(controls::popup_width(ui, 160.0));
                            for aspect in AspectMode::ALL {
                                if controls::menu_row(ui, aspect.label(), state.aspect == *aspect) {
                                    (callbacks.on_aspect)(*aspect);
                                    ui.close();
                                }
                            }
                        });
                        controls::submenu_row(ui, "Crop", false, |ui| {
                            ui.set_width(controls::popup_width(ui, 160.0));
                            for crop in AspectMode::ALL {
                                let label = if *crop == AspectMode::Auto {
                                    "Off"
                                } else {
                                    crop.label()
                                };
                                if controls::menu_row(ui, label, state.crop == *crop) {
                                    (callbacks.on_crop)(*crop);
                                    ui.close();
                                }
                            }
                        });
                        if controls::menu_row(ui, "Picture adjustments…", false) {
                            (callbacks.on_picture)();
                            ui.close();
                        }
                    });
                }
                controls::submenu_row(ui, "Shaders", false, |ui| {
                    controls::shader_menu(ui, shader_preset, &mut *callbacks.on_shader_preset);
                });
                controls::submenu_row(ui, "A–B loop", false, |ui| {
                    ui.set_width(controls::popup_width(ui, 160.0));
                    if controls::menu_row(ui, "Set A", state.loop_a.is_some()) {
                        (callbacks.on_loop_ab_start)();
                        ui.close();
                    }
                    if controls::menu_row(ui, "Set B", state.loop_b.is_some()) {
                        (callbacks.on_loop_ab_end)();
                        ui.close();
                    }
                    ui.separator();
                    if controls::menu_row(
                        ui,
                        "Clear A–B",
                        state.loop_a.is_none() && state.loop_b.is_none(),
                    ) {
                        (callbacks.on_loop_ab_clear)();
                        ui.close();
                    }
                });
                if state.path.is_some() {
                    delay_menu(
                        ui,
                        "Audio delay",
                        state.audio_delay,
                        &mut *callbacks.on_audio_delay,
                        &mut *callbacks.on_audio_delay_reset,
                    );
                    delay_menu(
                        ui,
                        "Subtitle delay",
                        state.sub_delay,
                        &mut *callbacks.on_subtitle_delay,
                        &mut *callbacks.on_subtitle_delay_reset,
                    );
                }
                ui.separator();
                if controls::menu_row(
                    ui,
                    if fullscreen {
                        "Exit fullscreen"
                    } else {
                        "Fullscreen"
                    },
                    false,
                ) {
                    (callbacks.on_fullscreen)();
                    ui.close();
                }
                if pin_supported && controls::menu_row(ui, "Always on top", pinned) {
                    (callbacks.on_pin)();
                    ui.close();
                }
                ui.separator();
                // These live in the video footer playlist popup; mirror
                // them here so audio-only mode can reach them too.
                if !playlist_empty && controls::menu_row(ui, "Export playlist…", false) {
                    (callbacks.on_playlist_export)();
                    ui.close();
                }
                if controls::menu_row(ui, "Playback profiles…", false) {
                    (callbacks.on_profiles)();
                    ui.close();
                }
                if controls::menu_row(ui, "Add bookmark", false) {
                    (callbacks.on_bookmark_add)();
                    ui.close();
                }
                if controls::menu_row(ui, "Bookmarks…", false) {
                    (callbacks.on_bookmarks)();
                    ui.close();
                }
                if controls::menu_row(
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
                if let Some(version) = update_version {
                    if controls::menu_row(ui, &format!("Update to v{version}…"), false) {
                        (callbacks.on_install_update)();
                        ui.close();
                    }
                }
                ui.separator();
                if controls::menu_row(ui, "Settings…", false) {
                    (callbacks.on_settings)();
                    ui.close();
                }
                if controls::menu_row(ui, "Shortcuts…", false) {
                    (callbacks.on_shortcuts)();
                    ui.close();
                }
                if controls::menu_row(ui, "About Cerium", false) {
                    (callbacks.on_about)();
                    ui.close();
                }
            });
        controls::frost_popup_finish(ui, frost, fade_in);
    });
}

/// Full-window settings page: the host draws the window chrome, the editor
/// draws the content.
pub fn settings_page(
    ui: &mut Ui,
    fullscreen: bool,
    callbacks: &mut UiCallbacks,
    editor: &mut settings::SettingsEditor,
    settings: &mut Settings,
    state: &PlaybackState,
    update: &UpdateState,
) -> settings::SettingsResponse {
    let ctx = ui.ctx().clone();
    let area = ui.available_rect_before_wrap();
    ui.painter().rect_filled(area, 0.0, theme::background());

    if !fullscreen {
        let drag = ui.interact(
            title_drag_rect(area, PLAIN_BUTTONS.len()),
            ui.scope_id().with("settings-title-bar"),
            Sense::click_and_drag(),
        );
        if drag.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        if drag.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            (callbacks.on_maximize)();
        }
        let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
        window_buttons(ui, area, maximized, false, false, 1.0, callbacks);
    }
    ui.painter().text(
        egui::pos2(area.left() + 16.0, area.top() + TITLE_BAR / 2.0),
        Align2::LEFT_CENTER,
        "Settings",
        theme::sans(12.0),
        theme::secondary(),
    );

    let content = Rect::from_min_max(
        egui::pos2(area.left() + 28.0, area.top() + TITLE_BAR + 18.0),
        egui::pos2(area.right() - 28.0, area.bottom() - 20.0),
    );
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            editor.page(ui, settings, state, update)
        })
        .inner;

    if !fullscreen {
        mask_corners(ui, area);
        ui.painter().rect_stroke(
            area,
            CORNER,
            Stroke::new(1.0, fade(theme::edge(), 0.9)),
            StrokeKind::Inside,
        );
    }
    let maximized = fullscreen || ctx.input(|input| input.viewport().maximized.unwrap_or(false));
    handle_resize(ui, area, !maximized, PLAIN_BUTTONS.len());
    response
}

/// About and diagnostics: the same copyable snapshot the log carries, with the
/// engine facts a bug report needs.
pub fn about_panel(
    ctx: &egui::Context,
    diagnostics: &str,
    open: &mut bool,
    on_open_config: &mut dyn FnMut(),
) {
    let fade_in = panel_fade(ctx, "cerium-about", *open);
    if !*open {
        return;
    }
    let frame = modal_frame(fade_in);
    let modal = egui::Modal::new(Id::unique("cerium-about"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_opacity(fade_in);
            ui.set_width(modal_width(ui.ctx(), 520.0));
            let frost = controls::frost_popup(ui);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("About Cerium")
                        .font(theme::semibold(15.0))
                        .color(theme::foreground()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        ui.close();
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
                crate::brand::mark(
                    ui.painter(),
                    rect.center(),
                    48.0,
                    theme::brand_arc(),
                    theme::brand_tick(),
                );
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Cerium")
                            .font(theme::display(28.0))
                            .color(theme::foreground()),
                    );
                    ui.label(
                        RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                            .font(theme::mono(11.0))
                            .color(theme::tertiary()),
                    );
                });
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(if cfg!(windows) {
                    "A quiet, reliable media player for Linux and Windows."
                } else {
                    "A quiet, reliable media player for Linux."
                })
                    .font(theme::sans(12.0))
                    .color(theme::secondary()),
            );
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .max_height(
                    (ui.ctx().content_rect().height() - 200.0).clamp(80.0, 260.0),
                )
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(diagnostics)
                            .font(theme::mono(10.5))
                            .color(theme::secondary()),
                    );
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Copy diagnostics").clicked() {
                    ctx.copy_text(diagnostics.to_string());
                }
                if ui.button("Open config folder").clicked() {
                    on_open_config();
                }
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new("Fonts: Instrument Sans, Vazirmatn and IBM Plex Mono (SIL OFL). Built with egui, libmpv and FFmpeg.")
                    .font(theme::sans(10.5))
                    .color(theme::tertiary()),
            );
            controls::frost_modal_finish(ui, frost, fade_in);
        });
    if modal.should_close() {
        *open = false;
    }
}

/// Two-step consent before changing desktop file associations.
pub fn default_player_panel(ctx: &egui::Context, open: &mut bool) -> bool {
    let fade_in = panel_fade(ctx, "cerium-default-player", *open);
    if !*open {
        return false;
    }
    let frame = modal_frame(fade_in);
    let mut confirmed = false;
    let modal = egui::Modal::new(Id::unique("cerium-default-player"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_opacity(fade_in);
            ui.set_width(modal_width(ui.ctx(), 460.0));
            let frost = controls::frost_popup(ui);
            ui.label(
                RichText::new("Set as default player")
                    .font(theme::semibold(15.0))
                    .color(theme::foreground()),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(if cfg!(windows) {
                    "Windows does not let apps claim file types silently. This opens Default Apps in Settings, where you can choose Cerium."
                } else {
                    "Cerium will become the default handler for the video and audio types listed in its desktop entry. This changes your file associations."
                })
                .font(theme::sans(12.0))
                .color(theme::secondary()),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    *open = false;
                }
                let confirm = egui::Button::new(
                    RichText::new(if cfg!(windows) {
                        "Open Settings"
                    } else {
                        "Set as default"
                    })
                        .font(theme::semibold(12.0))
                        .color(theme::foreground()),
                )
                .fill(theme::raised())
                .stroke(Stroke::new(1.0, theme::accent()));
                if ui.add(confirm).clicked() {
                    *open = false;
                    confirmed = true;
                }
            });
            controls::frost_modal_finish(ui, frost, fade_in);
        });
    if modal.should_close() {
        *open = false;
    }
    confirmed
}

/// Logical (not yet bidi-reordered) title text; callers truncate first
/// and reorder after, so RTL titles keep their beginning.
fn title(state: &PlaybackState) -> String {
    state
        .pending_path
        .as_ref()
        .or(state.path.as_ref())
        .and_then(|p| p.file_stem())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cerium".to_string())
}

/// epaint has no bidi pass: it splits text at font changes and shapes each
/// piece on its own, reversing an RTL piece but still advancing left to right.
/// An RTL run is therefore emitted with its word/punctuation groups reversed
/// while each group keeps logical characters; the renderer reverses each group,
/// which restores the reading order.
pub fn display_text(text: &str) -> Cow<'_, str> {
    use unicode_bidi::BidiClass;
    const SEPARATORS: [BidiClass; 5] = [
        BidiClass::WS,
        BidiClass::ON,
        BidiClass::ES,
        BidiClass::CS,
        BidiClass::ET,
    ];
    let bidi = unicode_bidi::BidiInfo::new(text, None);
    if !bidi.has_rtl() {
        return Cow::Borrowed(text);
    }
    let mut visual = String::with_capacity(text.len());
    for paragraph in &bidi.paragraphs {
        let (_, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
        for run in runs {
            let level = bidi.levels[run.start];
            let chunk = &text[run];
            if !level.is_rtl() {
                visual.push_str(chunk);
                continue;
            }
            let mut groups: Vec<&str> = Vec::new();
            let mut start = 0;
            let mut separator = None;
            for (i, ch) in chunk.char_indices() {
                let is_separator = SEPARATORS.contains(&unicode_bidi::bidi_class(ch));
                if separator.is_some_and(|s| s != is_separator) {
                    groups.push(&chunk[start..i]);
                    start = i;
                }
                separator = Some(is_separator);
            }
            groups.push(&chunk[start..]);
            for group in groups.iter().rev() {
                visual.push_str(group);
            }
        }
    }
    Cow::Owned(visual)
}

fn shadowed_text(
    painter: &egui::Painter,
    pos: egui::Pos2,
    text: &str,
    font: egui::FontId,
    color: Color32,
    opacity: f32,
) {
    painter.text(
        pos + Vec2::new(0.0, 1.0),
        Align2::LEFT_CENTER,
        text,
        font.clone(),
        fade(
            if theme::is_light() {
                Color32::from_white_alpha(140)
            } else {
                Color32::from_black_alpha(110)
            },
            opacity,
        ),
    );
    painter.text(pos, Align2::LEFT_CENTER, text, font, color);
}

/// How far the empty-state block lifts to make room for recents, clamped
/// so the brand mark never slides into or above the title bar.
fn empty_lift(area: Rect, has_recents: bool, compact: bool) -> f32 {
    if !has_recents || compact {
        return 0.0;
    }
    // Mark centre sits at centre.y - 120 - lift; keep it below the title
    // bar with its radius to spare.
    let headroom = area.center().y - 120.0 - (area.top() + TITLE_BAR + 22.0);
    // Slightly negative at the shortest non-compact height, where the
    // mark would otherwise sit inside the title bar.
    headroom.clamp(-40.0, 70.0)
}

fn empty_state(ui: &mut Ui, area: Rect, callbacks: &mut UiCallbacks, recents: &[RecentFile]) {
    let center = area.center();
    let compact = area.width() < 440.0 || area.height() < 360.0;
    let lift = empty_lift(area, !recents.is_empty(), compact);
    let painter = ui.painter();
    if !compact {
        crate::brand::mark(
            painter,
            egui::pos2(center.x, center.y - 120.0 - lift),
            40.0,
            theme::brand_arc(),
            theme::brand_tick(),
        );
    }
    let title_y = if compact {
        center.y - 44.0
    } else {
        center.y - 78.0 - lift
    };
    painter.text(
        egui::pos2(center.x, title_y),
        Align2::CENTER_CENTER,
        "Cerium",
        theme::display(28.0),
        theme::foreground(),
    );
    let hint_y = if compact {
        center.y - 14.0
    } else {
        center.y - 46.0 - lift
    };
    painter.text(
        egui::pos2(center.x, hint_y),
        Align2::CENTER_CENTER,
        "Open a file, or drop one here.",
        theme::sans(13.0),
        theme::secondary(),
    );
    let button = egui::Button::new(
        egui::RichText::new("Open file…")
            .font(theme::semibold(13.0))
            .color(theme::foreground()),
    )
    .fill(theme::raised())
    .stroke(Stroke::new(1.0, theme::hairline()));
    let button_y = if compact {
        center.y + 26.0
    } else {
        center.y - 2.0 - lift
    };
    let rect = Rect::from_center_size(egui::pos2(center.x, button_y), Vec2::new(132.0, 34.0));
    if ui.put(rect, button).clicked() {
        (callbacks.on_open_file)();
    }

    if compact || recents.is_empty() {
        return;
    }

    // Every recent the history setting keeps, scrollable when the list is
    // longer than the space under the button.
    let list_top = center.y + 31.0 - lift;
    let list_rect = Rect::from_min_max(
        egui::pos2(center.x - 190.0, list_top),
        egui::pos2(center.x + 190.0, (area.bottom() - 16.0).max(list_top)),
    );
    if list_rect.height() < 22.0 {
        return;
    }
    let mut chosen = None;
    let mut clear = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (index, recent) in recents.iter().enumerate() {
                    let name = Path::new(&recent.path)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| recent.path.clone());
                    let label = match recent.duration {
                        Some(duration) if duration.is_finite() && duration > 0.0 => {
                            format!(
                                "{}   {}",
                                controls::short_display(&name, 42),
                                clock(duration)
                            )
                        }
                        _ => controls::short_display(&name, 48),
                    };
                    let row = egui::Button::new(
                        egui::RichText::new(label)
                            .font(theme::sans(12.0))
                            .color(theme::secondary()),
                    )
                    .frame(false);
                    let response = ui.add_sized(Vec2::new(380.0, 20.0), row);
                    let response = if name.chars().count() > 42 {
                        response.on_hover_text(display_text(&name).into_owned())
                    } else {
                        response
                    };
                    if response.clicked() {
                        chosen = Some(index);
                    }
                }
                ui.add_space(4.0);
                let clear_button = egui::Button::new(
                    egui::RichText::new("Clear history")
                        .font(theme::sans(11.0))
                        .color(theme::tertiary()),
                )
                .frame(false);
                if ui.add_sized(Vec2::new(380.0, 18.0), clear_button).clicked() {
                    clear = true;
                }
            });
    });
    if let Some(index) = chosen {
        (callbacks.on_recent)(index);
    }
    if clear {
        (callbacks.on_clear_history)();
    }
}

fn loading_state(ui: &Ui, area: Rect, state: &PlaybackState) {
    let center = area.center();
    let painter = ui.painter();
    if !reduced_motion(ui.ctx()) {
        // A rotating arc; repaint is bounded by the loading phase itself.
        let time = ui.ctx().input(|input| input.time) as f32;
        let start = time * 2.6;
        let points: Vec<egui::Pos2> = (0..=24)
            .map(|step| {
                let angle = start + step as f32 / 24.0 * std::f32::consts::TAU * 0.75;
                egui::pos2(
                    center.x + angle.cos() * 10.0,
                    center.y - 46.0 + angle.sin() * 10.0,
                )
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(2.5, theme::accent())));
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
    painter.text(
        egui::pos2(center.x, center.y - 10.0),
        Align2::CENTER_CENTER,
        "Opening…",
        theme::semibold(16.0),
        theme::foreground(),
    );
    let name = state
        .pending_path
        .as_ref()
        .or(state.path.as_ref())
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
        .unwrap_or("the file");
    painter.text(
        egui::pos2(center.x, center.y + 16.0),
        Align2::CENTER_CENTER,
        controls::short_display(name, 48),
        theme::sans(12.0),
        theme::secondary(),
    );
}

/// Volume pill shown briefly when the level or mute changes (keyboard,
/// wheel, slider). Static under reduced motion, gone after 0.9s either
/// way; repaint is bounded by that window.
fn volume_osd(ui: &Ui, area: Rect, state: &PlaybackState, is_video: bool) {
    let ctx = ui.ctx();
    let id = Id::unique("cerium-volume-osd");
    let now = Instant::now();
    let level = if state.volume.is_finite() {
        state.volume.round() as i32
    } else {
        0
    };
    let stored = ctx.data(|data| data.get_temp::<(i32, bool, Option<Instant>)>(id));
    let since = match stored {
        None => None,
        Some((was_level, was_muted, since)) => {
            if was_level != level || was_muted != state.muted {
                Some(now)
            } else {
                since
            }
        }
    };
    ctx.data_mut(|data| data.insert_temp(id, (level, state.muted, since)));
    if !is_video {
        return;
    }
    let Some(start) = since else { return };
    let elapsed = start.elapsed().as_secs_f32();
    if elapsed >= 0.9 {
        ctx.data_mut(|data| data.insert_temp(id, (level, state.muted, None::<Instant>)));
        return;
    }
    let alpha = if reduced_motion(ctx) {
        ctx.request_repaint_after(Duration::from_secs_f32(0.9 - elapsed));
        1.0
    } else {
        ctx.request_repaint();
        (elapsed / 0.15).min(1.0) * ((0.9 - elapsed) / 0.25).clamp(0.0, 1.0)
    };
    if alpha <= 0.01 {
        return;
    }
    let width = 190.0_f32.min((area.width() - 24.0).max(120.0));
    let rect = Rect::from_center_size(
        egui::pos2(
            area.center().x,
            (area.bottom() - 150.0).clamp(area.top() + 28.0, area.bottom() - 28.0),
        ),
        Vec2::new(width, 36.0),
    );
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        theme::radius_lg(),
        fade(theme::panel_alpha(225), alpha),
    );
    theme::frost(painter, rect, theme::radius_lg(), alpha, 0.0);
    painter.rect_stroke(
        rect,
        theme::radius_lg(),
        Stroke::new(1.0, fade(theme::edge(), alpha)),
        StrokeKind::Inside,
    );
    let color = fade(theme::foreground(), alpha);
    controls::draw_speaker(
        painter,
        egui::pos2(rect.left() + 24.0, rect.center().y),
        state.muted || level <= 0,
        color,
    );
    let max = if state.volume_max.is_finite() && state.volume_max > 0.0 {
        state.volume_max
    } else {
        100.0
    };
    let fraction = if state.muted {
        0.0
    } else {
        (level as f64 / max).clamp(0.0, 1.0) as f32
    };
    let track = Rect::from_center_size(
        egui::pos2(rect.center().x + 6.0, rect.center().y),
        Vec2::new(96.0, 4.0),
    );
    painter.rect_filled(
        track,
        theme::radius().min(2.0),
        fade(theme::hairline_strong(), alpha),
    );
    if fraction > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(track.min, Vec2::new(track.width() * fraction, 4.0)),
            theme::radius().min(2.0),
            fade(theme::accent(), alpha),
        );
    }
    painter.text(
        egui::pos2(rect.right() - 16.0, rect.center().y),
        Align2::RIGHT_CENTER,
        if state.muted {
            "Muted".to_string()
        } else {
            format!("{level}%")
        },
        theme::mono(11.5),
        color,
    );
}

/// How long a notice stays up. Errors and failures get longer to read;
/// everything auto-dismisses — nothing here needs action, the surfaces
/// that do (confirm modals, the error state) are separate.
fn notice_lifetime(notice: &str) -> f32 {
    let lower = notice.to_lowercase();
    let errorish = [
        "failed",
        "could not",
        "couldn't",
        "error",
        "limit reached",
        "unavailable",
        "not supported",
        "invalid",
        "denied",
        "need a video",
        "open a file before",
    ]
    .iter()
    .any(|word| lower.contains(word));
    if errorish {
        6.0
    } else {
        3.5
    }
}

fn notice_chip(ui: &Ui, area: Rect, notice: &str, notice_id: u64) {
    // Slide/fade in on each new notice (id, not text, so a repeated
    // message restarts the timer), hold, then fade out and stay gone.
    let ctx = ui.ctx();
    let id = Id::unique("cerium-notice-in");
    let now = Instant::now();
    let since = match ctx.data(|data| data.get_temp::<(u64, Instant)>(id)) {
        Some((seen, since)) if seen == notice_id => since,
        _ => {
            ctx.data_mut(|data| data.insert_temp(id, (notice_id, now)));
            now
        }
    };
    let age = now.duration_since(since).as_secs_f32();
    let lifetime = notice_lifetime(notice);
    let reduced = reduced_motion(ctx);
    if age >= lifetime {
        return;
    }
    // Wake up for the fade-out and the final hide even when paused/idle.
    ctx.request_repaint_after(Duration::from_secs_f32((lifetime - age).max(0.05)));
    let fade_in = if reduced {
        1.0
    } else {
        (age / 0.22).clamp(0.0, 1.0)
    };
    if fade_in < 1.0 {
        ctx.request_repaint();
    }
    let fade_out = if reduced {
        1.0
    } else {
        ((lifetime - age) / 0.4).clamp(0.0, 1.0)
    };
    if fade_out < 1.0 {
        ctx.request_repaint();
    }
    let shown = (1.0 - (1.0 - fade_in).powi(3)) * fade_out;
    let painter = ui.painter();
    let galley = painter.layout(
        notice.to_string(),
        theme::sans(11.5),
        theme::foreground(),
        (area.width() - 160.0)
            .clamp(120.0, 520.0)
            .min(area.width() - 40.0),
    );
    let size = galley.size() + Vec2::new(24.0, 14.0);
    let rect = Rect::from_center_size(
        egui::pos2(
            area.center().x,
            area.top() + TITLE_BAR + 14.0 - (1.0 - shown) * 8.0,
        ),
        size,
    );
    painter.rect_filled(
        rect,
        theme::radius_sm(),
        fade(theme::panel_alpha(238), shown),
    );
    theme::frost(painter, rect, theme::radius_sm(), shown, 0.0);
    painter.rect_stroke(
        rect,
        theme::radius_sm(),
        Stroke::new(1.0, fade(theme::edge(), shown)),
        StrokeKind::Inside,
    );
    painter.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        fade(theme::foreground(), shown),
    );
}

fn error_title(kind: Option<ErrorKind>) -> &'static str {
    match kind {
        Some(ErrorKind::EngineInit) => "Cerium couldn't start",
        Some(ErrorKind::RenderInit) => "Video renderer unavailable",
        _ => "Can't play this file",
    }
}

fn error_details(state: &PlaybackState) -> String {
    let mut lines = Vec::new();
    if let Some(error) = &state.error {
        lines.push(format!("kind: {:?}", error.kind));
        if let Some(detail) = &error.detail {
            lines.push(detail.clone());
        }
    }
    if let Some(path) = &state.path {
        lines.push(format!("file: {}", path.display()));
    }
    if lines.is_empty() {
        "No technical detail available.".to_string()
    } else {
        lines.join("\n")
    }
}

/// A decode failure after playback started keeps the last frame behind the
/// panel; load failures have no frame worth keeping.
fn keeps_last_frame(state: &PlaybackState) -> bool {
    state.phase == Phase::Error
        && state.has_video
        && state
            .error
            .as_ref()
            .is_some_and(|error| error.kind == ErrorKind::Decode)
}

/// Greedy row packing for fixed-width buttons.
fn button_rows<'a>(
    buttons: &[(&'a str, f32)],
    max_width: f32,
    gap: f32,
) -> Vec<Vec<(&'a str, f32)>> {
    let mut rows: Vec<Vec<(&str, f32)>> = Vec::new();
    let mut row: Vec<(&str, f32)> = Vec::new();
    let mut row_width = 0.0;
    for button in buttons {
        let needed = if row.is_empty() {
            button.1
        } else {
            row_width + gap + button.1
        };
        if !row.is_empty() && needed > max_width {
            rows.push(std::mem::take(&mut row));
            row_width = button.1;
        } else {
            row_width = needed;
        }
        row.push(*button);
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

fn error_state(
    ui: &mut Ui,
    area: Rect,
    state: &PlaybackState,
    callbacks: &mut UiCallbacks,
    over_video: bool,
) {
    let center = area.center();
    let kind = state.error.as_ref().map(|error| error.kind);
    let painter = ui.painter().clone();
    if over_video {
        // The veil must match the text painted on it: dark foreground
        // on a black veil is unreadable in light appearance.
        let veil = if theme::is_light() {
            Color32::from_white_alpha(205)
        } else {
            Color32::from_black_alpha(176)
        };
        painter.rect_filled(area, 0.0, veil);
    }
    alert(
        &painter,
        egui::pos2(center.x, center.y - 78.0),
        theme::danger(),
    );
    painter.text(
        egui::pos2(center.x, center.y - 26.0),
        Align2::CENTER_CENTER,
        error_title(kind),
        theme::semibold(16.0),
        theme::foreground(),
    );
    let message = state
        .error
        .as_ref()
        .map(|error| error.message.as_str())
        .unwrap_or("The file could not be opened.");
    let width = (area.width() - 120.0).clamp(220.0, 520.0);
    let galley = painter.layout(
        message.to_string(),
        theme::sans(12.0),
        theme::secondary(),
        width,
    );
    let message_top = center.y - 2.0;
    painter.galley(
        egui::pos2(
            area.left() + (area.width() - galley.size().x) / 2.0,
            message_top,
        ),
        galley.clone(),
        theme::secondary(),
    );

    let startup = matches!(kind, Some(ErrorKind::EngineInit | ErrorKind::RenderInit));
    let retryable = matches!(kind, Some(ErrorKind::Decode | ErrorKind::LoadTimeout));
    let buttons_y = message_top + galley.size().y + 24.0;
    let gap = 8.0;
    let button_height = 30.0;
    let buttons: Vec<(&str, f32)> = if startup {
        vec![("Copy details", 112.0), ("Details", 84.0), ("Quit", 64.0)]
    } else {
        let mut buttons = vec![("Open another file", 136.0)];
        if retryable {
            let label = if kind == Some(ErrorKind::Decode) {
                "Replay"
            } else {
                "Try again"
            };
            buttons.push((label, 84.0));
        }
        buttons.push(("Details", 84.0));
        buttons.push(("Copy details", 112.0));
        buttons
    };
    // Wrap the buttons into centred rows that fit the window instead of
    // running off both edges on narrow widths.
    let rows = button_rows(&buttons, (area.width() - 32.0).max(140.0), gap);
    let details_key = ui.scope_id().with("cerium-error-details");
    let mut details_open = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(details_key).unwrap_or(false));

    let mut row_y = buttons_y;
    for row in &rows {
        let total: f32 = row.iter().map(|(_, width)| width).sum::<f32>()
            + gap * (row.len().saturating_sub(1)) as f32;
        let mut x = center.x - total / 2.0;
        for (label, width) in row {
            let rect = Rect::from_min_size(egui::pos2(x, row_y), Vec2::new(*width, button_height));
            let clicked = ui.put(rect, egui::Button::new(*label)).clicked();
            if clicked {
                match *label {
                    "Open another file" => (callbacks.on_open_file)(),
                    "Try again" | "Replay" => (callbacks.on_retry)(),
                    "Copy details" => (callbacks.on_copy_details)(),
                    "Quit" => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                    "Details" => {
                        details_open = !details_open;
                        ui.ctx()
                            .data_mut(|data| data.insert_temp(details_key, details_open));
                    }
                    _ => {}
                }
            }
            x += width + gap;
        }
        row_y += button_height + gap;
    }
    let buttons_bottom = row_y - gap;
    let open = details_open;

    let panel_width = width.min(560.0);
    let panel_top = buttons_bottom + 18.0;
    let panel_height = (area.bottom() - 48.0 - panel_top).clamp(0.0, 112.0);
    let panel_rect = Rect::from_min_size(
        egui::pos2(center.x - panel_width / 2.0, panel_top),
        Vec2::new(panel_width, panel_height),
    );
    if open && panel_height > 24.0 {
        ui.painter()
            .rect_filled(panel_rect, theme::radius(), theme::surface());
        // Long paths/engine strings scroll inside the panel instead of
        // painting over the hint and past the window edge.
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(panel_rect.shrink(10.0)),
            |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(error_details(state))
                                    .font(theme::mono(10.5))
                                    .color(theme::secondary()),
                            )
                            .wrap(),
                        );
                    });
            },
        );
    }

    if !startup {
        let hint_y = if open {
            panel_rect.bottom() + 16.0
        } else {
            buttons_bottom + 22.0
        };
        painter.text(
            egui::pos2(center.x, hint_y),
            Align2::CENTER_CENTER,
            "Drop another file to try again.",
            theme::sans(11.5),
            theme::tertiary(),
        );
    }
}

fn drop_overlay(ui: &Ui, area: Rect, files: usize) {
    let shown = motion(ui.ctx(), Id::unique("cerium-drop-overlay"), true, 0.18);
    let painter = ui.painter();
    let (veil, inner) = if theme::is_light() {
        (
            Color32::from_white_alpha((205.0 * shown) as u8),
            Color32::from_white_alpha((110.0 * shown) as u8),
        )
    } else {
        (
            Color32::from_black_alpha((170.0 * shown) as u8),
            Color32::from_black_alpha((70.0 * shown) as u8),
        )
    };
    painter.rect_filled(area, 0.0, veil);
    let target = area.shrink(10.0 + (1.0 - shown) * 10.0);
    painter.rect_filled(target, theme::radius_lg(), inner);
    painter.rect_stroke(
        target,
        theme::radius_lg(),
        Stroke::new(1.5, fade(theme::accent(), shown)),
        StrokeKind::Inside,
    );

    let center = area.center() + Vec2::new(0.0, (1.0 - shown) * 8.0);
    film(
        painter,
        center - Vec2::new(0.0, 40.0),
        fade(theme::accent(), shown),
    );
    let headline = if files == 1 {
        "Drop to play".to_string()
    } else {
        format!("Drop {files} files to play")
    };
    painter.text(
        center,
        Align2::CENTER_CENTER,
        headline,
        theme::semibold(17.0),
        fade(theme::foreground(), shown),
    );
    painter.text(
        center + Vec2::new(0.0, 24.0),
        Align2::CENTER_CENTER,
        "Release to add to the playlist",
        theme::sans(12.0),
        fade(theme::secondary(), shown),
    );
}

/// Round the video into the window: mask the four corner squares outside the
/// arc, then draw the hairline on top. Renderers have no rounded clip, so the
/// mask is a triangle fan from the corner to the arc.
fn mask_corners(ui: &Ui, area: Rect) {
    let radius = CORNER.min(area.width() / 2.0).min(area.height() / 2.0);
    let corners = [
        (
            egui::pos2(area.left(), area.top()),
            std::f32::consts::PI,
            egui::vec2(radius, radius),
        ),
        (
            egui::pos2(area.right(), area.top()),
            1.5 * std::f32::consts::PI,
            egui::vec2(-radius, radius),
        ),
        (
            egui::pos2(area.right(), area.bottom()),
            0.0,
            egui::vec2(-radius, -radius),
        ),
        (
            egui::pos2(area.left(), area.bottom()),
            0.5 * std::f32::consts::PI,
            egui::vec2(radius, -radius),
        ),
    ];
    // One mesh for all four fans instead of 48 tiny draw calls a frame.
    let mut mesh = egui::Mesh::default();
    for (corner, start, towards) in corners {
        let center = corner + towards;
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: corner,
            uv: egui::epaint::WHITE_UV,
            color: theme::background(),
        });
        for step in 0..=12 {
            let angle = start + (std::f32::consts::FRAC_PI_2) * step as f32 / 12.0;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: center + Vec2::new(angle.cos() * radius, angle.sin() * radius),
                uv: egui::epaint::WHITE_UV,
                color: theme::background(),
            });
        }
        for step in 1..=12u32 {
            mesh.indices
                .extend_from_slice(&[base, base + step, base + step + 1]);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

fn film(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let rect = Rect::from_center_size(center, Vec2::new(46.0, 34.0));
    painter.rect_stroke(
        rect,
        theme::radius_sm(),
        Stroke::new(1.5, color),
        StrokeKind::Inside,
    );
    for index in 0..3 {
        let x = rect.left() + 10.0 + index as f32 * 13.0;
        painter.rect_filled(
            Rect::from_center_size(egui::pos2(x, rect.top() + 7.0), Vec2::new(5.0, 4.0)),
            1.0,
            color,
        );
        painter.rect_filled(
            Rect::from_center_size(egui::pos2(x, rect.bottom() - 7.0), Vec2::new(5.0, 4.0)),
            1.0,
            color,
        );
    }
    painter.add(Shape::convex_polygon(
        vec![
            center + Vec2::new(-4.0, -6.0),
            center + Vec2::new(-4.0, 6.0),
            center + Vec2::new(7.0, 0.0),
        ],
        color,
        Stroke::NONE,
    ));
}

fn alert(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    painter.circle_stroke(center, 15.0, Stroke::new(1.5, color));
    painter.line_segment(
        [center + Vec2::new(0.0, -7.0), center + Vec2::new(0.0, 2.0)],
        Stroke::new(1.8, color),
    );
    painter.circle_filled(center + Vec2::new(0.0, 7.0), 1.2, color);
}

/// Read-only media information modal; Copy writes the same text the panel shows.
pub fn media_info_panel(ctx: &egui::Context, info: &MediaInfo, open: &mut bool) {
    let fade_in = panel_fade(ctx, "cerium-media-info", *open);
    if !*open {
        return;
    }
    let frame = modal_frame(fade_in);
    let modal = egui::Modal::new(Id::unique("cerium-media-info"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_opacity(fade_in);
            ui.set_width(modal_width(ui.ctx(), 520.0));
            let frost = controls::frost_popup(ui);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Media information")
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
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() - 180.0).clamp(100.0, 460.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (title, rows) in [
                        ("File", &info.file),
                        ("Video", &info.video),
                        ("Audio", &info.audio),
                        ("Subtitles", &info.subtitles),
                        ("Playback", &info.playback),
                    ] {
                        if rows.is_empty() {
                            continue;
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(title)
                                .font(theme::sans(10.5))
                                .color(theme::tertiary()),
                        );
                        ui.add_space(2.0);
                        for (label, value) in rows {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    RichText::new(format!("{label}:"))
                                        .font(theme::sans(12.0))
                                        .color(theme::secondary()),
                                );
                                ui.label(
                                    RichText::new(value)
                                        .font(theme::sans(12.0))
                                        .color(theme::foreground()),
                                );
                            });
                        }
                    }
                });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);
            if ui.button("Copy").clicked() {
                ctx.copy_text(info.as_text());
            }
            controls::frost_modal_finish(ui, frost, fade_in);
        });
    if modal.should_close() {
        *open = false;
    }
}

fn picture_slider(ui: &mut Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.add(
        egui::Slider::new(value, range)
            .text(label)
            .trailing_fill(true),
    );
}

/// Live video equalizer and zoom; changes apply on the same frame.
pub fn picture_panel(
    ctx: &egui::Context,
    picture: Picture,
    open: &mut bool,
    on_change: &mut dyn FnMut(Picture),
) {
    let fade_in = panel_fade(ctx, "cerium-picture", *open);
    if !*open {
        return;
    }
    let mut next = picture;
    let frame = modal_frame(fade_in);
    let modal = egui::Modal::new(Id::unique("cerium-picture"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_opacity(fade_in);
            ui.set_width(modal_width(ui.ctx(), 420.0));
            let frost = controls::frost_popup(ui);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Picture")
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
            ui.separator();
            ui.add_space(8.0);
            ui.spacing_mut().slider_width = 240.0;
            ui.add(
                egui::Slider::new(&mut next.zoom, -2.0..=2.0)
                    .text("Zoom")
                    .custom_formatter(|v, _| format!("{:.0} %", 100.0 * 2f64.powf(v)))
                    .trailing_fill(true),
            );
            for (label, value) in [
                ("Brightness", &mut next.brightness),
                ("Contrast", &mut next.contrast),
                ("Saturation", &mut next.saturation),
                ("Gamma", &mut next.gamma),
                ("Hue", &mut next.hue),
            ] {
                ui.add_space(4.0);
                picture_slider(ui, label, value, -Picture::RANGE..=Picture::RANGE);
            }
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Reset").clicked() {
                    next = Picture::default();
                }
                ui.label(
                    RichText::new("Changes apply immediately.")
                        .font(theme::sans(11.0))
                        .color(theme::tertiary()),
                );
            });
            controls::frost_modal_finish(ui, frost, fade_in);
        });
    if next != picture {
        on_change(next);
    }
    if modal.should_close() {
        *open = false;
    }
}

pub enum BookmarkAction {
    Add(String),
    Jump(usize),
    Delete(usize),
}

/// Scene bookmarks for the current file: jump, delete, or add at the
/// current position with an optional note.
pub fn bookmarks_panel(
    ctx: &egui::Context,
    bookmarks: &[Bookmark],
    has_file: bool,
    note: &mut String,
    open: &mut bool,
) -> Option<BookmarkAction> {
    let fade_in = panel_fade(ctx, "cerium-bookmarks", *open);
    if !*open {
        return None;
    }
    let mut action = None;
    let frame = modal_frame(fade_in);
    let modal = egui::Modal::new(Id::unique("cerium-bookmarks"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_opacity(fade_in);
            ui.set_width(modal_width(ui.ctx(), 460.0));
            let frost = controls::frost_popup(ui);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Bookmarks")
                        .font(theme::semibold(15.0))
                        .color(theme::foreground()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        ui.close();
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new("Saved moments in this file. Markers show on the seek bar.")
                    .font(theme::sans(12.0))
                    .color(theme::secondary()),
            );
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            if !has_file {
                ui.label(
                    RichText::new("Open a file first.")
                        .font(theme::sans(12.0))
                        .color(theme::tertiary()),
                );
            } else if bookmarks.is_empty() {
                ui.label(
                    RichText::new("No bookmarks yet. Add one at the current position below.")
                        .font(theme::sans(12.0))
                        .color(theme::tertiary()),
                );
            } else {
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (index, bookmark) in bookmarks.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(clock(bookmark.position))
                                        .font(theme::mono(12.0))
                                        .color(theme::foreground()),
                                );
                                if !bookmark.note.is_empty() {
                                    ui.label(
                                        RichText::new(controls::short_display(&bookmark.note, 36))
                                            .font(theme::sans(12.0))
                                            .color(theme::secondary()),
                                    );
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Delete").clicked() {
                                            action = Some(BookmarkAction::Delete(index));
                                        }
                                        if ui.button("Jump").clicked() {
                                            action = Some(BookmarkAction::Jump(index));
                                            ui.close();
                                        }
                                    },
                                );
                            });
                        }
                    });
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(note)
                        .hint_text("Note (optional)")
                        .desired_width(220.0),
                );
                if ui
                    .add_enabled(has_file, egui::Button::new("Add at current position"))
                    .clicked()
                {
                    action = Some(BookmarkAction::Add(note.trim().to_string()));
                }
            });
            controls::frost_modal_finish(ui, frost, fade_in);
        });
    if modal.should_close() {
        *open = false;
    }
    action
}

pub enum ProfileAction {
    Save,
    Apply(usize),
    Delete(usize),
}

/// Saved playback profiles: apply, delete, or capture the current shape.
pub fn profiles_panel(
    ctx: &egui::Context,
    profiles: &[PlaybackProfile],
    name: &mut String,
    open: &mut bool,
) -> Option<ProfileAction> {
    let fade_in = panel_fade(ctx, "cerium-profiles", *open);
    if !*open {
        return None;
    }
    let mut action = None;
    let frame = modal_frame(fade_in);
    let modal = egui::Modal::new(Id::unique("cerium-profiles"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_opacity(fade_in);
            ui.set_width(modal_width(ui.ctx(), 460.0));
            let frost = controls::frost_popup(ui);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Playback profiles")
                        .font(theme::semibold(15.0))
                        .color(theme::foreground()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        ui.close();
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Speed, loop, shuffle, subtitle style and picture adjustments, saved together and applied in one click.",
                )
                .font(theme::sans(12.0))
                .color(theme::secondary()),
            );
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            if profiles.is_empty() {
                ui.label(
                    RichText::new(
                        "No profiles yet. Set playback up the way you like, name it below and save.",
                    )
                    .font(theme::sans(12.0))
                    .color(theme::tertiary()),
                );
            } else {
                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let pending_id = Id::unique("cerium-profile-delete-pending");
                        let mut pending = ui
                            .data(|data| data.get_temp::<usize>(pending_id))
                            .filter(|index| *index < profiles.len());
                        for (index, profile) in profiles.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(controls::short_display(&profile.name, 40))
                                        .font(theme::sans(12.0))
                                        .color(theme::foreground()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if pending == Some(index) {
                                            if ui.button("Confirm delete").clicked() {
                                                action = Some(ProfileAction::Delete(index));
                                                pending = None;
                                            }
                                            if ui.button("Keep").clicked() {
                                                pending = None;
                                            }
                                        } else {
                                            if ui.button("Delete").clicked() {
                                                pending = Some(index);
                                            }
                                            if ui.button("Apply").clicked() {
                                                action = Some(ProfileAction::Apply(index));
                                                pending = None;
                                                ui.close();
                                            }
                                        }
                                    },
                                );
                            });
                        }
                        ui.data_mut(|data| match pending {
                            Some(index) => {
                                data.insert_temp(pending_id, index);
                            }
                            None => data.remove::<usize>(pending_id),
                        });
                    });
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text("Profile name")
                        .desired_width(220.0)
                        .char_limit(crate::settings::schema::PROFILE_NAME_MAX),
                );
                let at_limit = profiles.len() >= crate::settings::schema::PROFILE_LIMIT
                    && !profiles
                        .iter()
                        .any(|profile| profile.name.eq_ignore_ascii_case(name.trim()));
                let can_save = !name.trim().is_empty() && !at_limit;
                if ui
                    .add_enabled(can_save, egui::Button::new("Save current"))
                    .clicked()
                {
                    action = Some(ProfileAction::Save);
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    if profiles.len() >= crate::settings::schema::PROFILE_LIMIT {
                        "Profile limit reached; saving with an existing name updates it, or delete one first."
                    } else {
                        "Saving with an existing name updates it."
                    },
                )
                .font(theme::sans(11.0))
                .color(theme::tertiary()),
            );
            controls::frost_modal_finish(ui, frost, fade_in);
        });
    if modal.should_close() {
        *open = false;
        ctx.data_mut(|data| data.remove::<usize>(Id::unique("cerium-profile-delete-pending")));
    }
    action
}

#[cfg(test)]
mod tests {
    use super::theme::accent;
    use super::{
        button_rows, chrome_opacity, display_text, empty_lift, error_details, error_title,
        event_wakes_chrome, keeps_last_frame, lerp_opacity, resize_direction, resize_zones,
        title_drag_rect, video_click_rect, window_button_rect, PIN_BUTTONS, PLAIN_BUTTONS,
        TITLE_BAR,
    };
    use crate::settings::{AudioBackdrop, ShaderPreset};
    use crate::state::{view_for_state, ErrorKind, Phase, PlaybackState, View};
    use crate::update::UpdateState;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    #[test]
    fn rtl_names_are_reordered_without_reversing_the_glyph_run() {
        assert_eq!(display_text("فیلم.mp4").as_ref(), "mp4.فیلم");
        assert_eq!(
            display_text("فیلم-آزمایشی.mp4").as_ref(),
            "mp4.آزمایشی-فیلم"
        );
        assert_eq!(display_text("کاور آزمایشی").as_ref(), "آزمایشی کاور");
        assert_eq!(display_text("clip.mp4").as_ref(), "clip.mp4");
    }

    #[test]
    fn modal_width_fits_the_minimum_window() {
        // 360pt window, 40pt frame margin: content must stay inside.
        assert!(super::modal_width_for(360.0, 520.0) + 40.0 <= 360.0);
        assert_eq!(super::modal_width_for(1280.0, 520.0), 520.0);
        assert_eq!(super::modal_width_for(800.0, 460.0), 460.0);
    }

    #[test]
    fn dismiss_click_never_toggles_play() {
        assert!(super::surface_click_toggles(false, false));
        assert!(!super::surface_click_toggles(true, false));
        assert!(!super::surface_click_toggles(false, true));
        assert!(!super::surface_click_toggles(true, true));
    }

    #[test]
    fn notices_auto_dismiss_errors_last_longer() {
        assert_eq!(
            super::notice_lifetime("Screenshot saved to ~/Pictures"),
            3.5
        );
        assert_eq!(super::notice_lifetime("Bookmark added."), 3.5);
        assert_eq!(super::notice_lifetime("Screenshot failed: disk full"), 6.0);
        assert_eq!(
            super::notice_lifetime("Could not save the playlist: x"),
            6.0
        );
    }

    #[test]
    fn opacity_fades_smoothly_toward_target() {
        let faded = lerp_opacity(1.0, 0.0, 0.08);
        assert!(
            faded > 0.0 && faded < 1.0,
            "fade must be gradual, got {faded}"
        );
        assert_eq!(lerp_opacity(0.5, 0.5, 0.1), 0.5);
    }

    #[test]
    fn error_titles_follow_the_error_kind() {
        assert_eq!(
            error_title(Some(ErrorKind::EngineInit)),
            "Cerium couldn't start"
        );
        assert_eq!(
            error_title(Some(ErrorKind::RenderInit)),
            "Video renderer unavailable"
        );
        assert_eq!(error_title(Some(ErrorKind::Decode)), "Can't play this file");
        assert_eq!(error_title(None), "Can't play this file");
    }

    #[test]
    fn reduced_motion_skips_the_chrome_fade() {
        let ctx = egui::Context::default();
        let state = PlaybackState {
            playing: true,
            path: Some(PathBuf::from("clip.mkv")),
            phase: Phase::Ready,
            has_video: true,
            ..Default::default()
        };
        let mut opacity = 1.0;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
            ctx.data_mut(|data| {
                data.insert_temp(
                    super::last_input_id(),
                    Instant::now() - super::FADE_AFTER - Duration::from_secs(1),
                )
            });
            opacity = chrome_opacity(ctx, &state, true);
        });
        output.textures_delta.clear();
        assert_eq!(opacity, 0.0);
    }

    #[test]
    fn only_a_mid_file_decode_error_keeps_the_last_frame() {
        let mut state = PlaybackState::default();
        state.phase = Phase::Error;
        state.has_video = true;
        state.error = Some(crate::state::CeriumError::decode());
        assert!(keeps_last_frame(&state));
        state.error = Some(crate::state::CeriumError::unsupported());
        assert!(!keeps_last_frame(&state));
        state.error = Some(crate::state::CeriumError::decode());
        state.has_video = false;
        assert!(!keeps_last_frame(&state));
    }

    #[test]
    fn error_details_include_the_engine_string() {
        let mut state = PlaybackState::default();
        state.fail(crate::state::CeriumError::engine_init("mpv: bad option"));
        let details = error_details(&state);
        assert!(details.contains("EngineInit"));
        assert!(details.contains("mpv: bad option"));
    }

    fn window_area() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0))
    }

    #[test]
    fn resize_hit_test_covers_eight_edges_and_corners() {
        use egui::viewport::ResizeDirection as D;
        let area = window_area();
        let cases = [
            (egui::pos2(4.0, 360.0), D::West),
            (egui::pos2(1276.0, 360.0), D::East),
            (egui::pos2(640.0, 4.0), D::North),
            (egui::pos2(640.0, 716.0), D::South),
            (egui::pos2(4.0, 4.0), D::NorthWest),
            (egui::pos2(1276.0, 4.0), D::NorthEast),
            (egui::pos2(4.0, 716.0), D::SouthWest),
            (egui::pos2(1276.0, 716.0), D::SouthEast),
        ];
        for (pos, expected) in cases {
            assert_eq!(resize_direction(pos, area), Some(expected), "{pos:?}");
        }
    }

    #[test]
    fn resize_hit_test_leaves_a_dead_zone_inside() {
        let area = window_area();
        assert_eq!(resize_direction(egui::pos2(640.0, 360.0), area), None);
        assert_eq!(resize_direction(egui::pos2(20.0, 360.0), area), None);
        assert_eq!(resize_direction(egui::pos2(640.0, 12.0), area), None);
    }

    #[test]
    fn window_buttons_never_overlap_the_video_or_the_drag_area() {
        let area = window_area();
        let video = video_click_rect(area);
        for count in [PLAIN_BUTTONS.len(), PIN_BUTTONS.len()] {
            let drag = title_drag_rect(area, count);
            for index in 0..count {
                let button = window_button_rect(area, index, count);
                assert!(button.bottom() <= video.top(), "button {index}");
                assert!(button.left() >= drag.right(), "button {index}");
                assert!(button.bottom() <= area.top() + TITLE_BAR);
            }
        }
    }

    #[test]
    fn pin_adds_a_fourth_slot_and_keeps_the_row_flush() {
        let area = window_area();
        let close = window_button_rect(area, 3, 4);
        assert_eq!(close.right(), area.right());
        assert_eq!(window_button_rect(area, 0, 4).left(), area.right() - 160.0);
        assert_eq!(window_button_rect(area, 0, 3).left(), area.right() - 120.0);
    }

    fn root_frame(
        ctx: &egui::Context,
        state: &PlaybackState,
        playlist: &crate::playlist::Playlist,
        callbacks: &mut super::UiCallbacks,
        thumbs: &mut crate::thumbs::Thumbnailer,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        root_frame_with_update(ctx, state, playlist, callbacks, thumbs, None, events)
    }

    fn root_frame_with_update(
        ctx: &egui::Context,
        state: &PlaybackState,
        playlist: &crate::playlist::Playlist,
        callbacks: &mut super::UiCallbacks,
        thumbs: &mut crate::thumbs::Thumbnailer,
        update_version: Option<&str>,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut media = crate::probe::Media::new();
        let mut backdrop = AudioBackdrop::Blur;
        let input = egui::RawInput {
            screen_rect: Some(window_area()),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    super::root_ui(
                        ui,
                        state,
                        playlist,
                        ShaderPreset::Off,
                        1.5,
                        callbacks,
                        None,
                        false,
                        false,
                        true,
                        &[],
                        thumbs,
                        &mut media,
                        false,
                        &mut backdrop,
                        update_version,
                        super::PlayerLayout::Classic,
                        true,
                    );
                });
        });
        output.textures_delta.clear();
        output
    }

    fn video_state() -> PlaybackState {
        PlaybackState {
            path: Some(PathBuf::from("clip.mkv")),
            phase: Phase::Ready,
            has_video: true,
            duration: 30.0,
            volume: 70.0,
            ..Default::default()
        }
    }

    fn drag_started(output: &egui::FullOutput) -> bool {
        output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|viewport| {
                viewport
                    .commands
                    .iter()
                    .any(|command| matches!(command, egui::ViewportCommand::StartDrag))
            })
    }

    #[test]
    fn dragging_the_video_moves_the_window() {
        use crate::playlist::Playlist;
        use crate::thumbs::Thumbnailer;

        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        let state = video_state();
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("clip.mkv"));
        let mut callbacks = callbacks();
        let mut thumbs = Thumbnailer::new();
        let start = egui::pos2(640.0, 360.0);
        let modifiers = egui::Modifiers::default();

        root_frame(&ctx, &state, &playlist, &mut callbacks, &mut thumbs, vec![]);
        root_frame(
            &ctx,
            &state,
            &playlist,
            &mut callbacks,
            &mut thumbs,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                },
            ],
        );
        let output = root_frame(
            &ctx,
            &state,
            &playlist,
            &mut callbacks,
            &mut thumbs,
            vec![egui::Event::PointerMoved(start + egui::vec2(40.0, 20.0))],
        );
        assert!(
            drag_started(&output),
            "drag on the video must move the window"
        );
    }

    #[test]
    fn clicking_the_video_still_toggles_playback() {
        use crate::playlist::Playlist;
        use crate::thumbs::Thumbnailer;
        use std::cell::Cell;
        use std::rc::Rc;

        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        let state = video_state();
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("clip.mkv"));
        let clicks = Rc::new(Cell::new(0));
        let counted = Rc::clone(&clicks);
        let mut callbacks = callbacks();
        callbacks.on_toggle_play = Box::new(move || counted.set(counted.get() + 1));
        let mut thumbs = Thumbnailer::new();
        let start = egui::pos2(640.0, 360.0);
        let modifiers = egui::Modifiers::default();

        root_frame(&ctx, &state, &playlist, &mut callbacks, &mut thumbs, vec![]);
        root_frame(
            &ctx,
            &state,
            &playlist,
            &mut callbacks,
            &mut thumbs,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                },
            ],
        );
        let output = root_frame(
            &ctx,
            &state,
            &playlist,
            &mut callbacks,
            &mut thumbs,
            vec![egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers,
            }],
        );
        assert!(!drag_started(&output));
        assert_eq!(clicks.get(), 1, "a plain click must still toggle playback");
    }

    fn callbacks() -> super::UiCallbacks {
        super::UiCallbacks {
            on_toggle_play: Box::new(|| {}),
            on_next: Box::new(|| {}),
            on_previous: Box::new(|| {}),
            on_seek: Box::new(|_| {}),
            on_volume: Box::new(|_| {}),
            on_mute: Box::new(|| {}),
            on_speed: Box::new(|_| {}),
            on_custom_speed: Box::new(|_| {}),
            on_loop: Box::new(|_| {}),
            on_shuffle: Box::new(|_| {}),
            on_rotate: Box::new(|| {}),
            on_flip_h: Box::new(|| {}),
            on_flip_v: Box::new(|| {}),
            on_aspect: Box::new(|_| {}),
            on_crop: Box::new(|_| {}),
            on_audio_delay: Box::new(|_| {}),
            on_subtitle_delay: Box::new(|_| {}),
            on_audio_delay_reset: Box::new(|| {}),
            on_subtitle_delay_reset: Box::new(|| {}),
            on_loop_ab_start: Box::new(|| {}),
            on_loop_ab_end: Box::new(|| {}),
            on_loop_ab_clear: Box::new(|| {}),
            on_fullscreen: Box::new(|| {}),
            on_stop: Box::new(|| {}),
            on_screenshot: Box::new(|| {}),
            on_media_info: Box::new(|| {}),
            on_picture: Box::new(|| {}),
            on_picture_change: Box::new(|_| {}),
            on_pin: Box::new(|| {}),
            on_playlist_select: Box::new(|_| {}),
            on_playlist_remove: Box::new(|_| {}),
            on_playlist_move: Box::new(|_, _| {}),
            on_playlist_export: Box::new(|| {}),
            on_track: Box::new(|_, _| {}),
            on_audio_devices: Box::new(Vec::new),
            on_audio_device: Box::new(|_| {}),
            on_external_audio: Box::new(|| {}),
            on_subtitle_style: Box::new(|_| {}),
            on_shader_preset: Box::new(|_| {}),
            on_maximize: Box::new(|| {}),
            on_minimize: Box::new(|| {}),
            on_close: Box::new(|| {}),
            on_copy_details: Box::new(|| {}),
            on_open_file: Box::new(|| {}),
            on_recent: Box::new(|_| {}),
            on_clear_history: Box::new(|| {}),
            on_shortcuts: Box::new(|| {}),
            on_settings: Box::new(|| {}),
            on_about: Box::new(|| {}),
            on_set_default: Box::new(|| {}),
            on_profiles: Box::new(|| {}),
            on_bookmark_add: Box::new(|| {}),
            on_bookmarks: Box::new(|| {}),
            on_open_config: Box::new(|| {}),
            on_retry: Box::new(|| {}),
            on_install_update: Box::new(|| {}),
        }
    }

    fn accesskit_nodes(mut output: egui::FullOutput) -> Vec<egui::accesskit::Node> {
        output.textures_delta.clear();
        output
            .platform_output
            .accesskit_update
            .expect("accesskit tree")
            .nodes
            .into_iter()
            .map(|(_, node)| node)
            .collect()
    }

    fn accesskit_labels(nodes: &[egui::accesskit::Node]) -> Vec<String> {
        nodes
            .iter()
            .filter_map(|node| node.label().map(str::to_string))
            .collect()
    }

    fn labeled<'a>(nodes: &'a [egui::accesskit::Node], label: &str) -> &'a egui::accesskit::Node {
        nodes
            .iter()
            .find(|node| node.label().is_some_and(|value| value == label))
            .unwrap_or_else(|| panic!("missing {label}"))
    }

    #[test]
    fn playlist_popup_rows_share_the_same_height() {
        use crate::playlist::Playlist;
        use crate::thumbs::Thumbnailer;

        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        ctx.enable_accesskit();
        let state = video_state();
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("clip.mkv"));
        playlist.push(PathBuf::from("second.mkv"));
        let picked = std::sync::Arc::new(std::sync::Mutex::new(None));
        let mut callbacks = callbacks();
        let chosen = picked.clone();
        callbacks.on_shader_preset = Box::new(move |preset| *chosen.lock().unwrap() = Some(preset));
        let mut thumbs = Thumbnailer::new();
        let nodes = accesskit_nodes(root_frame(
            &ctx,
            &state,
            &playlist,
            &mut callbacks,
            &mut thumbs,
            vec![],
        ));
        let rect = labeled(&nodes, "Playlist")
            .bounds()
            .expect("playlist bounds");
        let center = |rect: egui::accesskit::Rect| {
            egui::pos2(
                ((rect.x0 + rect.x1) / 2.0) as f32,
                ((rect.y0 + rect.y1) / 2.0) as f32,
            )
        };
        let click = |pos: egui::Pos2| {
            let modifiers = egui::Modifiers::NONE;
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers,
                },
            ]
        };
        let queue = center(rect);
        let mut events = click(queue);
        let mut nodes = Vec::new();
        for _ in 0..2 {
            nodes = accesskit_nodes(root_frame(
                &ctx,
                &state,
                &playlist,
                &mut callbacks,
                &mut thumbs,
                std::mem::take(&mut events),
            ));
        }
        let rows = [
            "Export playlist…",
            "Shaders",
            "Playback profiles…",
            "Settings…",
            "Shortcuts…",
            "About Cerium",
        ];
        let shaders = center(labeled(&nodes, "Shaders").bounds().unwrap());
        for label in rows {
            let row = labeled(&nodes, label);
            let bounds = row.bounds().expect("row bounds");
            assert_eq!(bounds.y1 - bounds.y0, 26.0, "{label} height");
            assert_eq!(bounds.x0, 893.0, "{label} left");
            assert_eq!(bounds.x1, 1203.0, "{label} right");
            assert_eq!(row.role(), egui::Role::MenuItem, "{label} role");
        }
        let mut events = click(shaders);
        let mut submenu = Vec::new();
        for _ in 0..2 {
            submenu = accesskit_nodes(root_frame(
                &ctx,
                &state,
                &playlist,
                &mut callbacks,
                &mut thumbs,
                std::mem::take(&mut events),
            ));
        }
        let fast = labeled(&submenu, "Anime4K · Fast");
        let bounds = fast.bounds().expect("preset bounds");
        assert_eq!(bounds.y1 - bounds.y0, 26.0, "submenu row height");
        let preset = center(bounds);
        events = click(preset);
        for _ in 0..2 {
            root_frame(
                &ctx,
                &state,
                &playlist,
                &mut callbacks,
                &mut thumbs,
                std::mem::take(&mut events),
            );
        }
        assert_eq!(*picked.lock().unwrap(), Some(ShaderPreset::Anime4kFast));
    }

    #[test]
    fn playlist_popup_offers_available_update() {
        use crate::playlist::Playlist;
        use crate::thumbs::Thumbnailer;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        ctx.enable_accesskit();
        let state = video_state();
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("clip.mkv"));
        let mut callbacks = callbacks();
        let clicked = Arc::new(AtomicUsize::new(0));
        let flag = clicked.clone();
        callbacks.on_install_update = Box::new(move || {
            flag.fetch_add(1, Ordering::SeqCst);
        });
        let mut thumbs = Thumbnailer::new();
        let center = |rect: egui::accesskit::Rect| {
            egui::pos2(
                ((rect.x0 + rect.x1) / 2.0) as f32,
                ((rect.y0 + rect.y1) / 2.0) as f32,
            )
        };
        let click = |pos: egui::Pos2| {
            let modifiers = egui::Modifiers::NONE;
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers,
                },
            ]
        };
        let nodes = accesskit_nodes(root_frame_with_update(
            &ctx,
            &state,
            &playlist,
            &mut callbacks,
            &mut thumbs,
            Some("0.4.0"),
            vec![],
        ));
        let queue = center(labeled(&nodes, "Playlist").bounds().unwrap());
        let mut events = click(queue);
        let mut nodes = Vec::new();
        for _ in 0..2 {
            nodes = accesskit_nodes(root_frame_with_update(
                &ctx,
                &state,
                &playlist,
                &mut callbacks,
                &mut thumbs,
                Some("0.4.0"),
                std::mem::take(&mut events),
            ));
        }
        let row = labeled(&nodes, "Update to v0.4.0…");
        assert_eq!(row.role(), egui::Role::MenuItem);
        let bounds = row.bounds().unwrap();
        assert_eq!(bounds.y1 - bounds.y0, 26.0, "update row height");
        let mut events = click(center(bounds));
        for _ in 0..2 {
            root_frame_with_update(
                &ctx,
                &state,
                &playlist,
                &mut callbacks,
                &mut thumbs,
                Some("0.4.0"),
                std::mem::take(&mut events),
            );
        }
        assert_eq!(clicked.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn core_controls_have_accesskit_labels() {
        use crate::playlist::Playlist;
        use crate::state::Phase;
        use crate::thumbs::Thumbnailer;

        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        ctx.enable_accesskit();
        let state = PlaybackState {
            path: Some(PathBuf::from("clip.mkv")),
            phase: Phase::Ready,
            has_video: true,
            duration: 30.0,
            volume: 70.0,
            ..Default::default()
        };
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("clip.mkv"));
        let mut callbacks = callbacks();
        let mut thumbs = Thumbnailer::new();
        let mut media = crate::probe::Media::new();
        let mut backdrop = AudioBackdrop::Blur;
        let output = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    super::root_ui(
                        ui,
                        &state,
                        &playlist,
                        ShaderPreset::Off,
                        1.5,
                        &mut callbacks,
                        None,
                        false,
                        true,
                        true,
                        &[],
                        &mut thumbs,
                        &mut media,
                        false,
                        &mut backdrop,
                        None,
                        super::PlayerLayout::Classic,
                        true,
                    );
                });
        });
        let nodes = accesskit_nodes(output);
        let labels = accesskit_labels(&nodes);
        for expected in [
            "Play",
            "Seek",
            "Volume",
            "Mute",
            "Fullscreen",
            "Playlist",
            "Playback speed",
            "Always on top",
            "Minimize",
            "Maximize",
            "Close",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing {expected}: {labels:?}"
            );
        }
        assert_eq!(labeled(&nodes, "Play").role(), egui::Role::Button);
        assert_eq!(labeled(&nodes, "Always on top").role(), egui::Role::Button);
        assert_eq!(labeled(&nodes, "Seek").role(), egui::Role::Slider);
        assert_eq!(labeled(&nodes, "Seek").numeric_value(), Some(0.0));
        assert_eq!(labeled(&nodes, "Volume").role(), egui::Role::Slider);
        assert_eq!(labeled(&nodes, "Volume").numeric_value(), Some(70.0));
        assert_eq!(labeled(&nodes, "Mute").role(), egui::Role::Button);
        assert_eq!(labeled(&nodes, "Close").role(), egui::Role::Button);
    }

    #[test]
    fn settings_interface_section_exposes_the_audio_backdrop() {
        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        ctx.enable_accesskit();
        let mut settings = crate::settings::Settings::default();
        let mut editor = super::settings::SettingsEditor::default();
        editor.toggle();
        let mut callbacks = callbacks();
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
        let mut run = |events: Vec<egui::Event>| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            super::settings_page(
                                ui,
                                false,
                                &mut callbacks,
                                &mut editor,
                                &mut settings,
                                &PlaybackState::default(),
                                &UpdateState::default(),
                            );
                        });
                },
            )
        };
        let nodes = accesskit_nodes(run(vec![]));
        let rect = labeled(&nodes, "Interface")
            .bounds()
            .expect("Interface has no bounds");
        let pos = egui::pos2(
            ((rect.x0 + rect.x1) / 2.0) as f32,
            ((rect.y0 + rect.y1) / 2.0) as f32,
        );
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let output = run(vec![
            egui::Event::PointerMoved(pos),
            press(true),
            press(false),
        ]);
        let nodes = accesskit_nodes(output);
        assert!(
            nodes
                .iter()
                .any(|node| node.value().is_some_and(|value| value == "Audio backdrop")),
            "missing Audio backdrop"
        );
    }

    #[test]
    fn settings_updates_section_offers_check_and_install() {
        use crate::update::{UpdateInfo, UpdateState, UpdateStatus};

        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        ctx.enable_accesskit();
        let mut settings = crate::settings::Settings::default();
        let mut editor = super::settings::SettingsEditor::default();
        editor.toggle();
        let mut callbacks = callbacks();
        let update = UpdateState {
            status: UpdateStatus::Available {
                version: "0.4.0".to_string(),
            },
            info: Some(UpdateInfo {
                version: "0.4.0".to_string(),
                asset_name: "cerium-0.4.0-x86_64-linux-gnu.tar.gz".to_string(),
                asset_url: "https://example.test/cerium.tar.gz".to_string(),
                checksum_url: "https://example.test/cerium.tar.gz.sha256".to_string(),
                size: Some(1024),
            }),
        };
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
        let mut last_response = None;
        let mut run = |events: Vec<egui::Event>| {
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            last_response = Some(super::settings_page(
                                ui,
                                false,
                                &mut callbacks,
                                &mut editor,
                                &mut settings,
                                &PlaybackState::default(),
                                &update,
                            ));
                        });
                },
            );
            (accesskit_nodes(output), last_response.take().unwrap())
        };
        let click_at = |pos: egui::Pos2| {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            vec![egui::Event::PointerMoved(pos), press(true), press(false)]
        };
        let center = |node: &egui::accesskit::Node| {
            let rect = node.bounds().expect("bounds");
            egui::pos2(
                ((rect.x0 + rect.x1) / 2.0) as f32,
                ((rect.y0 + rect.y1) / 2.0) as f32,
            )
        };
        let (nodes, _) = run(vec![]);
        let nav = center(labeled(&nodes, "Updates"));
        let (nodes, response) = run(click_at(nav));
        assert!(!response.check_update);
        assert!(!response.install_update);
        let texts: Vec<String> = nodes
            .iter()
            .flat_map(|node| [node.label(), node.value()])
            .flatten()
            .map(str::to_string)
            .collect();
        for expected in [
            "Check for updates on startup",
            "Software updates",
            "Cerium 0.4.0 is available.",
            "Check now",
            "Download and install",
        ] {
            assert!(
                texts.iter().any(|text| text == expected),
                "missing {expected}: {texts:?}"
            );
        }
        let check = center(labeled(&nodes, "Check now"));
        let (_, response) = run(click_at(check));
        assert!(response.check_update);
        let install = center(labeled(&nodes, "Download and install"));
        let (_, response) = run(click_at(install));
        assert!(response.install_update);
    }

    #[test]
    fn settings_controls_have_accesskit_labels() {
        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        ctx.enable_accesskit();
        let mut settings = crate::settings::Settings::default();
        let mut editor = super::settings::SettingsEditor::default();
        editor.toggle();
        let mut callbacks = callbacks();
        let mut response = None;
        let output = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    response = Some(super::settings_page(
                        ui,
                        false,
                        &mut callbacks,
                        &mut editor,
                        &mut settings,
                        &PlaybackState::default(),
                        &UpdateState::default(),
                    ));
                });
        });
        assert!(response.is_some());
        let nodes = accesskit_nodes(output);
        let labels = accesskit_labels(&nodes);
        for expected in [
            "Resume where you left off",
            "Autoplay the next item",
            "Interface",
            "Close",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing {expected}: {labels:?}"
            );
        }
        let resume = labeled(&nodes, "Resume where you left off");
        assert_eq!(resume.role(), egui::Role::CheckBox);
        assert_eq!(resume.toggled(), Some(egui::accesskit::Toggled::True));
    }

    #[test]
    fn view_for_state_audio_only() {
        let state = PlaybackState {
            path: Some(PathBuf::from("song.wav")),
            duration: 120.0,
            ..Default::default()
        };
        assert_eq!(view_for_state(&state), View::AudioOnly);
        assert_eq!(accent(), egui::Color32::from_hex("#D9A441").unwrap());
    }

    #[test]
    fn audio_transport_and_queue_stay_accessible_at_minimum_size() {
        use crate::playlist::Playlist;
        use crate::probe::Media;
        use crate::state::TrackInfo;
        use crate::thumbs::Thumbnailer;

        let ctx = egui::Context::default();
        super::theme::install_fonts(&ctx);
        super::theme::apply(&ctx);
        ctx.enable_accesskit();
        let state = PlaybackState {
            path: Some(PathBuf::from("song.flac")),
            phase: Phase::Ready,
            duration: 187.0,
            has_cover: true,
            track_title: "A title long enough to need fitting in the compact layout".into(),
            track_artist: "The Artist".into(),
            track_album: "The Album".into(),
            audio_tracks: vec![TrackInfo {
                id: 1,
                title: String::new(),
                lang: String::new(),
                codec: "flac".into(),
                channels: 2,
                external: false,
                forced: false,
                default: true,
            }],
            ..Default::default()
        };
        let mut playlist = Playlist::new();
        playlist.push(PathBuf::from("song.flac"));
        playlist.push(PathBuf::from("next.mkv"));
        let mut callbacks = callbacks();
        let mut thumbs = Thumbnailer::new();
        let mut media = Media::new();
        let mut backdrop = AudioBackdrop::Blur;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(360.0, 260.0),
            )),
            ..Default::default()
        };
        let output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    super::root_ui(
                        ui,
                        &state,
                        &playlist,
                        ShaderPreset::Off,
                        1.0,
                        &mut callbacks,
                        None,
                        false,
                        false,
                        true,
                        &[],
                        &mut thumbs,
                        &mut media,
                        false,
                        &mut backdrop,
                        None,
                        super::PlayerLayout::Classic,
                        true,
                    );
                });
        });
        let nodes = accesskit_nodes(output);
        let labels = accesskit_labels(&nodes);
        for expected in [
            "Play", "Previous", "Next", "Queue", "Shuffle", "Repeat", "Volume", "Mute",
        ] {
            assert!(
                labels.iter().any(|label| label == expected),
                "missing {expected}: {labels:?}"
            );
        }
        assert!(
            labels.iter().any(|label| label.starts_with("Backdrop:")),
            "missing Backdrop: {labels:?}"
        );

        let now_playing = nodes
            .iter()
            .find(|node| {
                node.value()
                    .is_some_and(|value| value.starts_with("Now playing:"))
            })
            .expect("missing now-playing label");
        assert_eq!(now_playing.role(), egui::Role::Label);
        let spoken = now_playing.value().unwrap();
        assert!(spoken.contains("A title long enough to need fitting in the compact layout"));
        assert!(spoken.contains("The Artist"));
        assert!(spoken.contains("The Album"));

        // The 360 px transport packs eight targets into one row; none may
        // steal another's clicks.
        let bounds = |label: &str| {
            let node = nodes
                .iter()
                .find(|node| {
                    node.label().is_some_and(|value| {
                        value == label || value.starts_with(&format!("{label}:"))
                    })
                })
                .unwrap_or_else(|| panic!("no node for {label}"));
            node.bounds()
                .unwrap_or_else(|| panic!("no bounds for {label}"))
        };
        let overlaps = |a: egui::accesskit::Rect, b: egui::accesskit::Rect| {
            a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
        };
        for (first, second) in [
            ("Shuffle", "Repeat"),
            ("Repeat", "Backdrop"),
            ("Backdrop", "Previous"),
            ("Previous", "Play"),
            ("Play", "Next"),
            ("Next", "Queue"),
            ("Queue", "Mute"),
            ("Mute", "Volume"),
        ] {
            assert!(
                !overlaps(bounds(first), bounds(second)),
                "{first} overlaps {second}"
            );
        }

        // An open compact sheet intentionally hides the transport; only the
        // queue and its close control stay interactive.
        ctx.data_mut(|data| data.insert_temp(super::audio::queue_open_id(), true));
        let output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    super::root_ui(
                        ui,
                        &state,
                        &playlist,
                        ShaderPreset::Off,
                        1.0,
                        &mut callbacks,
                        None,
                        false,
                        false,
                        true,
                        &[],
                        &mut thumbs,
                        &mut media,
                        false,
                        &mut backdrop,
                        None,
                        super::PlayerLayout::Classic,
                        true,
                    );
                });
        });
        let labels = accesskit_labels(&accesskit_nodes(output));
        assert!(labels.iter().any(|label| label == "Close queue"));
        assert!(!labels.iter().any(|label| label == "Play"));
    }

    #[test]
    fn empty_state_lift_keeps_the_mark_below_the_title_bar() {
        // 360px tall with recents used to push the mark off-screen.
        let area = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 360.0));
        let lift = empty_lift(area, true, false);
        assert!(area.center().y - 120.0 - lift >= TITLE_BAR + 22.0 - 0.01);
        assert_eq!(empty_lift(area, false, false), 0.0);
        assert_eq!(empty_lift(area, true, true), 0.0);
        let tall = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 720.0));
        assert_eq!(empty_lift(tall, true, false), 70.0);
    }

    #[test]
    fn error_buttons_wrap_inside_narrow_windows() {
        let buttons = [
            ("Open another file", 136.0),
            ("Replay", 84.0),
            ("Details", 84.0),
            ("Copy details", 112.0),
        ];
        let rows = button_rows(&buttons, 328.0, 8.0);
        assert!(rows.len() > 1);
        for row in &rows {
            let width: f32 = row.iter().map(|(_, w)| w).sum::<f32>() + 8.0 * (row.len() - 1) as f32;
            assert!(width <= 328.0, "row too wide: {width}");
        }
        assert_eq!(button_rows(&buttons, 1000.0, 8.0).len(), 1);
    }

    #[test]
    fn resize_zones_never_have_negative_size() {
        let tiny = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(10.0, 10.0));
        for (_, zone) in resize_zones(tiny) {
            assert!(zone.width() >= 0.0 && zone.height() >= 0.0);
        }
    }

    #[test]
    fn pointer_leaving_does_not_wake_the_chrome() {
        assert!(!event_wakes_chrome(&egui::Event::PointerGone));
        assert!(!event_wakes_chrome(&egui::Event::WindowFocused(true)));
        assert!(event_wakes_chrome(&egui::Event::PointerMoved(egui::pos2(
            1.0, 1.0
        ))));
    }
}
