use std::path::{Path, PathBuf};

use crate::settings::ScreenshotFormat;

/// `$XDG_PICTURES_DIR/Cerium`, falling back to `~/Pictures/Cerium`.
#[cfg(unix)]
pub fn default_directory() -> PathBuf {
    pictures_directory().join("Cerium")
}

#[cfg(unix)]
fn pictures_directory() -> PathBuf {
    std::env::var_os("XDG_PICTURES_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(user_dirs_pictures)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Pictures")))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// `XDG_PICTURES_DIR` from `user-dirs.dirs`, where desktops record it when
/// the environment variable is not exported (localized folder names).
#[cfg(unix)]
fn user_dirs_pictures() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    let text = std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
    parse_user_dirs_pictures(&text, std::env::var_os("HOME").as_deref())
}

#[cfg(unix)]
fn parse_user_dirs_pictures(text: &str, home: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some(value) = line.strip_prefix("XDG_PICTURES_DIR=") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        let path = if let Some(rest) = value.strip_prefix("$HOME") {
            let home = home?;
            // Only a whole `$HOME` component expands, not `$HOMEBREW/...`.
            if !rest.is_empty() && !rest.starts_with('/') {
                continue;
            }
            PathBuf::from(home).join(rest.trim_start_matches('/'))
        } else {
            PathBuf::from(value)
        };
        if path.is_absolute() {
            return Some(path);
        }
    }
    None
}

/// The relocated Pictures known folder (OneDrive can move it), falling
/// back to `%USERPROFILE%\Pictures`, then `Cerium` inside it.
#[cfg(windows)]
pub fn default_directory() -> PathBuf {
    known_pictures_directory()
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Pictures"))
        })
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Cerium")
}

#[cfg(windows)]
fn known_pictures_directory() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};

    let mut raw: *mut u16 = std::ptr::null_mut();
    // SAFETY: SHGetKnownFolderPath writes a CoTaskMem-allocated UTF-16
    // string to `raw` on success; it is freed below on every path.
    let result =
        unsafe { SHGetKnownFolderPath(&FOLDERID_Pictures, 0, std::ptr::null_mut(), &mut raw) };
    if result < 0 || raw.is_null() {
        return None;
    }
    let mut len = 0;
    // SAFETY: `raw` is NUL-terminated by the API.
    while unsafe { *raw.add(len) } != 0 {
        len += 1;
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(unsafe {
        std::slice::from_raw_parts(raw, len)
    }));
    // SAFETY: `raw` came from CoTaskMem and is freed exactly once.
    unsafe { CoTaskMemFree(raw.cast()) };
    path.is_absolute().then_some(path)
}

/// `{stem} {hh-mm-ss}.{ext}` in `directory`, never overwriting an earlier
/// shot. The returned path is reserved with an empty file, so two captures
/// in the same second (or two instances) cannot pick the same name; mpv's
/// `screenshot-to-file` overwrites the placeholder. Callers should remove
/// the placeholder when the capture fails.
pub fn target(
    media: &Path,
    position: f64,
    directory: &Path,
    format: ScreenshotFormat,
) -> Result<PathBuf, String> {
    if !position.is_finite() {
        return Err("Screenshot position is not available yet.".to_string());
    }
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
    let mut copy = 1;
    loop {
        let name = if copy == 1 {
            format!("{stem} {time}.{extension}")
        } else {
            format!("{stem} {time} ({copy}).{extension}")
        };
        let target = directory.join(name);
        // `create_new` also sees dangling symlinks, unlike `exists()`.
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(_) => return Ok(target),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => copy += 1,
            Err(error) => {
                return Err(format!("Could not create {}: {error}", target.display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_names_use_the_chosen_format_and_do_not_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let media = Path::new("/media/clip.mkv");

        let first = target(media, 65.0, dir.path(), ScreenshotFormat::Png).unwrap();
        assert_eq!(first.file_name().unwrap(), "clip 00-01-05.png");
        // The name is reserved even before any bytes are written.
        let second = target(media, 65.0, dir.path(), ScreenshotFormat::Png).unwrap();
        assert_eq!(second.file_name().unwrap(), "clip 00-01-05 (2).png");

        let webp = target(media, 65.0, dir.path(), ScreenshotFormat::Webp).unwrap();
        assert_eq!(webp.file_name().unwrap(), "clip 00-01-05.webp");
    }

    #[test]
    fn screenshot_target_rejects_non_finite_positions() {
        let dir = tempfile::tempdir().unwrap();
        let media = Path::new("/media/clip.mkv");
        assert!(target(media, f64::INFINITY, dir.path(), ScreenshotFormat::Png).is_err());
        assert!(target(media, f64::NAN, dir.path(), ScreenshotFormat::Png).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn screenshot_target_skips_dangling_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(
            dir.path().join("gone.png"),
            dir.path().join("clip 00-01-05.png"),
        )
        .unwrap();
        let media = Path::new("/media/clip.mkv");
        let target = target(media, 65.0, dir.path(), ScreenshotFormat::Png).unwrap();
        assert_eq!(target.file_name().unwrap(), "clip 00-01-05 (2).png");
    }

    #[cfg(unix)]
    #[test]
    fn user_dirs_pictures_expands_home_and_ignores_relative() {
        let home = std::ffi::OsStr::new("/home/tester");
        let text = "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n\
                    XDG_PICTURES_DIR=\"$HOME/تصاویر\"\n";
        assert_eq!(
            parse_user_dirs_pictures(text, Some(home)),
            Some(PathBuf::from("/home/tester/تصاویر"))
        );
        assert_eq!(
            parse_user_dirs_pictures("XDG_PICTURES_DIR=\"Pictures\"\n", Some(home)),
            None
        );
        assert_eq!(
            parse_user_dirs_pictures("XDG_PICTURES_DIR=\"$HOMEBREW/Pictures\"\n", Some(home)),
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn default_directory_is_under_the_profile_pictures() {
        let dir = default_directory();
        assert!(dir.ends_with(Path::new("Pictures").join("Cerium")));
    }
}
