use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

use egui::{
    pos2, Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Painter, Rect, Shadow,
    Shape, Stroke, TextStyle, Visuals,
};

use crate::settings::{Appearance, Theme};

/// Every colour a theme can change. Kept as plain data so palettes can be
/// contrast-tested in parallel without touching global state.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub theme: Theme,
    pub name: &'static str,
    pub light: bool,
    pub background: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub sunken: Color32,
    pub foreground: Color32,
    pub secondary: Color32,
    pub tertiary: Color32,
    pub hairline: Color32,
    pub hairline_strong: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const PALETTES: [Palette; 14] = [
    Palette {
        theme: Theme::Cerium,
        name: "Cerium",
        light: false,
        background: rgb(10, 11, 12),
        surface: rgb(20, 21, 23),
        raised: rgb(27, 28, 30),
        sunken: rgb(7, 8, 9),
        foreground: rgb(242, 240, 234),
        secondary: rgb(168, 166, 160),
        tertiary: rgb(138, 137, 131),
        hairline: rgb(42, 43, 46),
        hairline_strong: rgb(58, 59, 63),
        accent: rgb(217, 164, 65),
        accent_hover: rgb(228, 180, 92),
        accent_pressed: rgb(196, 145, 50),
        accent_soft: rgb(42, 33, 19),
        danger: rgb(224, 108, 90),
        danger_soft: rgb(43, 23, 20),
    },
    Palette {
        theme: Theme::Gruvbox,
        name: "Gruvbox",
        light: false,
        background: rgb(40, 40, 40),
        surface: rgb(50, 48, 47),
        raised: rgb(60, 56, 54),
        sunken: rgb(29, 32, 33),
        foreground: rgb(235, 219, 178),
        secondary: rgb(189, 174, 147),
        tertiary: rgb(168, 153, 132),
        hairline: rgb(74, 70, 66),
        hairline_strong: rgb(90, 84, 80),
        accent: rgb(250, 189, 47),
        accent_hover: rgb(255, 201, 74),
        accent_pressed: rgb(224, 165, 38),
        accent_soft: rgb(58, 49, 22),
        danger: rgb(255, 123, 107),
        danger_soft: rgb(58, 31, 28),
    },
    Palette {
        theme: Theme::Nord,
        name: "Nord",
        light: false,
        background: rgb(46, 52, 64),
        surface: rgb(59, 66, 82),
        raised: rgb(67, 76, 94),
        sunken: rgb(35, 40, 49),
        foreground: rgb(236, 239, 244),
        secondary: rgb(216, 222, 233),
        tertiary: rgb(170, 180, 196),
        hairline: rgb(67, 76, 94),
        hairline_strong: rgb(76, 86, 106),
        accent: rgb(136, 192, 208),
        accent_hover: rgb(154, 203, 217),
        accent_pressed: rgb(118, 170, 185),
        accent_soft: rgb(44, 62, 72),
        danger: rgb(255, 154, 138),
        danger_soft: rgb(64, 42, 48),
    },
    Palette {
        theme: Theme::CatppuccinMocha,
        name: "Catppuccin Mocha",
        light: false,
        background: rgb(30, 30, 46),
        surface: rgb(49, 50, 68),
        raised: rgb(69, 71, 90),
        sunken: rgb(24, 24, 37),
        foreground: rgb(205, 214, 244),
        secondary: rgb(186, 194, 222),
        tertiary: rgb(166, 173, 200),
        hairline: rgb(69, 71, 90),
        hairline_strong: rgb(88, 91, 112),
        accent: rgb(203, 166, 247),
        accent_hover: rgb(215, 184, 249),
        accent_pressed: rgb(185, 143, 232),
        accent_soft: rgb(56, 46, 74),
        danger: rgb(243, 139, 168),
        danger_soft: rgb(62, 38, 51),
    },
    Palette {
        theme: Theme::TokyoNight,
        name: "Tokyo Night",
        light: false,
        background: rgb(26, 27, 38),
        surface: rgb(36, 40, 59),
        raised: rgb(47, 51, 77),
        sunken: rgb(22, 22, 30),
        foreground: rgb(192, 202, 245),
        secondary: rgb(169, 177, 214),
        tertiary: rgb(148, 157, 196),
        hairline: rgb(47, 51, 77),
        hairline_strong: rgb(62, 68, 99),
        accent: rgb(122, 162, 247),
        accent_hover: rgb(143, 178, 249),
        accent_pressed: rgb(107, 144, 224),
        accent_soft: rgb(39, 48, 74),
        danger: rgb(247, 118, 142),
        danger_soft: rgb(59, 36, 48),
    },
    Palette {
        theme: Theme::Dracula,
        name: "Dracula",
        light: false,
        background: rgb(40, 42, 54),
        surface: rgb(52, 55, 70),
        raised: rgb(66, 70, 87),
        sunken: rgb(33, 34, 44),
        foreground: rgb(248, 248, 242),
        secondary: rgb(191, 191, 191),
        tertiary: rgb(168, 174, 196),
        hairline: rgb(68, 71, 90),
        hairline_strong: rgb(85, 90, 110),
        accent: rgb(189, 147, 249),
        accent_hover: rgb(203, 166, 250),
        accent_pressed: rgb(168, 127, 224),
        accent_soft: rgb(58, 53, 80),
        danger: rgb(255, 122, 122),
        danger_soft: rgb(69, 36, 42),
    },
    Palette {
        theme: Theme::Material,
        name: "Material",
        light: false,
        background: rgb(20, 18, 24),
        surface: rgb(33, 31, 38),
        raised: rgb(43, 41, 48),
        sunken: rgb(15, 13, 19),
        foreground: rgb(230, 224, 233),
        secondary: rgb(202, 196, 208),
        tertiary: rgb(171, 164, 184),
        hairline: rgb(73, 69, 79),
        hairline_strong: rgb(95, 90, 104),
        accent: rgb(208, 188, 255),
        accent_hover: rgb(221, 205, 255),
        accent_pressed: rgb(188, 163, 242),
        accent_soft: rgb(56, 42, 84),
        danger: rgb(255, 180, 171),
        danger_soft: rgb(72, 36, 34),
    },
    Palette {
        theme: Theme::Cerium,
        name: "Cerium Light",
        light: true,
        background: rgb(250, 248, 243),
        surface: rgb(255, 254, 250),
        raised: rgb(242, 239, 231),
        sunken: rgb(238, 235, 227),
        foreground: rgb(32, 30, 26),
        secondary: rgb(92, 89, 80),
        tertiary: rgb(110, 106, 96),
        hairline: rgb(222, 218, 207),
        hairline_strong: rgb(198, 193, 179),
        accent: rgb(146, 102, 12),
        accent_hover: rgb(128, 88, 8),
        accent_pressed: rgb(112, 76, 6),
        accent_soft: rgb(252, 244, 222),
        danger: rgb(176, 52, 36),
        danger_soft: rgb(250, 226, 219),
    },
    Palette {
        theme: Theme::Gruvbox,
        name: "Gruvbox Light",
        light: true,
        background: rgb(251, 241, 199),
        surface: rgb(249, 245, 215),
        raised: rgb(242, 229, 188),
        sunken: rgb(235, 219, 178),
        foreground: rgb(60, 56, 54),
        secondary: rgb(102, 92, 84),
        tertiary: rgb(112, 100, 88),
        hairline: rgb(213, 196, 161),
        hairline_strong: rgb(189, 174, 147),
        accent: rgb(157, 92, 0),
        accent_hover: rgb(140, 80, 0),
        accent_pressed: rgb(120, 66, 0),
        accent_soft: rgb(250, 240, 210),
        danger: rgb(175, 38, 28),
        danger_soft: rgb(242, 210, 196),
    },
    Palette {
        theme: Theme::Nord,
        name: "Nord Light",
        light: true,
        background: rgb(236, 239, 244),
        surface: rgb(255, 255, 255),
        raised: rgb(229, 233, 240),
        sunken: rgb(216, 222, 233),
        foreground: rgb(46, 52, 64),
        secondary: rgb(76, 86, 106),
        tertiary: rgb(94, 105, 126),
        hairline: rgb(203, 211, 224),
        hairline_strong: rgb(170, 180, 196),
        accent: rgb(40, 102, 124),
        accent_hover: rgb(34, 90, 110),
        accent_pressed: rgb(28, 76, 94),
        accent_soft: rgb(208, 228, 236),
        danger: rgb(172, 44, 52),
        danger_soft: rgb(244, 214, 216),
    },
    Palette {
        theme: Theme::CatppuccinMocha,
        name: "Catppuccin Latte",
        light: true,
        background: rgb(239, 241, 245),
        surface: rgb(255, 255, 255),
        raised: rgb(230, 233, 239),
        sunken: rgb(220, 224, 232),
        foreground: rgb(76, 79, 105),
        secondary: rgb(92, 95, 119),
        tertiary: rgb(98, 101, 122),
        hairline: rgb(204, 208, 218),
        hairline_strong: rgb(172, 176, 190),
        accent: rgb(114, 60, 196),
        accent_hover: rgb(100, 48, 176),
        accent_pressed: rgb(86, 40, 154),
        accent_soft: rgb(226, 214, 248),
        danger: rgb(196, 28, 72),
        danger_soft: rgb(248, 214, 226),
    },
    Palette {
        theme: Theme::TokyoNight,
        name: "Tokyo Night Day",
        light: true,
        background: rgb(225, 226, 231),
        surface: rgb(238, 239, 244),
        raised: rgb(214, 216, 226),
        sunken: rgb(200, 203, 216),
        foreground: rgb(52, 59, 88),
        secondary: rgb(80, 88, 122),
        tertiary: rgb(84, 92, 124),
        hairline: rgb(190, 194, 210),
        hairline_strong: rgb(160, 165, 190),
        accent: rgb(52, 92, 196),
        accent_hover: rgb(44, 80, 174),
        accent_pressed: rgb(36, 68, 150),
        accent_soft: rgb(222, 230, 250),
        danger: rgb(180, 32, 62),
        danger_soft: rgb(244, 208, 218),
    },
    Palette {
        theme: Theme::Dracula,
        name: "Alucard",
        light: true,
        background: rgb(255, 251, 235),
        surface: rgb(255, 255, 248),
        raised: rgb(244, 238, 218),
        sunken: rgb(238, 230, 206),
        foreground: rgb(31, 31, 31),
        secondary: rgb(92, 86, 74),
        tertiary: rgb(110, 103, 88),
        hairline: rgb(224, 216, 192),
        hairline_strong: rgb(196, 186, 158),
        accent: rgb(104, 62, 186),
        accent_hover: rgb(90, 50, 166),
        accent_pressed: rgb(76, 40, 144),
        accent_soft: rgb(230, 218, 248),
        danger: rgb(186, 32, 48),
        danger_soft: rgb(248, 218, 220),
    },
    Palette {
        theme: Theme::Material,
        name: "Material Light",
        light: true,
        background: rgb(254, 247, 255),
        surface: rgb(243, 237, 247),
        raised: rgb(236, 230, 240),
        sunken: rgb(228, 220, 234),
        foreground: rgb(29, 25, 43),
        secondary: rgb(73, 69, 79),
        tertiary: rgb(96, 91, 105),
        hairline: rgb(202, 196, 208),
        hairline_strong: rgb(171, 164, 184),
        accent: rgb(103, 80, 164),
        accent_hover: rgb(90, 68, 146),
        accent_pressed: rgb(77, 57, 128),
        accent_soft: rgb(234, 221, 255),
        danger: rgb(186, 26, 26),
        danger_soft: rgb(255, 218, 214),
    },
];

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// The resolved accent colours, packed as RGB. A custom accent is lightened
/// until readable in `set_theme` (an iterative contrast search), so the
/// per-frame getters below only unpack; they must never recompute it.
/// Initialised to the Cerium palette so the getters are correct before the
/// first `set_theme` call.
static ACCENT: AtomicU32 = AtomicU32::new(0xD9_A4_41);
static ACCENT_HOVER: AtomicU32 = AtomicU32::new(0xE4_B4_5C);
static ACCENT_PRESSED: AtomicU32 = AtomicU32::new(0x00C4_9132);
static ACCENT_SOFT: AtomicU32 = AtomicU32::new(0x2A_21_13);

