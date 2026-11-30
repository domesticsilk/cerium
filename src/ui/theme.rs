use egui::Color32;

fn hex(value: &str) -> Color32 {
    Color32::from_hex(value).expect("design token must be a valid hex colour")
}

pub fn background() -> Color32 {
    hex("#000000")
}

pub fn card() -> Color32 {
    hex("#0C0C0D")
}

pub fn foreground() -> Color32 {
    hex("#F8FAFC")
}

pub fn muted() -> Color32 {
    hex("#94A3B8")
}

pub fn border() -> Color32 {
    hex("#312E81")
}

pub fn accent() -> Color32 {
    hex("#E11D48")
}

pub fn focus() -> Color32 {
    hex("#FFFFFF")
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = background();
    visuals.panel_fill = background();
    visuals.extreme_bg_color = card();
    visuals.override_text_color = Some(foreground());
    visuals.weak_text_color = Some(muted());
    visuals.selection.bg_fill = accent();
    visuals.selection.stroke.color = focus();
    ctx.set_visuals(visuals);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_match_spec() {
        assert_eq!(accent(), egui::Color32::from_hex("#E11D48").unwrap());
    }
}
