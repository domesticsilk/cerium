//! Default-player changes requested from the UI. The confirmation lives in the
//! interface; this module only touches the desktop entry and `xdg-mime`.

use std::path::PathBuf;
use std::process::Command;

const DESKTOP_FILE: &str = "cerium.desktop";

/// Makes Cerium the default handler for every MIME type in its installed
/// desktop entry. Returns how many types were set.
pub fn set_default_player() -> Result<usize, String> {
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
    let status = Command::new("xdg-mime")
        .arg("default")
        .arg(DESKTOP_FILE)
        .args(&types)
        .status()
        .map_err(|error| format!("xdg-mime could not run: {error}"))?;
    if !status.success() {
        return Err("xdg-mime could not set the default player.".to_string());
    }
    Ok(types.len())
}

fn find_desktop_file() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(data_home));
    } else if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share"));
    }
    let data_dirs = std::env::var_os("XDG_DATA_DIRS")
        .map(|dirs| dirs.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    dirs.extend(
        data_dirs
            .split(':')
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from),
    );
    dirs.into_iter()
        .map(|dir| dir.join("applications").join(DESKTOP_FILE))
        .find(|path| path.is_file())
}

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
}
