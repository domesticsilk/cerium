use egui::Color32;

fn hex(value: &str) -> Color32 {
    Color32::from_hex(value).expect("design token must be a valid hex colour")
}

pub fn background() -> Color32 {
    hex("#0A0A0C")
}

pub fn card() -> Color32 {
    hex("#151518")
}

pub fn raised() -> Color32 {
    hex("#1C1C20")
}

pub fn foreground() -> Color32 {
    hex("#F5F5F7")
}

pub fn muted() -> Color32 {
    hex("#8E8E93")
}

pub fn separator() -> Color32 {
    hex("#2C2C30")
}

pub fn border() -> Color32 {
    hex("#2C2C30")
}

pub fn accent() -> Color32 {
    hex("#0A84FF")
}

pub fn focus() -> Color32 {
    hex("#0A84FF")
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
    visuals.widgets.inactive.bg_fill = raised();
    visuals.widgets.hovered.bg_fill = raised();
    visuals.widgets.active.bg_fill = raised();
    visuals.widgets.inactive.bg_stroke.color = separator();
    visuals.widgets.hovered.bg_stroke.color = separator();
    ctx.set_visuals(visuals);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_match_spec() {
        assert_eq!(accent(), Color32::from_hex("#0A84FF").unwrap());
        assert_eq!(background(), Color32::from_hex("#0A0A0C").unwrap());
        assert_eq!(separator(), Color32::from_hex("#2C2C30").unwrap());
    }
}
