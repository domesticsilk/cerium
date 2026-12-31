use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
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
    let text = match read_capped(path) {
        Ok(Some(text)) => text,
        Ok(None) => {
            return LoadOutcome {
                settings: Settings::default(),
                warnings: Vec::new(),
                failed: false,
            };
        }
        Err(reason) => return failed_preserving(path, reason),
    };
    let mut value: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => return failed_preserving(path, format!("invalid TOML: {error}")),
    };
    if !value.is_table() {
        return failed_preserving(path, "settings file is not a TOML table".to_string());
    }
    let version = match value.get("schema_version") {
        None => 0,
        Some(raw) => match raw.as_integer() {
            Some(version) => version,
            None => return failed_preserving(path, "schema_version is not an integer".to_string()),
        },
    };
    if version < 0 {
        return failed_preserving(path, format!("schema_version {version} is invalid"));
    }
    if version > SCHEMA_VERSION as i64 {
        return failed_preserving(
            path,
            format!("settings version {version} is newer than supported version {SCHEMA_VERSION}"),
        );
    }
    let mut warnings: Vec<String> = unknown_keys(&value)
        .into_iter()
        .map(|key| format!("unknown setting {key} was ignored"))
        .collect();
    warnings.append(&mut enum_warnings(&value));
    if version < SCHEMA_VERSION as i64 {
        if let Some(table) = value.as_table_mut() {
            table.insert(
                "schema_version".to_string(),
                toml::Value::Integer(SCHEMA_VERSION as i64),
            );
        }
    }
    // Recover section by section: one bad value costs its own section, not
    // the whole file.
    let mut settings = Settings {
        schema_version: SCHEMA_VERSION,
        playback: section(&value, "playback", &mut warnings),
        video: section(&value, "video", &mut warnings),
        audio: section(&value, "audio", &mut warnings),
        subtitles: section(&value, "subtitles", &mut warnings),
        window: section(&value, "window", &mut warnings),
        playlist: section(&value, "playlist", &mut warnings),
        history: section(&value, "history", &mut warnings),
        screenshots: section(&value, "screenshots", &mut warnings),
        interface: section(&value, "interface", &mut warnings),
        shortcuts: section(&value, "shortcuts", &mut warnings),
        updates: section(&value, "updates", &mut warnings),
        profiles: profile_list(&value, "profiles", &mut warnings),
        subtitle_profiles: profile_list(&value, "subtitle_profiles", &mut warnings),
    };
    warnings.append(&mut settings.clamp());
    settings.schema_version = SCHEMA_VERSION;
    LoadOutcome {
        settings,
        warnings,
        failed: false,
    }
}

fn read_capped(path: &Path) -> Result<Option<String>, String> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    let mut bytes = Vec::new();
    std::io::Read::by_ref(&mut file)
        .take(SETTINGS_MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() > SETTINGS_MAX_BYTES {
        return Err("settings file is larger than 1 MiB".to_string());
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "settings file is not valid UTF-8".to_string())
}

fn section<T>(value: &toml::Value, key: &str, warnings: &mut Vec<String>) -> T
where
    T: Default + serde::de::DeserializeOwned,
{
    let Some(raw) = value.get(key) else {
        return T::default();
    };
    match raw.clone().try_into() {
        Ok(section) => section,
        Err(error) => {
            warnings.push(format!(
                "invalid [{key}] settings ({error}); using defaults for that section"
            ));
            T::default()
        }
    }
}

fn profile_list<T>(value: &toml::Value, key: &str, warnings: &mut Vec<String>) -> Vec<T>
where
    T: serde::de::DeserializeOwned,
{
    let Some(raw) = value.get(key) else {
        return Vec::new();
    };
    let Some(entries) = raw.as_array() else {
        warnings.push(format!("invalid {key} ({key} is not a list); ignoring it"));
        return Vec::new();
    };
    let mut kept = Vec::new();
    for entry in entries {
        match entry.clone().try_into() {
            Ok(profile) => kept.push(profile),
            Err(error) => {
                warnings.push(format!("invalid entry in {key} ({error}); it was dropped"))
            }
        }
    }
    kept
}

