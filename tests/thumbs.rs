use std::time::{Duration, Instant};

use cerium::thumbs::Thumbnailer;

#[test]
fn worker_returns_a_scaled_rgba_frame() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("still.png");
    image::RgbaImage::from_pixel(64, 36, image::Rgba([200, 40, 40, 255]))
        .save(&path)
        .expect("write png");

    let ctx = egui::Context::default();
    let mut thumbs = Thumbnailer::new();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(view) = thumbs.texture(&ctx, &path, 0, 1.0) {
            assert_eq!(view.blurred.size(), [256, 144]);
            assert_eq!(view.sharp.map(|texture| texture.size()), Some([256, 144]));
            return;
        }
        assert!(Instant::now() < deadline, "thumbnail never arrived");
        std::thread::sleep(Duration::from_millis(50));
    }
}
