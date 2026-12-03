use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::schema::{unknown_keys, Settings, SCHEMA_VERSION, SETTINGS_MAX_BYTES};

#[cfg(unix)]
pub fn config_home() -> PathBuf {
    xdg_base("XDG_CONFIG_HOME", ".config")
}

#[cfg(windows)]
pub fn config_home() -> PathBuf {
    windows_base("APPDATA", "AppData/Roaming")
}

#[cfg(unix)]
pub fn state_home() -> PathBuf {
    xdg_base("XDG_STATE_HOME", ".local/state")
}

#[cfg(windows)]
pub fn state_home() -> PathBuf {
    windows_base("LOCALAPPDATA", "AppData/Local")
}

pub fn settings_path() -> PathBuf {
    config_home().join("cerium").join("settings.toml")
}

pub fn session_path() -> PathBuf {
    state_home().join("cerium").join("session.toml")
}

#[cfg(unix)]
fn xdg_base(variable: &str, fallback: &str) -> PathBuf {
    if let Some(value) = std::env::var_os(variable) {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            return path;
        }
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(fallback)
}

#[cfg(windows)]
fn windows_base(variable: &str, fallback: &str) -> PathBuf {
    if let Some(value) = std::env::var_os(variable) {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            return path;
        }
    }
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(fallback)
}

#[derive(Debug)]
pub struct LoadOutcome {
    pub settings: Settings,
    pub warnings: Vec<String>,
    /// True when the file existed but could not be used; defaults are in effect.
    pub failed: bool,
}

pub fn load_settings(path: &Path) -> LoadOutcome {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return LoadOutcome {
                settings: Settings::default(),
                warnings: Vec::new(),
                failed: false,
            };
        }
        Err(error) => {
            return failed(format!("could not read {}: {error}", path.display()));
        }
    };
    if text.len() > SETTINGS_MAX_BYTES {
        return failed("settings file is larger than 1 MiB".to_string());
    }
    let mut value: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => return failed(format!("invalid TOML: {error}")),
    };
    let version = value
        .get("schema_version")
        .and_then(toml::Value::as_integer)
        .unwrap_or(0);
    if version > SCHEMA_VERSION as i64 {
        return failed(format!(
            "settings version {version} is newer than supported version {SCHEMA_VERSION}"
        ));
    }
    let mut warnings = unknown_keys(&value);
    if version < SCHEMA_VERSION as i64 {
        if let Some(table) = value.as_table_mut() {
            table.insert(
                "schema_version".to_string(),
                toml::Value::Integer(SCHEMA_VERSION as i64),
            );
        }
    }
    let mut settings: Settings = match value.try_into() {
        Ok(settings) => settings,
        // shortcut: a wrong type or unknown enum value fails the whole file;
        // per-key fallback needs a field-wise loader (upgrade with the settings UI).
        Err(error) => return failed(format!("invalid settings: {error}")),
    };
    warnings.append(&mut settings.clamp());
    settings.schema_version = SCHEMA_VERSION;
    LoadOutcome {
        settings,
        warnings,
        failed: false,
    }
}

fn failed(warning: String) -> LoadOutcome {
    LoadOutcome {
        settings: Settings::default(),
        warnings: vec![warning],
        failed: true,
    }
}

pub fn save_settings(path: &Path, settings: &Settings) -> io::Result<()> {
    let mut settings = settings.clone();
    settings.schema_version = SCHEMA_VERSION;
    if settings.subtitles.font.trim().is_empty() {
        settings.subtitles.font = "sans-serif".to_string();
    }
    let text = toml::to_string_pretty(&settings).map_err(io::Error::other)?;
    write_atomic(path, text.as_bytes())
}

/// Write `contents` through a private temp file, keep the previous file as
/// `.bak`, then rename into place.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory")
    })?;
    fs::create_dir_all(parent)?;
    restrict_directory(parent)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("state");
    let temp = parent.join(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = create_private(&temp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        if path.exists() {
            // Best effort: the atomic rename below is what protects the file.
            let _ = fs::copy(path, backup_path(path));
        }
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("bak")
}

#[cfg(unix)]
fn create_private(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn create_private(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
}

#[cfg(unix)]
fn restrict_directory(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn restrict_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn round_trip_preserves_typed_settings() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut settings = Settings::default();
        settings.audio.volume = 42.0;
        settings.audio.mute = true;
        settings.video.hwdec = super::super::schema::Hwdec::Vaapi;
        settings.playback.resume = false;
        save_settings(&path, &settings).unwrap();

        let loaded = load_settings(&path);
        assert!(!loaded.failed);
        assert!(loaded.warnings.is_empty());
        assert_eq!(loaded.settings, settings);
    }

    #[test]
    fn empty_font_is_saved_as_the_default() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let mut settings = Settings::default();
        settings.subtitles.font.clear();
        save_settings(&path, &settings).unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("font = \"sans-serif\""), "{text}");
    }

    #[test]
    fn corrupt_toml_falls_back_to_defaults_and_keeps_the_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "not toml [[[").unwrap();

        let loaded = load_settings(&path);
        assert!(loaded.failed);
        assert!(!loaded.warnings.is_empty());
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(fs::read_to_string(&path).unwrap(), "not toml [[[");
    }

    #[test]
    fn unknown_keys_load_the_rest_and_are_reported() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(
            &path,
            "schema_version = 1\n[playback]\nresume = false\nmystery = 3\n",
        )
        .unwrap();

        let loaded = load_settings(&path);
        assert!(!loaded.failed);
        assert!(!loaded.settings.playback.resume);
        assert!(loaded
            .warnings
            .iter()
            .any(|warning| warning.contains("playback.mystery")));
    }

    #[test]
    fn out_of_range_values_are_clamped_with_a_warning() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(
            &path,
            "schema_version = 1\n[audio]\nvolume = 400.0\n[history]\nrecent_limit = 900\n",
        )
        .unwrap();

        let loaded = load_settings(&path);
        assert_eq!(loaded.settings.audio.volume, 100.0);
        assert_eq!(loaded.settings.history.recent_limit, 50);
        assert_eq!(loaded.warnings.len(), 2);
    }

    #[test]
    fn version_zero_is_migrated_to_the_current_schema() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "[playback]\nresume = false\n").unwrap();

        let loaded = load_settings(&path);
        assert!(!loaded.failed);
        assert_eq!(loaded.settings.schema_version, SCHEMA_VERSION);
        assert!(!loaded.settings.playback.resume);
    }

    #[test]
    fn newer_schema_versions_fall_back_to_defaults() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "schema_version = 99\n").unwrap();

        let loaded = load_settings(&path);
        assert!(loaded.failed);
        assert_eq!(loaded.settings, Settings::default());
    }

    #[test]
    fn atomic_write_keeps_a_backup_and_private_mode() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.toml");
        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(fs::read_to_string(backup_path(&path)).unwrap(), "first");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            let dir_mode = fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700);
        }
    }

    #[cfg(unix)]
    #[test]
    fn xdg_paths_are_used_when_absolute() {
        let previous = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", "/tmp/cerium-config");
        assert_eq!(config_home(), PathBuf::from("/tmp/cerium-config"));
        match previous {
            Some(value) => std::env::set_var("XDG_CONFIG_HOME", value),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_live_under_the_profile() {
        let settings = settings_path();
        assert!(settings.ends_with(Path::new("cerium").join("settings.toml")));
        assert!(settings.is_absolute(), "{}", settings.display());

        let session = session_path();
        assert!(session.ends_with(Path::new("cerium").join("session.toml")));
        assert!(session.is_absolute(), "{}", session.display());
    }
}
