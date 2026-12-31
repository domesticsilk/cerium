//! Settings export/import as a JSON envelope, for moving a configuration
//! between machines or keeping a backup outside `settings.toml`.
//!
//! The envelope is `{ "cerium_settings": 1, "app_version": "...",
//! "settings": { ... } }`, where `settings` is the whole [`Settings`]
//! struct serialized by serde — playback and subtitle profiles, shortcut
//! bindings and every section included, with no field list to keep in sync
//! as the schema grows. Import is all-or-nothing: any error returns `Err`
//! and the caller keeps its current settings untouched.

use serde::Serialize;

use super::schema::{Settings, SCHEMA_VERSION};

/// Envelope format version this build writes and the newest it can read.
/// Bump only when the envelope shape itself changes; fields added inside
/// `settings` are tolerated through serde defaults in both directions.
pub const EXPORT_VERSION: u32 = 1;

/// Largest import accepted. A full export is a few KiB; 4 MiB leaves ample
/// room for profiles while refusing to parse an arbitrary large file.
pub const IMPORT_MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Serialize)]
struct Envelope<'a> {
    cerium_settings: u32,
    app_version: &'a str,
    settings: &'a Settings,
}

/// Serialize `settings` as a pretty-printed export envelope.
///
/// Mirrors `store::save_settings`: the schema version is stamped with the
/// current one and an empty subtitle font becomes the default, so an
/// export always re-imports cleanly. Values are otherwise exported as-is;
/// clamping happens on import, exactly as on load.
pub fn export_json(settings: &Settings) -> Result<String, String> {
    let mut settings = settings.clone();
    settings.schema_version = SCHEMA_VERSION;
    if settings.subtitles.font.trim().is_empty() {
        settings.subtitles.font = "sans-serif".to_string();
    }
    let envelope = Envelope {
        cerium_settings: EXPORT_VERSION,
        app_version: env!("CARGO_PKG_VERSION"),
        settings: &settings,
    };
    let mut text = serde_json::to_string_pretty(&envelope)
        .map_err(|error| format!("could not export settings: {error}"))?;
    text.push('\n');
    Ok(text)
}

