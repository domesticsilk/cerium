use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cerium::player::Player;
use cerium::settings::{SubtitleAuto, SubtitleSettings};
use cerium::state::{
    view_for_state, AssOverride, MediaInfo, PlaybackState, SubtitleAlignX, SubtitleBorderStyle,
    SubtitleFallback, SubtitleForcedFallback, SubtitleMatchingAudio, View,
};

fn make_silent_wav(seconds: f64) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let rate = 8000u32;
    let samples = (rate as f64 * seconds) as u32;
    let data_len = samples * 2;
    // Tests run in parallel and the 0.5 s fixture is shared by two of them.
    let path = std::env::temp_dir().join(format!(
        "cerium-test-{}-{}-{}.wav",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        samples
    ));
    let mut file = File::create(&path).expect("temp wav");
    let header = b"RIFF";
    file.write_all(header).unwrap();
    file.write_all(&(36 + data_len).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16u32.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&rate.to_le_bytes()).unwrap();
    file.write_all(&(rate * 2).to_le_bytes()).unwrap();
    file.write_all(&2u16.to_le_bytes()).unwrap();
    file.write_all(&16u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&data_len.to_le_bytes()).unwrap();
    file.write_all(&vec![0u8; data_len as usize]).unwrap();
    path
}

#[test]
fn audio_only_file_has_duration_and_view() {
    let wav = make_silent_wav(0.5);
    let mut player = Player::new().unwrap();
    player.handle().set_property("ao", "null").unwrap();
    player.handle().set_property("pause", true).unwrap();
    let mut state = PlaybackState::default();
    player.load(&wav, &mut state).expect("wav must load");
    // Loading is asynchronous: wait for the duration property.
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.duration <= 0.0 && Instant::now() < deadline {
        player.drain_events(&mut state);
        player.sync_state(&mut state);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        state.duration > 0.0,
        "duration never arrived; phase {:?}",
        state.phase
    );
    assert_eq!(view_for_state(&state), View::AudioOnly);
}

#[test]
fn external_audio_joins_the_track_list_as_selected() {
    let first = make_silent_wav(0.5);
    let second = make_silent_wav(0.5);
    let mut player = Player::new().unwrap();
    player.handle().set_property("ao", "null").unwrap();
    player.handle().set_property("pause", true).unwrap();
    let mut state = PlaybackState::default();
    player.load(&first, &mut state).expect("wav must load");
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.audio_tracks.is_empty() && Instant::now() < deadline {
        player.drain_events(&mut state);
        player.sync_state(&mut state);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state.audio_tracks.len(), 1, "phase {:?}", state.phase);

    player
        .add_external_audio(&second)
        .expect("audio-add must succeed");
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.audio_tracks.len() < 2 && Instant::now() < deadline {
        player.drain_events(&mut state);
        player.sync_state(&mut state);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state.audio_tracks.len(), 2, "phase {:?}", state.phase);
    let external = state
        .audio_tracks
        .iter()
        .find(|track| track.external)
        .expect("the added track must be marked external");
    assert_eq!(state.audio_id, Some(external.id));
}

#[test]
fn sync_state_keeps_path_when_mpv_has_none() {
    let mut player = Player::new().unwrap();
    let mut state = PlaybackState {
        path: Some(PathBuf::from("keep-me.mkv")),
        ..Default::default()
    };
    player.sync_state(&mut state);
    assert_eq!(state.path, Some(PathBuf::from("keep-me.mkv")));
}

#[test]
fn dropped_file_becomes_playlist_current() {
    use cerium::input::handle_dropped_files;
    use cerium::playlist::Playlist;

    let wav = make_silent_wav(0.1);
    let mut player = Player::new().unwrap();
    let mut playlist = Playlist::new();
    let mut state = PlaybackState::default();
    playlist.push(PathBuf::from("old.mkv"));
    handle_dropped_files(vec![wav.clone()], &mut player, &mut playlist, &mut state).unwrap();
    assert_eq!(playlist.current(), Some(wav.as_path()));
    assert_eq!(playlist.entries(), &[PathBuf::from("old.mkv"), wav.clone()]);
}

#[test]
fn set_track_selects_audio_track() {
    let mut player = Player::new().unwrap();
    player.set_track("audio", 2);
    let selected: i64 = player
        .handle()
        .get_property("aid")
        .expect("aid must be set");
    assert_eq!(selected, 2);
}