/// The lenient enum deserializers fall back silently; name the bad value so
/// a typo does not quietly reset the theme, frame rate or backdrop.
fn enum_warnings(value: &toml::Value) -> Vec<String> {
    let mut warnings = Vec::new();
    let Some(interface) = value.get("interface").and_then(toml::Value::as_table) else {
        return warnings;
    };
    for (key, known, fallback) in [
        (
            "theme",
            &[
                "cerium",
                "gruvbox",
                "nord",
                "catppuccin-mocha",
                "tokyo-night",
                "dracula",
            ][..],
            "cerium",
        ),
        (
            "frame_rate",
            &["auto", "30", "60", "90", "120", "144"][..],
            "auto",
        ),
        ("audio_backdrop", &["blur", "color", "plain"][..], "blur"),
    ] {
        if let Some(raw) = interface.get(key).and_then(toml::Value::as_str) {
            if !known.contains(&raw.trim().to_ascii_lowercase().as_str()) {
                warnings.push(format!(
                    "interface.{key} {raw:?} is not a known value; using {fallback:?}"
                ));
            }
        }
    }
    warnings
}

/// Defaults are in effect and the unusable file is preserved beside the
/// original as `.corrupt`, so a later save cannot destroy the only copy.
fn failed_preserving(path: &Path, warning: String) -> LoadOutcome {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".corrupt");
    let backup = PathBuf::from(backup);
    if !backup.exists() {
        if let Err(error) = fs::copy(path, &backup) {
            log::warn!("settings: could not preserve {}: {error}", path.display());
        }
    }
    failed(warning)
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
/// `.bak`, then rename into place. The temp name carries a nonce and is
/// created with `create_new`, so a pre-planted symlink is never followed.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory")
    })?;
    fs::create_dir_all(parent)?;
    restrict_directory(parent)?;
    let (temp, mut file) = create_temp(parent, path)?;
    let result = (|| {
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        if path.exists() {
            // Best effort: the atomic rename below is what protects the file.
            let _ = backup_atomic(parent, path);
        }
        fs::rename(&temp, path)?;
        sync_directory(parent);
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn temp_candidate(parent: &Path, path: &Path, nonce: u128) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("state");
    parent.join(format!(".{name}.{}-{nonce}.tmp", std::process::id()))
}

fn create_temp(parent: &Path, path: &Path) -> io::Result<(PathBuf, File)> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    for _ in 0..16 {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let nonce = stamp ^ u128::from(COUNTER.fetch_add(1, Ordering::Relaxed)) << 64;
        let temp = temp_candidate(parent, path, nonce);
        match create_private(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not create a private temp file",
    ))
}

fn backup_atomic(parent: &Path, path: &Path) -> io::Result<()> {
    let backup = backup_path(path);
    let (temp, mut file) = create_temp(parent, &backup)?;
    let result = (|| {
        let mut source = File::open(path)?;
        io::copy(&mut source, &mut file)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &backup)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(unix)]
fn sync_directory(parent: &Path) {
    if let Ok(directory) = File::open(parent) {
        let _ = directory.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_directory(_parent: &Path) {}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("bak")
}

#[cfg(unix)]
fn create_private(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn create_private(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

#[cfg(unix)]
fn restrict_directory(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(path)?.permissions().mode() & 0o777;
    if mode != 0o700 {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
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
    fn one_bad_section_does_not_discard_the_rest() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(
            &path,
            "schema_version = 1\n[playback]\nresume = false\n[audio]\nvolume = \"loud\"\n[interface]\ntheme = \"drakula\"\n",
        )
        .unwrap();
        let loaded = load_settings(&path);
        assert!(!loaded.failed);
        assert!(!loaded.settings.playback.resume);
        assert_eq!(loaded.settings.audio.volume, 100.0);
        assert!(loaded
            .warnings
            .iter()
            .any(|warning| warning.contains("[audio]")));
        assert!(loaded
            .warnings
            .iter()
            .any(|warning| warning.contains("drakula")));
    }

    #[test]
    fn negative_schema_version_is_rejected_and_preserved() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "schema_version = -5\n").unwrap();
        let loaded = load_settings(&path);
        assert!(loaded.failed);
        assert!(dir.path().join("settings.toml.corrupt").exists());
    }

    #[test]
    fn corrupt_settings_are_preserved_before_any_save() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "not toml [[[\n").unwrap();
        let loaded = load_settings(&path);
        assert!(loaded.failed);
        save_settings(&path, &loaded.settings).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("settings.toml.corrupt")).unwrap(),
            "not toml [[[\n"
        );
    }

    #[test]
    fn oversized_settings_are_rejected() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, vec![b'a'; SETTINGS_MAX_BYTES + 1]).unwrap();
        assert!(load_settings(&path).failed);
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