fn pack(color: Color32) -> u32 {
    (color.r() as u32) << 16 | (color.g() as u32) << 8 | color.b() as u32
}

fn unpack(packed: u32) -> Color32 {
    Color32::from_rgb((packed >> 16) as u8, (packed >> 8) as u8, packed as u8)
}

fn active() -> &'static Palette {
    &PALETTES[ACTIVE.load(Ordering::Relaxed).min(PALETTES.len() - 1)]
}

/// Select the palette and optional custom accent; `apply` must follow.
pub fn set_theme(theme: Theme, appearance: Appearance, custom_accent: Option<&str>) {
    let index = PALETTES
        .iter()
        .position(|palette| palette.theme == theme && palette.light == appearance.is_light())
        .unwrap_or(0);
    let palette = &PALETTES[index];
    let (accent, hover, pressed, soft) =
        resolve_accents(palette, custom_accent.and_then(parse_hex));
    ACCENT.store(pack(accent), Ordering::Relaxed);
    ACCENT_HOVER.store(pack(hover), Ordering::Relaxed);
    ACCENT_PRESSED.store(pack(pressed), Ordering::Relaxed);
    ACCENT_SOFT.store(pack(soft), Ordering::Relaxed);
    ACTIVE.store(index, Ordering::Relaxed);
}