#[test]
fn subtitle_settings_apply_and_reset() {
    fn read_f64(player: &Player, name: &str) -> f64 {
        // libmpv < 0.38 calls the outline size sub-border-size.
        player
            .handle()
            .get_property::<f64>(name)
            .or_else(|_| player.handle().get_property::<f64>("sub-border-size"))
            .unwrap()
    }
    fn read_str(player: &Player, name: &str) -> String {
        // libmpv < 0.38 calls the outline colour sub-border-color.
        let fallback = (name == "sub-outline-color").then_some("sub-border-color");
        player
            .handle()
            .get_property::<String>(name)
            .or_else(|error| match fallback {
                Some(fallback) => player.handle().get_property::<String>(fallback),
                None => Err(error),
            })
            .unwrap()
    }
    fn read_str_opt(player: &Player, name: &str) -> Option<String> {
        player.handle().get_property::<String>(name).ok()
    }
    let mut player = Player::new().unwrap();
    let mut subtitles = SubtitleSettings {
        scale: 1.5,
        position: 80,
        background_opacity: 55,
        font: "DejaVu Sans".to_string(),
        font_size: 52.0,
        bold: true,
        italic: true,
        line_spacing: 4.0,
        letter_spacing: 1.5,
        text_color: "#FFCC00".to_string(),
        text_opacity: 80,
        border_size: 2.5,
        outline_color: "#112233".to_string(),
        background_color: "#445566".to_string(),
        border_style: SubtitleBorderStyle::OpaqueBox,
        shadow_offset: 1.5,
        margin_x: 30,
        margin_y: 40,
        align_x: SubtitleAlignX::Right,
        ass_override: AssOverride::No,
        auto: SubtitleAuto::Fuzzy,
        fallback: SubtitleFallback::Yes,
        fallback_forced: SubtitleForcedFallback::Always,
        matching_audio: SubtitleMatchingAudio::Forced,
        ..Default::default()
    };
    player.apply_subtitle_settings(&subtitles);
    assert_eq!(read_f64(&player, "sub-scale"), 1.5);
    assert_eq!(read_f64(&player, "sub-pos"), 80.0);
    assert!((read_f64(&player, "sub-font-size") - 52.0).abs() < 0.001);
    assert!(player.handle().get_property::<bool>("sub-bold").unwrap());
    assert!(player.handle().get_property::<bool>("sub-italic").unwrap());
    // sub-line-spacing does not exist on libmpv 0.37; check it only
    // where the engine has it.
    if let Ok(value) = player.handle().get_property::<f64>("sub-line-spacing") {
        assert!((value - 4.0).abs() < 0.001);
    }
    assert!((read_f64(&player, "sub-spacing") - 1.5).abs() < 0.001);
    assert_eq!(read_str(&player, "sub-color"), "#CCFFCC00");
    assert_eq!(read_str(&player, "sub-outline-color"), "#FF112233");
    assert_eq!(read_str(&player, "sub-back-color"), "#8C445566");
    assert_eq!(read_str(&player, "sub-align-x"), "right");
    // sub-border-style does not exist on libmpv 0.37.
    if let Some(value) = read_str_opt(&player, "sub-border-style") {
        assert_eq!(value, "opaque-box");
    }
    assert_eq!(read_str(&player, "sub-auto"), "fuzzy");
    assert_eq!(read_str(&player, "subs-fallback"), "yes");
    assert_eq!(read_str(&player, "subs-fallback-forced"), "always");
    // libmpv 0.37 has no "forced" here; the player falls back to "yes".
    assert!(matches!(
        read_str(&player, "subs-with-matching-audio").as_str(),
        "forced" | "yes"
    ));
    assert!((read_f64(&player, "sub-outline-size") - 2.5).abs() < 0.001);
    assert_eq!(read_f64(&player, "sub-shadow-offset"), 1.5);
    assert_eq!(
        player.handle().get_property::<i64>("sub-margin-x").unwrap(),
        30
    );
    assert_eq!(
        player.handle().get_property::<i64>("sub-margin-y").unwrap(),
        40
    );
    assert_eq!(read_str(&player, "sub-font"), "DejaVu Sans");
    assert_eq!(read_str(&player, "sub-ass-override"), "no");

    subtitles.text_color = "#FFFFFF".into();
    subtitles.text_opacity = 100;
    subtitles.background_color = "#000000".into();
    subtitles.background_opacity = 70;
    subtitles.border_style = SubtitleBorderStyle::BackgroundBox;
    subtitles.align_x = SubtitleAlignX::Center;
    subtitles.ass_override = AssOverride::Scale;
    player.apply_subtitle_settings(&subtitles);
    assert_eq!(read_f64(&player, "sub-scale"), 1.5);
    assert_eq!(read_str(&player, "sub-color"), "#FFFFFFFF");
    assert_eq!(read_str(&player, "sub-back-color"), "#B3000000");
    if let Some(value) = read_str_opt(&player, "sub-border-style") {
        assert_eq!(value, "background-box");
    }
    assert_eq!(read_str(&player, "sub-align-x"), "center");
    assert_eq!(read_str(&player, "sub-ass-override"), "scale");

    player.apply_subtitle_settings(&SubtitleSettings::default());
    assert_eq!(read_f64(&player, "sub-scale"), 1.0);
    assert_eq!(read_f64(&player, "sub-pos"), 95.0);
    assert!((read_f64(&player, "sub-outline-size") - 1.65).abs() < 0.001);
    assert_eq!(read_f64(&player, "sub-shadow-offset"), 0.0);
    assert_eq!(read_str(&player, "sub-ass-override"), "scale");
    assert_eq!(read_str(&player, "sub-back-color"), "#B3000000");
}

