use std::sync::Arc;

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle,
    Visuals,
};

fn hex(value: &str) -> Color32 {
    Color32::from_hex(value).expect("design token must be a valid hex colour")
}

/// True black so video edges disappear into the window.
pub fn background() -> Color32 {
    hex("#000000")
}

/// Surfaces that sit above the video: menus, tooltips.
pub fn surface() -> Color32 {
    hex("#141416")
}

pub fn raised() -> Color32 {
    hex("#1E1E21")
}

pub fn foreground() -> Color32 {
    hex("#F5F5F7")
}

pub fn secondary() -> Color32 {
    hex("#9A9A9E")
}

pub fn tertiary() -> Color32 {
    hex("#6E6E73")
}

pub fn hairline() -> Color32 {
    hex("#2C2C2E")
}

/// The only chromatic colour in the interface: the played part of the seek bar.
pub fn accent() -> Color32 {
    hex("#0A84FF")
}

/// Errors and destructive actions only.
pub fn danger() -> Color32 {
    hex("#E06C5A")
}

pub fn danger_soft() -> Color32 {
    hex("#2B1714")
}

const SANS: &str = "pakhsh-sans";
const SEMIBOLD: &str = "pakhsh-semibold";
const DISPLAY: &str = "pakhsh-display";
const MONO: &str = "pakhsh-mono";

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

fn read(path: String) -> Option<FontData> {
    std::fs::read(path).ok().map(FontData::from_owned)
}

fn sf(name: &str) -> Option<FontData> {
    let home = std::env::var("HOME").ok()?;
    let base = format!("{home}/.local/share/fonts");
    let path = format!("{base}/{name}");
    read(path)
}

/// Load SF Pro when it is installed, and fall back to egui's bundled fonts
/// otherwise. Called once, before the first frame.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Some(data) = sf("SF-Pro-Text-Regular.otf") {
        fonts.font_data.insert(SANS.into(), Arc::new(data));
    }
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, SANS.into());

    let semibold = sf("SF-Pro-Text-Semibold.otf").and_then(|data| {
        fonts
            .font_data
            .insert("pakhsh-semibold-font".into(), Arc::new(data));
        Some("pakhsh-semibold-font")
    });
    fonts.families.insert(
        FontFamily::Name(SEMIBOLD.into()),
        vec![
            semibold.unwrap_or("Ubuntu-Light").to_string(),
            SANS.to_string(),
        ],
    );

    let display = sf("SF-Pro-Display-Semibold.otf").and_then(|data| {
        fonts
            .font_data
            .insert("pakhsh-display-font".into(), Arc::new(data));
        Some("pakhsh-display-font")
    });
    fonts.families.insert(
        FontFamily::Name(DISPLAY.into()),
        vec![
            display.unwrap_or("Ubuntu-Light").to_string(),
            SANS.to_string(),
        ],
    );

    let mono = sf("SFWindows/SF-Mono-Regular.otf").and_then(|data| {
        fonts
            .font_data
            .insert("pakhsh-mono-font".into(), Arc::new(data));
        Some("pakhsh-mono-font")
    });
    fonts.families.insert(
        FontFamily::Name(MONO.into()),
        vec![mono.unwrap_or("Hack").to_string(), SANS.to_string()],
    );

    // Make egui's own widgets (menus, tooltips) use the same face.
    if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
        family.insert(0, MONO.into());
    }

    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = surface();
    visuals.panel_fill = background();
    visuals.extreme_bg_color = surface();
    visuals.override_text_color = Some(foreground());
    visuals.weak_text_color = Some(secondary());
    visuals.selection.bg_fill = accent();
    visuals.selection.stroke = Stroke::new(1.0, foreground());
    visuals.window_stroke = Stroke::new(1.0, hairline());
    visuals.menu_corner_radius = egui::CornerRadius::same(10);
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
    visuals.widgets.active.bg_fill = raised();
    visuals.widgets.active.weak_bg_fill = raised();
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;

    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.interaction.tooltip_delay = 0.35;
        style.text_styles.insert(TextStyle::Body, sans(13.0));
        style.text_styles.insert(TextStyle::Button, sans(12.5));
        style.text_styles.insert(TextStyle::Small, sans(11.0));
        style.text_styles.insert(TextStyle::Heading, semibold(16.0));
        style.text_styles.insert(TextStyle::Monospace, mono(12.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_has_one_accent() {
        assert_eq!(accent(), Color32::from_hex("#0A84FF").unwrap());
        assert_eq!(background(), Color32::BLACK);
        assert_eq!(foreground(), Color32::from_hex("#F5F5F7").unwrap());
    }
}
