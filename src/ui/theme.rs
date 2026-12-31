use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle,
    Visuals,
};

use crate::settings::Theme;

/// Every colour a theme can change. Kept as plain data so palettes can be
/// contrast-tested in parallel without touching global state.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub theme: Theme,
    pub name: &'static str,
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

pub const PALETTES: [Palette; 6] = [
    Palette {
        theme: Theme::Cerium,
        name: "Cerium",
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
pub fn set_theme(theme: Theme, custom_accent: Option<&str>) {
    let index = PALETTES
        .iter()
        .position(|palette| palette.theme == theme)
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
        color = mix(color, Color32::WHITE, 0.08);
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
            (
                accent,
                mix(accent, Color32::WHITE, 0.12),
                mix(accent, Color32::BLACK, 0.12),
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
    let mut visuals = Visuals::dark();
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
        color: Color32::from_black_alpha(170),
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

    ctx.set_theme(egui::ThemePreference::Dark);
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
