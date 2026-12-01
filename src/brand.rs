//! The Cerium mark and window identity.
//!
//! The mark is drawn from the construction in `docs/cerium/07-branding.md`
//! rather than loaded as an image, so it stays crisp at every size.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

const ICON: &[u8] = include_bytes!("../assets/cerium-app-icon-256.png");

fn arc_points(center: Pos2, size: f32) -> Vec<Pos2> {
    let radius = size * 88.0 / 256.0;
    let start = 28.0_f32.to_radians();
    let end = 332.0_f32.to_radians();
    let steps = 48;
    (0..=steps)
        .map(|step| {
            let angle = start + (end - start) * step as f32 / steps as f32;
            center + Vec2::new(angle.cos(), angle.sin()) * radius
        })
        .collect()
}

fn tick_center(center: Pos2, size: f32) -> Pos2 {
    center + Vec2::new(size * (206.0 - 128.0) / 256.0, 0.0)
}

/// Draw the open C ring and its amber tick.
pub fn mark(painter: &Painter, center: Pos2, size: f32, arc: Color32, tick: Color32) {
    let stroke = size * 22.0 / 256.0;
    let points = arc_points(center, size);
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        painter.circle_filled(*first, stroke / 2.0, arc);
        painter.circle_filled(*last, stroke / 2.0, arc);
    }
    painter.add(Shape::line(points, Stroke::new(stroke, arc)));
    painter.rect_filled(
        Rect::from_center_size(
            tick_center(center, size),
            Vec2::new(size * 16.0 / 256.0, size * 48.0 / 256.0),
        ),
        size * 8.0 / 256.0,
        tick,
    );
}

/// Window icon from the packaged 256 px app icon.
pub fn window_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(ICON).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_opens_towards_the_right() {
        let center = Pos2::new(100.0, 100.0);
        let points = arc_points(center, 256.0);
        let first = points.first().unwrap();
        let last = points.last().unwrap();
        assert!(first.x > center.x + 60.0, "gap starts below the right");
        assert!(last.x > center.x + 60.0, "gap ends above the right");
        assert!(first.y > center.y, "start is below the centre line");
        assert!(last.y < center.y, "end is above the centre line");
    }

    #[test]
    fn tick_sits_at_the_right_edge() {
        let center = Pos2::new(0.0, 0.0);
        assert!((tick_center(center, 256.0).x - 78.0).abs() < 1e-6);
        assert!((tick_center(center, 128.0).x - 39.0).abs() < 1e-6);
    }
}