#[test]
fn audio_devices_are_live_and_auto_first() {
    let player = Player::new().unwrap();
    let devices = player.audio_devices();
    assert!(devices.len() > 1, "device list: {devices:?}");
    assert_eq!(devices[0].name, "auto");
    assert_eq!(devices[0].label(), "Autoselect device");
    assert!(devices.iter().all(|device| !device.name.is_empty()));
    assert!(devices.iter().any(|device| !device.description.is_empty()));
}

#[test]
fn audio_device_applies_and_unknown_falls_back() {
    let mut player = Player::new().unwrap();
    player.set_audio_device("auto").unwrap();
    let devices = player.audio_devices();
    let target = devices[1].name.clone();
    assert_eq!(player.set_audio_device(&target).unwrap(), target);
    assert_eq!(
        player
            .handle()
            .get_property::<String>("audio-device")
            .unwrap(),
        target
    );

    let error = player
        .set_audio_device("cerium-no-such-device")
        .unwrap_err();
    assert!(error.contains("unavailable"), "{error}");
    assert_eq!(
        player
            .handle()
            .get_property::<String>("audio-device")
            .unwrap(),
        "auto"
    );
}

#[test]
fn media_info_reports_the_loaded_audio_file() {
    let wav = make_silent_wav(0.5);
    let mut player = Player::new().unwrap();
    player.handle().set_property("ao", "null").unwrap();
    player.handle().set_property("pause", true).unwrap();
    let mut state = PlaybackState::default();
    player.load(&wav, &mut state).expect("wav must load");
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.duration <= 0.0 && Instant::now() < deadline {
        player.drain_events(&mut state);
        player.sync_state(&mut state);
        std::thread::sleep(Duration::from_millis(10));
    }
    let info = player.media_info(&state);
    let text = info.as_text();
    assert!(text.contains("Container:"), "{text}");
    assert!(text.to_lowercase().contains("wav"), "{text}");
    assert!(text.contains("PCM"), "{text}");
    assert!(text.contains("8000"), "{text}");
    assert!(text.contains("Channels: 1"), "{text}");
    assert!(text.contains("mpv:"), "{text}");
    assert!(text.contains("FFmpeg:"), "{text}");
    assert!(!text.contains("Video"), "{text}");
    assert!(!text.contains(".toml"), "{text}");
    assert!(!text.contains("/home/"), "{text}");
}

#[test]
fn media_info_text_covers_video_and_skips_empty_sections() {
    let mut info = MediaInfo::default();
    info.file.push(("Container".into(), "Matroska".into()));
    info.video.push(("Codec".into(), "H.264 / AVC".into()));
    info.video.push(("Resolution".into(), "1920 × 1080".into()));
    info.video.push(("Frame rate".into(), "23.976 fps".into()));
    info.audio.push(("Codec".into(), "AAC".into()));
    info.playback.push(("Renderer".into(), "Mesa Intel".into()));
    info.playback
        .push(("Hardware decoding".into(), "vaapi".into()));
    let text = info.as_text();
    for needle in [
        "Container: Matroska",
        "Codec: H.264 / AVC",
        "Resolution: 1920 × 1080",
        "Frame rate: 23.976 fps",
        "Codec: AAC",
        "Renderer: Mesa Intel",
        "Hardware decoding: vaapi",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
    assert!(!text.contains("Subtitles"), "{text}");
    assert!(!text.contains("unknown"), "{text}");
}

#[test]
fn set_track_zero_disables_audio_and_subtitles() {
    let mut player = Player::new().unwrap();
    player.set_track("audio", 0);
    assert!(!player.handle().get_property::<bool>("aid").unwrap_or(true));
    player.set_track("sub", 0);
    assert!(!player.handle().get_property::<bool>("sid").unwrap_or(true));
}

#[test]
fn load_reports_error_without_panic() {
    let mut player = Player::new().unwrap();
    let mut state = PlaybackState::default();
    assert!(player
        .load(Path::new("/does/not/exist.mkv"), &mut state)
        .is_err());
}