pub fn parse_hex(value: &str) -> Option<Color32> {
    Color32::from_hex(value.trim()).ok()
}

pub(crate) fn mix(from: Color32, to: Color32, amount: f32) -> Color32 {
    let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
    Color32::from_rgb(
        blend(from.r(), to.r()),
        blend(from.g(), to.g()),
        blend(from.b(), to.b()),
    )
}

/// A custom accent must stay readable on both the window and raised surfaces.
fn readable_on(palette: &Palette, color: Color32) -> Color32 {
    let mut color = color;
    for _ in 0..=32 {
        if contrast(color, palette.background) >= 4.5 && contrast(color, palette.surface) >= 4.5 {
            break;
        }
        let toward = if palette.light {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        color = mix(color, toward, 0.08);
    }
    color
}

/// Accent, hover, pressed and soft for a palette, deriving all four from a
/// custom accent when one is set. Pure, so it is testable without the
/// global theme state the getters read.
fn resolve_accents(
    palette: &Palette,
    custom: Option<Color32>,
) -> (Color32, Color32, Color32, Color32) {
    match custom {
        Some(color) => {
            let accent = readable_on(palette, color);
            let (hover_toward, pressed_toward) = if palette.light {
                (Color32::BLACK, Color32::WHITE)
            } else {
                (Color32::WHITE, Color32::BLACK)
            };
            (
                accent,
                mix(accent, hover_toward, 0.12),
                mix(accent, pressed_toward, 0.12),
                mix(accent, palette.background, 0.85),
            )
        }
        None => (
            palette.accent,
            palette.accent_hover,
            palette.accent_pressed,
            palette.accent_soft,
        ),
    }
}

/// Window background and default letterbox.
pub fn background() -> Color32 {
    active().background
}

/// Surfaces that sit above the video: menus, tooltips, panels.
pub fn surface() -> Color32 {
    active().surface
}

pub fn raised() -> Color32 {
    active().raised
}

pub fn sunken() -> Color32 {
    active().sunken
}

pub fn foreground() -> Color32 {
    active().foreground
}

pub fn secondary() -> Color32 {
    active().secondary
}

pub fn tertiary() -> Color32 {
    active().tertiary
}

pub fn hairline() -> Color32 {
    active().hairline
}

pub fn hairline_strong() -> Color32 {
    active().hairline_strong
}

/// The only chromatic colour in the interface: state, playhead, focus.
/// Resolved (including custom-accent lightening) in `set_theme`.
pub fn accent() -> Color32 {
    unpack(ACCENT.load(Ordering::Relaxed))
}

pub fn accent_hover() -> Color32 {
    unpack(ACCENT_HOVER.load(Ordering::Relaxed))
}

pub fn accent_pressed() -> Color32 {
    unpack(ACCENT_PRESSED.load(Ordering::Relaxed))
}

pub fn accent_soft() -> Color32 {
    unpack(ACCENT_SOFT.load(Ordering::Relaxed))
}

/// Errors and destructive actions only.
pub fn danger() -> Color32 {
    active().danger
}

pub fn danger_soft() -> Color32 {
    active().danger_soft
}

pub fn is_light() -> bool {
    active().light
}

/// Text/icon colour for chrome painted directly over the picture (no panel
/// behind it). The scrim under it is dark in dark mode and light in light
/// mode, so this follows the palette foreground either way.
pub fn on_video() -> Color32 {
    active().foreground
}

/// Text painted over the picture where the scrim is too weak at that
/// height to carry dark glyphs in light appearance (TV title/meta):
/// always near-white, leanback-style.
pub fn on_scrim() -> Color32 {
    if active().light {
        Color32::from_rgb(245, 247, 250)
    } else {
        active().foreground
    }
}

/// Translucent panel fill for floating chrome (island, glass, macOS,
/// fluent, mini, ambient): surface with alpha so the picture
/// stays present underneath without a backdrop blur egui cannot do.
pub fn panel_alpha(alpha: u8) -> Color32 {
    let c = active().surface;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// Hover wash that works on both appearances (white on dark, black on light).
pub fn hover_wash() -> Color32 {
    if active().light {
        Color32::from_black_alpha(18)
    } else {
        Color32::from_white_alpha(24)
    }
}

/// Hairline over the picture / on translucent panels.
pub fn edge() -> Color32 {
    if active().light {
        Color32::from_black_alpha(44)
    } else {
        Color32::from_white_alpha(40)
    }
}

/// Shadow colour for chrome floating over the picture. Always black (a
/// light panel over video still casts a dark shadow), softer in light
/// appearance where the panel itself is bright. `strength` scales the
/// base alpha: 1.0 for a floating panel, less for a flush band's edge.
pub fn shadow_color(opacity: f32, strength: f32) -> Color32 {
    let base = if is_light() { 64.0 } else { 128.0 };
    let alpha = base * strength.clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0);
    Color32::from_black_alpha(alpha.round() as u8)
}

/// Soft drop shadow under a floating panel, matching its corner radius.
/// egui tessellates a real blurred penumbra (`RectShape::blur_width`), so
/// this is one shape with a smooth falloff — never stack translucent
/// rects to fake it, their edges band visibly over video. Draw before
/// the panel fill; the opaque centre hides under the panel.
pub fn soft_shadow(painter: &Painter, rect: Rect, radius: f32, opacity: f32) {
    if opacity <= 0.01 {
        return;
    }
    let shadow = Shadow {
        offset: [0, 7],
        blur: 28,
        spread: 0,
        color: shadow_color(opacity, 1.0),
    };
    painter.add(shadow.as_shape(rect, radius));
}

/// Vertex-colour gradient strip: the smooth way to feather an edge or
/// glow along one. `stops` are `(position 0..=1, colour)` ordered
/// top-to-bottom when `vertical`, left-to-right otherwise; colours are
/// used as given, so callers apply their own opacity fade. Interpolating
/// premultiplied vertex colours gives a true gradient with no banding,
/// unlike layered translucent rects.
pub fn fade_strip(painter: &Painter, rect: Rect, vertical: bool, stops: &[(f32, Color32)]) {
    if stops.len() < 2 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    painter.add(Shape::mesh(fade_mesh(rect, vertical, stops)));
}

fn fade_mesh(rect: Rect, vertical: bool, stops: &[(f32, Color32)]) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    for &(t, color) in stops {
        let t = t.clamp(0.0, 1.0);
        let (a, b) = if vertical {
            let y = rect.top() + rect.height() * t;
            (pos2(rect.left(), y), pos2(rect.right(), y))
        } else {
            let x = rect.left() + rect.width() * t;
            (pos2(x, rect.top()), pos2(x, rect.bottom()))
        };
        for pos in [a, b] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos,
                uv: egui::epaint::WHITE_UV,
                color,
            });
        }
    }
    for row in 0..stops.len() - 1 {
        let i = (row * 2) as u32;
        mesh.indices
            .extend_from_slice(&[i, i + 1, i + 2, i + 1, i + 3, i + 2]);
    }
    mesh
}

pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_5: f32 = 24.0;
pub const SPACE_6: f32 = 32.0;

pub const RADIUS_SM: u8 = 6;
pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 10;
pub const RADIUS_XL: u8 = 12;

/// The mark keeps the Cerium identity on every theme.
pub const BRAND_PAPER: Color32 = rgb(242, 240, 234);
pub const BRAND_AMBER: Color32 = rgb(217, 164, 65);

/// Seconds. Fast is hover/press feedback; base is a panel or toast.
pub const MOTION_FAST: f32 = 0.1;
pub const MOTION_BASE: f32 = 0.18;

const SANS: &str = "cerium-sans";
const SEMIBOLD: &str = "cerium-semibold";
const DISPLAY: &str = "cerium-display";
const MONO: &str = "cerium-mono";
const PERSIAN: &str = "cerium-persian";
const PERSIAN_SEMIBOLD: &str = "cerium-persian-semibold";

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(DISPLAY.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MONO.into()))
}

const SANS_REGULAR: &[u8] = include_bytes!("../../assets/fonts/InstrumentSans-Regular.otf");
const SANS_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/InstrumentSans-SemiBold.otf");
const PERSIAN_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Vazirmatn-Regular.ttf");
const PERSIAN_SEMIBOLD_BYTES: &[u8] = include_bytes!("../../assets/fonts/Vazirmatn-SemiBold.ttf");
const MONO_REGULAR: &[u8] = include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf");

