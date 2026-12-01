use std::sync::Arc;

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle,
    Visuals,
};

fn hex(value: &str) -> Color32 {
    Color32::from_hex(value).expect("design token must be a valid hex colour")
}

/// Window background and default letterbox.
pub fn background() -> Color32 {
    hex("#0A0B0C")
}

/// Surfaces that sit above the video: menus, tooltips, panels.
pub fn surface() -> Color32 {
    hex("#141517")
}

pub fn raised() -> Color32 {
    hex("#1B1C1E")
}

pub fn sunken() -> Color32 {
    hex("#070809")
}

pub fn foreground() -> Color32 {
    hex("#F2F0EA")
}

pub fn secondary() -> Color32 {
    hex("#A8A6A0")
}

pub fn tertiary() -> Color32 {
    hex("#8A8983")
}

pub fn hairline() -> Color32 {
    hex("#2A2B2E")
}

pub fn hairline_strong() -> Color32 {
    hex("#3A3B3F")
}

/// The only chromatic colour in the interface: state, playhead, focus.
pub fn accent() -> Color32 {
    hex("#D9A441")
}

pub fn accent_hover() -> Color32 {
    hex("#E4B45C")
}

pub fn accent_pressed() -> Color32 {
    hex("#C49132")
}

pub fn accent_soft() -> Color32 {
    hex("#2A2113")
}

/// Errors and destructive actions only.
pub fn danger() -> Color32 {
    hex("#E06C5A")
}

pub fn danger_soft() -> Color32 {
    hex("#2B1714")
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

/// Seconds. Fast is hover/press feedback; base is a panel or toast.
pub const MOTION_FAST: f32 = 0.1;
pub const MOTION_BASE: f32 = 0.18;

const SANS: &str = "cerium-sans";
const SEMIBOLD: &str = "cerium-semibold";
const DISPLAY: &str = "cerium-display";
const MONO: &str = "cerium-mono";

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
const MONO_REGULAR: &[u8] = include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf");

fn font(bytes: &'static [u8]) -> Arc<FontData> {
    Arc::new(FontData::from_static(bytes))
}

/// Bundled Instrument Sans and IBM Plex Mono. Called once, before the first
/// frame. Missing glyphs fall back to egui's bundled Noto/Ubuntu faces.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(SANS.into(), font(SANS_REGULAR));
    fonts
        .font_data
        .insert("cerium-sans-semibold".into(), font(SANS_SEMIBOLD));
    fonts.font_data.insert(MONO.into(), font(MONO_REGULAR));

    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, SANS.into());

    let fallback: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for family in [SEMIBOLD, DISPLAY] {
        fonts
            .families
            .insert(FontFamily::Name(family.into()), fallback.clone());
    }
    if let Some(family) = fonts.families.get_mut(&FontFamily::Name(SEMIBOLD.into())) {
        family[0] = "cerium-sans-semibold".to_string();
    }
    if let Some(family) = fonts.families.get_mut(&FontFamily::Name(DISPLAY.into())) {
        family[0] = "cerium-sans-semibold".to_string();
    }
    let mut mono = fallback;
    mono.insert(0, MONO.to_string());
    fonts.families.insert(FontFamily::Name(MONO.into()), mono);
    if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
        family.insert(0, MONO.into());
    }

    ctx.set_fonts(fonts);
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
    fn palette_has_one_accent() {
        assert_eq!(accent(), Color32::from_hex("#D9A441").unwrap());
        assert_eq!(background(), Color32::from_hex("#0A0B0C").unwrap());
        assert_eq!(foreground(), Color32::from_hex("#F2F0EA").unwrap());
    }

    #[test]
    fn text_meets_contrast_on_background() {
        assert!(contrast(foreground(), background()) >= 7.0);
        assert!(contrast(secondary(), background()) >= 4.5);
        assert!(contrast(tertiary(), background()) >= 4.5);
        assert!(contrast(accent(), background()) >= 4.5);
        assert!(contrast(danger(), background()) >= 4.5);
    }

    #[test]
    fn text_meets_contrast_on_surface() {
        assert!(contrast(foreground(), surface()) >= 7.0);
        assert!(contrast(secondary(), surface()) >= 4.5);
        assert!(contrast(tertiary(), surface()) >= 4.5);
        assert!(contrast(accent(), surface()) >= 4.5);
    }

    #[test]
    fn foreground_on_accent_is_not_used_for_text() {
        assert!(contrast(foreground(), accent()) < 4.5);
        assert!(contrast(background(), accent()) >= 4.5);
    }
}