/// Parse an export envelope back into [`Settings`].
///
/// Missing fields take their defaults and unknown fields are ignored, so
/// exports from older or slightly newer builds within the same envelope
/// version still import. The result goes through the same
/// [`Settings::clamp`] validation the store applies on load; each clamped
/// value is logged, as the store's load warnings are surfaced by the
/// caller. Anything unusable — oversized input, malformed JSON, a missing
/// or wrong `cerium_settings` marker, a newer envelope or schema version,
/// or a `settings` payload that does not deserialize — is an `Err` with a
/// truthful message and no partial result.
pub fn import_json(text: &str) -> Result<Settings, String> {
    if text.len() > IMPORT_MAX_BYTES {
        return Err(format!(
            "settings import is larger than {} MiB",
            IMPORT_MAX_BYTES / (1024 * 1024)
        ));
    }
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| format!("not a valid settings export: {error}"))?;
    let Some(envelope) = value.as_object() else {
        return Err("not a Cerium settings export: expected a JSON object".to_string());
    };
    match envelope.get("cerium_settings") {
        None => {
            return Err(
                "not a Cerium settings export: missing \"cerium_settings\" marker".to_string(),
            );
        }
        Some(marker) => match marker.as_u64() {
            Some(version) if version == u64::from(EXPORT_VERSION) => {}
            Some(version) if version > u64::from(EXPORT_VERSION) => {
                return Err(format!(
                    "settings export version {version} is newer than supported version \
                     {EXPORT_VERSION}; update Cerium to import it"
                ));
            }
            _ => {
                return Err(format!(
                    "not a Cerium settings export: \"cerium_settings\" must be \
                     {EXPORT_VERSION}, got {marker}"
                ));
            }
        },
    }
    let Some(payload) = envelope.get("settings") else {
        return Err("not a Cerium settings export: missing \"settings\"".to_string());
    };
    if !payload.is_object() {
        return Err("invalid settings export: \"settings\" is not a JSON object".to_string());
    }
    // A newer inner schema may carry meanings this build would silently
    // misread, so reject it like the store rejects a newer settings.toml.
    // A missing or older version migrates forward through serde defaults.
    if let Some(version) = payload.get("schema_version") {
        match version.as_u64() {
            Some(version) if version > u64::from(SCHEMA_VERSION) => {
                return Err(format!(
                    "settings version {version} is newer than supported version \
                     {SCHEMA_VERSION}; update Cerium to import it"
                ));
            }
            Some(_) => {}
            None => {
                return Err(format!(
                    "invalid settings export: \"schema_version\" must be an integer, \
                     got {version}"
                ));
            }
        }
    }
    let mut settings: Settings = serde_json::from_value(payload.clone())
        .map_err(|error| format!("invalid settings in export: {error}"))?;
    for warning in settings.clamp() {
        log::warn!("settings import: {warning}");
    }
    settings.schema_version = SCHEMA_VERSION;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::schema::{PlaybackProfile, SubtitleProfile};

    #[test]
    fn round_trip_preserves_settings_profiles_and_shortcuts() {
        let mut settings = Settings::default();
        settings.audio.volume = 42.0;
        settings.audio.mute = true;
        settings.playback.resume = false;
        settings.playback.custom_speed = 2.0;
        settings.subtitles.font = "Noto Sans".to_string();
        settings.interface.scale = 1.25;
        settings
            .shortcuts
            .bindings
            .insert("play-pause".to_string(), vec!["Space".to_string()]);
        settings.profiles.push(PlaybackProfile {
            name: "Anime".to_string(),
            speed: 1.25,
            shuffle: true,
            ..Default::default()
        });
        settings.subtitle_profiles.push(SubtitleProfile {
            name: "Cinema".to_string(),
            ..Default::default()
        });

        let text = export_json(&settings).unwrap();
        assert!(text.contains("\"cerium_settings\": 1"), "{text}");
        assert!(
            text.contains(&format!(
                "\"app_version\": \"{}\"",
                env!("CARGO_PKG_VERSION")
            )),
            "{text}"
        );
        assert_eq!(import_json(&text).unwrap(), settings);
    }

    #[test]
    fn newer_envelope_version_is_rejected() {
        let text = r#"{"cerium_settings": 2, "settings": {}}"#;
        let error = import_json(text).unwrap_err();
        assert!(error.contains("newer than supported"), "{error}");
    }

    #[test]
    fn newer_schema_version_is_rejected() {
        let text = format!(
            r#"{{"cerium_settings": 1, "settings": {{"schema_version": {}}}}}"#,
            SCHEMA_VERSION + 1
        );
        let error = import_json(&text).unwrap_err();
        assert!(error.contains("newer than supported"), "{error}");
    }

    #[test]
    fn garbage_and_wrong_marker_are_rejected() {
        for text in [
            "not json [[[",
            "",
            "[1, 2, 3]",
            r#"{"settings": {}}"#,
            r#"{"cerium_settings": "1", "settings": {}}"#,
            r#"{"cerium_settings": 0, "settings": {}}"#,
            r#"{"cerium_settings": 1}"#,
            r#"{"cerium_settings": 1, "settings": 42}"#,
            r#"{"cerium_settings": 1, "settings": {"audio": {"volume": "loud"}}}"#,
        ] {
            assert!(import_json(text).is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn missing_fields_take_defaults_and_unknown_fields_are_ignored() {
        let text = r#"{
            "cerium_settings": 1,
            "app_version": "0.0.1",
            "settings": {
                "playback": {"resume": false, "future_option": true},
                "future_section": {"anything": 1}
            }
        }"#;
        let settings = import_json(text).unwrap();
        assert!(!settings.playback.resume);
        assert_eq!(settings.schema_version, SCHEMA_VERSION);
        let mut expected = Settings::default();
        expected.playback.resume = false;
        assert_eq!(settings, expected);
    }

    #[test]
    fn out_of_range_values_are_clamped_like_on_load() {
        let text = r#"{
            "cerium_settings": 1,
            "settings": {"audio": {"volume": 400.0}, "history": {"recent_limit": 900}}
        }"#;
        let settings = import_json(text).unwrap();
        assert_eq!(settings.audio.volume, 100.0);
        assert_eq!(settings.history.recent_limit, 50);
    }

    #[test]
    fn oversized_input_is_rejected() {
        let text = " ".repeat(IMPORT_MAX_BYTES + 1);
        let error = import_json(&text).unwrap_err();
        assert!(error.contains("larger than"), "{error}");
    }
}