fn font(bytes: &'static [u8]) -> Arc<FontData> {
    Arc::new(FontData::from_static(bytes))
}

/// Bundled Instrument Sans, Vazirmatn for Persian and IBM Plex Mono. Missing
/// glyphs fall back to egui's bundled Noto/Ubuntu faces.
fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(SANS.into(), font(SANS_REGULAR));
    fonts
        .font_data
        .insert("cerium-sans-semibold".into(), font(SANS_SEMIBOLD));
    fonts
        .font_data
        .insert(PERSIAN.into(), font(PERSIAN_REGULAR));
    fonts
        .font_data
        .insert(PERSIAN_SEMIBOLD.into(), font(PERSIAN_SEMIBOLD_BYTES));
    fonts.font_data.insert(MONO.into(), font(MONO_REGULAR));

    // egui's bundled faces stay as the tail fallback for missing glyphs;
    // every family is built explicitly rather than by index assignment, so
    // a change in egui's defaults cannot panic or silently reorder ours.
    let bundled = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let chain = |head: &[&str]| -> Vec<String> {
        head.iter()
            .map(|name| name.to_string())
            .chain(bundled.iter().cloned())
            .collect()
    };
    fonts
        .families
        .insert(FontFamily::Proportional, chain(&[SANS, PERSIAN]));
    for family in [SEMIBOLD, DISPLAY] {
        fonts.families.insert(
            FontFamily::Name(family.into()),
            chain(&["cerium-sans-semibold", PERSIAN_SEMIBOLD, SANS, PERSIAN]),
        );
    }
    fonts
        .families
        .insert(FontFamily::Name(MONO.into()), chain(&[MONO, SANS, PERSIAN]));
    fonts
        .families
        .insert(FontFamily::Monospace, chain(&[MONO, PERSIAN]));
    fonts
}

