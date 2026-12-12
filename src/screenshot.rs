use std::path::{Path, PathBuf};

use crate::settings::ScreenshotFormat;

/// `$XDG_PICTURES_DIR/Cerium`, falling back to `~/Pictures/Cerium`.
#[cfg(unix)]
pub fn default_directory() -> PathBuf {
    std::env::var_os("XDG_PICTURES_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Pictures")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Cerium")
}

/// `%USERPROFILE%\Pictures\Cerium`.
#[cfg(windows)]
pub fn default_directory() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|home| PathBuf::from(home).join("Pictures"))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Cerium")
}

/// `{stem} {hh-mm-ss}.{ext}` in `directory`, never overwriting an earlier shot.
pub fn target(
    media: &Path,
    position: f64,
    directory: &Path,
    format: ScreenshotFormat,
) -> Result<PathBuf, String> {
    let stem = media
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("cerium");
    let total = position.max(0.0) as u64;
    let time = format!(
        "{:02}-{:02}-{:02}",
        total / 3600,
        (total % 3600) / 60,
        total % 60
    );
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let extension = format.extension();
    let mut target = directory.join(format!("{stem} {time}.{extension}"));
    let mut copy = 2;
    while target.exists() {
        target = directory.join(format!("{stem} {time} ({copy}).{extension}"));
        copy += 1;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_names_use_the_chosen_format_and_do_not_overwrite() {
        let dir = std::env::temp_dir().join(format!("cerium-shot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let media = Path::new("/media/clip.mkv");

        let first = target(media, 65.0, &dir, ScreenshotFormat::Png).unwrap();
        assert_eq!(first.file_name().unwrap(), "clip 00-01-05.png");
        std::fs::write(&first, b"png").unwrap();

        let second = target(media, 65.0, &dir, ScreenshotFormat::Png).unwrap();
        assert_eq!(second.file_name().unwrap(), "clip 00-01-05 (2).png");

        let webp = target(media, 65.0, &dir, ScreenshotFormat::Webp).unwrap();
        assert_eq!(webp.file_name().unwrap(), "clip 00-01-05.webp");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn default_directory_is_under_the_profile_pictures() {
        let dir = default_directory();
        assert!(dir.ends_with(Path::new("Pictures").join("Cerium")));
    }
}
