//! Default-player changes requested from the UI. The confirmation lives in the
//! interface; this module only touches the desktop entry and `xdg-mime`.

#[cfg(any(not(windows), test))]
use std::path::PathBuf;
use std::process::Command;

#[cfg(not(windows))]
const DESKTOP_FILE: &str = "cerium.desktop";

/// Makes Cerium the default handler for every MIME type in its installed
/// desktop entry. Returns how many types were set. Windows does not let an
/// app claim associations silently, so there it opens Default Apps in
/// Settings (the installer registers Cerium there) and returns 0.
pub fn set_default_player() -> Result<usize, String> {
    #[cfg(windows)]
    {
        Command::new("explorer")
            .arg("ms-settings:defaultapps")
            .spawn()
            .map_err(|error| format!("Windows Settings could not open: {error}"))?;
        Ok(0)
    }
    #[cfg(not(windows))]
    {
        set_default_player_xdg()
    }
}

#[cfg(not(windows))]
fn set_default_player_xdg() -> Result<usize, String> {
    let desktop = find_desktop_file().ok_or_else(|| {
        "Cerium's desktop entry is not installed; install it before setting the default player."
            .to_string()
    })?;
    let text = std::fs::read_to_string(&desktop)
        .map_err(|error| format!("Cerium's desktop entry could not be read: {error}"))?;
    let types = mime_types(&text);
    if types.is_empty() {
        return Err("Cerium's desktop entry lists no file types.".to_string());
    }
    let output = Command::new("xdg-mime")
        .arg("default")
        .arg(DESKTOP_FILE)
        .args(&types)
        .output()
        .map_err(|error| format!("xdg-mime could not run: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();
        return Err(if stderr.is_empty() {
            "xdg-mime could not set the default player.".to_string()
        } else {
            format!("xdg-mime could not set the default player: {stderr}")
        });
    }
    Ok(types.len())
}

#[cfg(not(windows))]
fn find_desktop_file() -> Option<PathBuf> {
    data_dirs(
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
        std::env::var_os("XDG_DATA_DIRS").map(|dirs| dirs.to_string_lossy().into_owned()),
    )
    .into_iter()
    .map(|dir| dir.join("applications").join(DESKTOP_FILE))
    .find(|path| path.is_file())
}

/// XDG base directories: relative or empty values are invalid per the spec
/// and ignored, falling back to the defaults.
#[cfg(any(not(windows), test))]
fn data_dirs(
    data_home: Option<PathBuf>,
    home: Option<PathBuf>,
    data_dirs: Option<String>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match data_home.filter(|dir| dir.is_absolute()) {
        Some(dir) => dirs.push(dir),
        None => {
            if let Some(home) = home.filter(|dir| dir.is_absolute()) {
                dirs.push(home.join(".local/share"));
            }
        }
    }
    let data_dirs = data_dirs.unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    dirs.extend(
        data_dirs
            .split(':')
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute()),
    );
    dirs
}

#[cfg(any(not(windows), test))]
fn mime_types(text: &str) -> Vec<String> {
    let mut types = Vec::new();
    for line in text.lines() {
        let Some(value) = line.strip_prefix("MimeType=") else {
            continue;
        };
        for entry in value.split(';') {
            let entry = entry.trim();
            if entry.contains('/') && !entry.chars().any(char::is_whitespace) {
                types.push(entry.to_string());
            }
        }
    }
    types
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_types_come_from_the_desktop_entry() {
        let text = "[Desktop Entry]\nName=Cerium\nMimeType=video/mp4;audio/flac;; bad value;\n";
        assert_eq!(mime_types(text), vec!["video/mp4", "audio/flac"]);
        assert!(mime_types("[Desktop Entry]\nName=Cerium\n").is_empty());
    }

    #[test]
    fn relative_xdg_values_are_ignored() {
        let dirs = data_dirs(
            Some(PathBuf::from("relative/share")),
            Some(PathBuf::from("/home/user")),
            Some("also/relative:/usr/share::".to_string()),
        );
        assert_eq!(
            dirs,
            vec![
                PathBuf::from("/home/user/.local/share"),
                PathBuf::from("/usr/share")
            ]
        );
        let dirs = data_dirs(
            Some(PathBuf::from("")),
            Some(PathBuf::from("")),
            Some(String::new()),
        );
        assert!(dirs.is_empty());
        let dirs = data_dirs(Some(PathBuf::from("/data")), None, None);
        assert_eq!(
            dirs,
            vec![
                PathBuf::from("/data"),
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share")
            ]
        );
    }
}