/// Called once, before the first frame.
pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = if is_light() {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    visuals.window_fill = surface();
    visuals.panel_fill = background();
    visuals.extreme_bg_color = sunken();
    visuals.override_text_color = Some(foreground());
    visuals.weak_text_color = Some(secondary());
    visuals.selection.bg_fill = accent_soft();
    visuals.selection.stroke = Stroke::new(1.0, accent());
    visuals.window_stroke = Stroke::new(1.0, hairline());
    visuals.menu_corner_radius = egui::CornerRadius::same(RADIUS_LG);
    visuals.popup_shadow = Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if is_light() { 70 } else { 170 }),
    };
    visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.bg_fill = raised();
    visuals.widgets.hovered.weak_bg_fill = raised();
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.active.bg_fill = accent_soft();
    visuals.widgets.active.weak_bg_fill = accent_soft();
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, accent());
    visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;

    ctx.set_theme(if is_light() {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    });
    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = egui::vec2(SPACE_2, SPACE_1 + 2.0);
        style.spacing.menu_margin = Margin::same(MENU_MARGIN);
        style.spacing.button_padding = egui::vec2(SPACE_2, SPACE_1);
        style.interaction.tooltip_delay = 0.35;
        style.text_styles.insert(TextStyle::Body, sans(13.0));
        style.text_styles.insert(TextStyle::Button, sans(12.5));
        style.text_styles.insert(TextStyle::Small, sans(11.0));
        style.text_styles.insert(TextStyle::Heading, semibold(16.0));
        style.text_styles.insert(TextStyle::Monospace, mono(12.0));
    });
}

const MENU_MARGIN: i8 = 6;

fn luminance(color: Color32) -> f32 {
    fn channel(value: u8) -> f32 {
        let value = value as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_palette_is_the_current_cerium_identity() {
        assert_eq!(accent(), Color32::from_hex("#D9A441").unwrap());
        assert_eq!(background(), Color32::from_hex("#0A0B0C").unwrap());
        assert_eq!(foreground(), Color32::from_hex("#F2F0EA").unwrap());
        assert_eq!(surface(), Color32::from_hex("#141517").unwrap());
    }

    #[test]
    fn every_palette_meets_contrast_on_background_and_surface() {
        for palette in PALETTES {
            for (name, color) in [
                ("foreground", palette.foreground),
                ("secondary", palette.secondary),
                ("tertiary", palette.tertiary),
                ("accent", palette.accent),
                ("danger", palette.danger),
            ] {
                assert!(
                    contrast(color, palette.background) >= 4.5,
                    "{} {name} on background is {:.2}",
                    palette.name,
                    contrast(color, palette.background)
                );
                assert!(
                    contrast(color, palette.surface) >= 4.5,
                    "{} {name} on surface is {:.2}",
                    palette.name,
                    contrast(color, palette.surface)
                );
            }
            assert!(contrast(palette.foreground, palette.background) >= 7.0);
            assert!(contrast(palette.foreground, palette.surface) >= 7.0);
            assert!(contrast(palette.accent, palette.accent_soft) >= 4.5);
        }
    }

    #[test]
    fn custom_accent_is_lightened_until_readable() {
        for palette in PALETTES {
            let adjusted = readable_on(&palette, Color32::from_rgb(0, 0, 0));
            assert!(
                contrast(adjusted, palette.background) >= 4.5,
                "{} custom accent on background is {:.2}",
                palette.name,
                contrast(adjusted, palette.background)
            );
            assert!(
                contrast(adjusted, palette.surface) >= 4.5,
                "{} custom accent on surface is {:.2}",
                palette.name,
                contrast(adjusted, palette.surface)
            );
        }
    }

    #[test]
    fn accent_packing_round_trips() {
        for color in [
            Color32::from_rgb(0, 0, 0),
            Color32::from_rgb(255, 255, 255),
            Color32::from_rgb(217, 164, 65),
        ] {
            assert_eq!(unpack(pack(color)), color);
        }
    }

    #[test]
    fn resolved_accents_match_the_palette_without_a_custom_accent() {
        for palette in PALETTES {
            assert_eq!(
                resolve_accents(&palette, None),
                (
                    palette.accent,
                    palette.accent_hover,
                    palette.accent_pressed,
                    palette.accent_soft
                ),
                "{}",
                palette.name
            );
        }
    }

    #[test]
    fn resolved_custom_accent_is_readable_and_derives_its_states() {
        for palette in PALETTES {
            let (accent, hover, pressed, soft) =
                resolve_accents(&palette, Some(Color32::from_rgb(20, 20, 120)));
            assert!(
                contrast(accent, palette.background) >= 4.5,
                "{}",
                palette.name
            );
            assert!(contrast(accent, palette.surface) >= 4.5, "{}", palette.name);
            assert_ne!(hover, accent, "{}", palette.name);
            assert_ne!(pressed, accent, "{}", palette.name);
            assert_ne!(soft, accent, "{}", palette.name);
        }
    }

    #[test]
    fn foreground_on_accent_is_not_used_for_text() {
        assert!(contrast(foreground(), accent()) < 4.5);
        assert!(contrast(background(), accent()) >= 4.5);
    }

    #[test]
    fn every_theme_family_has_dark_and_light_palettes() {
        for theme in Theme::ALL {
            assert!(
                PALETTES.iter().any(|p| p.theme == theme && !p.light),
                "{} dark",
                theme.label()
            );
            assert!(
                PALETTES.iter().any(|p| p.theme == theme && p.light),
                "{} light",
                theme.label()
            );
        }
    }

    #[test]
    fn fade_mesh_spans_the_rect_with_one_quad_per_stop_pair() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), egui::vec2(100.0, 40.0));
        let stops = [
            (0.0, Color32::TRANSPARENT),
            (0.5, Color32::from_black_alpha(60)),
            (1.0, Color32::from_black_alpha(120)),
        ];
        let mesh = fade_mesh(rect, true, &stops);
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.indices.len(), 12);
        assert_eq!(mesh.vertices[0].pos, pos2(10.0, 20.0));
        assert_eq!(mesh.vertices[5].pos, pos2(110.0, 60.0));
        let sideways = fade_mesh(rect, false, &stops);
        assert_eq!(sideways.vertices[0].pos, pos2(10.0, 20.0));
        assert_eq!(sideways.vertices[5].pos, pos2(110.0, 60.0));
    }

    #[test]
    fn shadow_colour_scales_with_opacity_and_strength() {
        assert_eq!(shadow_color(0.0, 1.0).a(), 0);
        assert!(shadow_color(1.0, 1.0).a() > shadow_color(1.0, 0.5).a());
        assert!(shadow_color(1.0, 0.5).a() > shadow_color(0.5, 0.5).a());
    }

    #[test]
    fn persian_uses_vazirmatn_after_the_latin_face() {
        let fonts = font_definitions();
        assert!(fonts.font_data.contains_key(PERSIAN));
        assert!(fonts.font_data.contains_key(PERSIAN_SEMIBOLD));
        let first = |family: FontFamily| fonts.families.get(&family).unwrap()[..2].to_vec();
        assert_eq!(first(FontFamily::Proportional), [SANS, PERSIAN]);
        assert_eq!(
            first(FontFamily::Name(SEMIBOLD.into())),
            ["cerium-sans-semibold", PERSIAN_SEMIBOLD]
        );
        assert_eq!(
            first(FontFamily::Name(DISPLAY.into())),
            ["cerium-sans-semibold", PERSIAN_SEMIBOLD]
        );
        assert_eq!(first(FontFamily::Monospace), [MONO, PERSIAN]);
        assert_eq!(
            fonts.families.get(&FontFamily::Name(MONO.into())).unwrap()[..3],
            [MONO, SANS, PERSIAN]
        );
    }
}
