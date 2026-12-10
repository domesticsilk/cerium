//! MPRIS service so desktops, media keys and remote controls can drive
//! playback.
//!
//! zbus runs the object server on its own executor thread. The UI thread only
//! shares a snapshot and drains a small request queue, so D-Bus latency never
//! blocks a frame.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use crate::state::LoopMode;

pub const BUS_NAME: &str = "org.mpris.MediaPlayer2.cerium";
pub const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const TRACK_PREFIX: &str = "/org/mpris/MediaPlayer2/cerium/track/";

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    /// Relative seek in seconds, as sent by `Seek`.
    SeekBy(f64),
    /// Absolute position in seconds, already checked against the track id.
    SetPosition(f64),
    /// 0.0–1.0 against the configured volume limit.
    SetVolume(f64),
    SetLoop(LoopMode),
    SetShuffle(bool),
    Raise,
    Quit,
}

/// Everything MPRIS can see. `position` is the only field that moves every
/// frame, and it is deliberately excluded from equality so the property signal
/// is only sent when something else changes.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub playing: bool,
    pub has_media: bool,
    pub position: f64,
    pub duration: f64,
    /// Normalized 0.0–1.0 against the configured volume limit.
    pub volume: f64,
    pub loop_status: LoopMode,
    pub shuffle: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Cover art as a `file://` URL; absent when the track has no artwork.
    pub art_url: Option<String>,
    pub url: Option<String>,
    pub track_id: String,
    pub index: usize,
    pub count: usize,
}

impl Snapshot {
    fn same_except_position(&self, other: &Self) -> bool {
        self.playing == other.playing
            && self.has_media == other.has_media
            && self.duration == other.duration
            && self.volume == other.volume
            && self.loop_status == other.loop_status
            && self.shuffle == other.shuffle
            && self.title == other.title
            && self.artist == other.artist
            && self.album == other.album
            && self.art_url == other.art_url
            && self.url == other.url
            && self.track_id == other.track_id
            && self.index == other.index
            && self.count == other.count
    }

    fn can_go_next(&self) -> bool {
        (self.shuffle && self.count > 1) || self.index + 1 < self.count
    }

    fn can_go_previous(&self) -> bool {
        self.count > 0 && self.index > 0
    }
}

pub struct Service {
    connection: Connection,
    shared: Arc<Mutex<Snapshot>>,
    requests: Mutex<Receiver<Request>>,
}

impl Service {
    /// Claim `org.mpris.MediaPlayer2.cerium`. Returns `None` when the session
    /// bus is missing or another instance already owns the name; playback is
    /// unaffected either way.
    pub fn start() -> Option<Self> {
        let shared = Arc::new(Mutex::new(Snapshot::default()));
        let (sender, receiver) = mpsc::channel();
        let root = Root {
            requests: sender.clone(),
        };
        let player = Player {
            shared: Arc::clone(&shared),
            requests: sender,
        };

        let connection = match Connection::session() {
            Ok(connection) => connection,
            Err(error) => {
                log::warn!("mpris: session bus unavailable: {error}");
                return None;
            }
        };
        {
            let server = connection.object_server();
            if let Err(error) = server.at(OBJECT_PATH, root) {
                log::warn!("mpris: cannot export the root interface: {error}");
                return None;
            }
            if let Err(error) = server.at(OBJECT_PATH, player) {
                log::warn!("mpris: cannot export the player interface: {error}");
                return None;
            }
        }
        if let Err(error) = connection.request_name(BUS_NAME) {
            log::warn!("mpris: cannot take {BUS_NAME}: {error}");
            return None;
        }
        log::info!("mpris: serving {BUS_NAME}");
        Some(Self {
            connection,
            shared,
            requests: Mutex::new(receiver),
        })
    }

    pub fn try_recv(&self) -> Option<Request> {
        lock(&self.requests).try_recv().ok()
    }

    /// Store the latest player state and tell MPRIS clients when anything but
    /// the position changed.
    pub fn publish(&self, snapshot: Snapshot) {
        {
            let mut shared = lock(&self.shared);
            if shared.same_except_position(&snapshot) {
                shared.position = snapshot.position;
                return;
            }
            *shared = snapshot.clone();
        }
        let changed = properties(&snapshot);
        let body = (PLAYER_INTERFACE, changed, Vec::<&str>::new());
        if let Err(error) = self.connection.emit_signal(
            None::<&str>,
            OBJECT_PATH,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &body,
        ) {
            log::debug!("mpris: PropertiesChanged failed: {error}");
        }
    }
}

pub fn track_id(index: usize) -> String {
    format!("{TRACK_PREFIX}{}", index + 1)
}

/// `file://` URL for `xesam:url`; escapes everything outside the unreserved
/// set so spaces and non-ASCII names survive the round trip.
pub fn file_url(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;

    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut url = String::from("file://");
    for &byte in absolute.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'.' | b'_' | b'~') {
            url.push(byte as char);
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

struct Root {
    requests: Sender<Request>,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        send(&self.requests, Request::Raise);
    }

    fn quit(&self) {
        send(&self.requests, Request::Quit);
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> String {
        "Cerium".to_string()
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> String {
        "cerium".to_string()
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec!["file".to_string()]
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player {
    shared: Arc<Mutex<Snapshot>>,
    requests: Sender<Request>,
}

impl Player {
    fn snapshot(&self) -> Snapshot {
        lock(&self.shared).clone()
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        send(&self.requests, Request::Next);
    }

    fn previous(&self) {
        send(&self.requests, Request::Previous);
    }

    fn pause(&self) {
        send(&self.requests, Request::Pause);
    }

    fn play_pause(&self) {
        send(&self.requests, Request::PlayPause);
    }

    fn stop(&self) {
        send(&self.requests, Request::Stop);
    }

    fn play(&self) {
        send(&self.requests, Request::Play);
    }

    fn seek(&self, offset: i64) {
        send(&self.requests, Request::SeekBy(offset as f64 / 1_000_000.0));
    }

    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        if track_id.as_str() == self.snapshot().track_id {
            send(
                &self.requests,
                Request::SetPosition(position.max(0) as f64 / 1_000_000.0),
            );
        }
    }

    #[zbus(property)]
    fn playback_status(&self) -> String {
        status(&self.snapshot()).to_string()
    }

    #[zbus(property)]
    fn loop_status(&self) -> String {
        loop_status(self.snapshot().loop_status).to_string()
    }

    #[zbus(property)]
    fn set_loop_status(&self, status: &str) -> zbus::fdo::Result<()> {
        let mode = match status {
            "None" => LoopMode::Off,
            "Track" => LoopMode::File,
            "Playlist" => LoopMode::Playlist,
            other => {
                return Err(zbus::fdo::Error::InvalidArgs(format!(
                    "unknown loop status {other}"
                )))
            }
        };
        send(&self.requests, Request::SetLoop(mode));
        Ok(())
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.snapshot().shuffle
    }

    #[zbus(property)]
    fn set_shuffle(&self, shuffle: bool) {
        send(&self.requests, Request::SetShuffle(shuffle));
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        metadata(&self.snapshot())
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.snapshot().volume
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) {
        send(&self.requests, Request::SetVolume(volume.clamp(0.0, 1.0)));
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        seconds_to_micros(self.snapshot().position)
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        0.25
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        4.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.snapshot().can_go_next()
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.snapshot().can_go_previous()
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.snapshot().has_media
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        let snapshot = self.snapshot();
        snapshot.has_media && snapshot.duration > 0.0
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn send(requests: &Sender<Request>, request: Request) {
    if requests.send(request).is_err() {
        log::debug!("mpris: request dropped");
    }
}

fn status(snapshot: &Snapshot) -> &'static str {
    if snapshot.playing {
        "Playing"
    } else if snapshot.has_media {
        "Paused"
    } else {
        "Stopped"
    }
}

fn loop_status(mode: LoopMode) -> &'static str {
    match mode {
        LoopMode::Off => "None",
        LoopMode::File => "Track",
        LoopMode::Playlist => "Playlist",
    }
}

fn seconds_to_micros(seconds: f64) -> i64 {
    if seconds.is_finite() {
        (seconds.clamp(0.0, 86_400.0) * 1_000_000.0).round() as i64
    } else {
        0
    }
}

fn metadata(snapshot: &Snapshot) -> HashMap<String, OwnedValue> {
    let mut map = HashMap::new();
    if !snapshot.has_media {
        return map;
    }
    if let Ok(track) = ObjectPath::try_from(snapshot.track_id.clone()) {
        put(&mut map, "mpris:trackid", Value::from(track));
    }
    if snapshot.duration > 0.0 {
        put(
            &mut map,
            "mpris:length",
            Value::from(seconds_to_micros(snapshot.duration)),
        );
    }
    if !snapshot.title.is_empty() {
        put(&mut map, "xesam:title", Value::from(snapshot.title.clone()));
    }
    if !snapshot.artist.is_empty() {
        put(
            &mut map,
            "xesam:artist",
            Value::from(vec![snapshot.artist.clone()]),
        );
    }
    if !snapshot.album.is_empty() {
        put(&mut map, "xesam:album", Value::from(snapshot.album.clone()));
    }
    if let Some(url) = &snapshot.art_url {
        put(&mut map, "mpris:artUrl", Value::from(url.clone()));
    }
    if let Some(url) = &snapshot.url {
        put(&mut map, "xesam:url", Value::from(url.clone()));
    }
    map
}

fn put(map: &mut HashMap<String, OwnedValue>, key: &str, value: Value<'static>) {
    if let Ok(value) = OwnedValue::try_from(value) {
        map.insert(key.to_string(), value);
    }
}

fn properties(snapshot: &Snapshot) -> HashMap<&'static str, Value<'static>> {
    let mut map = HashMap::new();
    map.insert("PlaybackStatus", Value::from(status(snapshot)));
    map.insert("LoopStatus", Value::from(loop_status(snapshot.loop_status)));
    map.insert("Metadata", Value::from(metadata(snapshot)));
    map.insert("Volume", Value::from(snapshot.volume));
    map.insert("CanGoNext", Value::from(snapshot.can_go_next()));
    map.insert("CanGoPrevious", Value::from(snapshot.can_go_previous()));
    map.insert("CanPause", Value::from(snapshot.has_media));
    map.insert(
        "CanSeek",
        Value::from(snapshot.has_media && snapshot.duration > 0.0),
    );
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> Snapshot {
        Snapshot {
            playing: true,
            has_media: true,
            position: 42.5,
            duration: 120.0,
            volume: 0.7,
            loop_status: LoopMode::Playlist,
            shuffle: false,
            title: "clip".to_string(),
            artist: "Artist".to_string(),
            album: "Album".to_string(),
            art_url: Some("file:///cache/cover.jpg".to_string()),
            url: Some("file:///media/clip.mkv".to_string()),
            track_id: track_id(1),
            index: 1,
            count: 3,
        }
    }

    #[test]
    fn file_urls_escape_spaces_and_non_ascii() {
        assert_eq!(
            file_url(Path::new("/media/clip one.mkv")),
            "file:///media/clip%20one.mkv"
        );
        assert_eq!(
            file_url(Path::new("/media/فیلم.mkv")),
            "file:///media/%D9%81%DB%8C%D9%84%D9%85.mkv"
        );
    }

    #[test]
    fn playback_status_follows_playback_and_media() {
        let mut state = snapshot();
        assert_eq!(status(&state), "Playing");
        state.playing = false;
        assert_eq!(status(&state), "Paused");
        state.has_media = false;
        assert_eq!(status(&state), "Stopped");
    }

    #[test]
    fn loop_status_uses_the_mpris_names() {
        assert_eq!(loop_status(LoopMode::Off), "None");
        assert_eq!(loop_status(LoopMode::File), "Track");
        assert_eq!(loop_status(LoopMode::Playlist), "Playlist");
    }

    #[test]
    fn metadata_carries_the_track_identity_and_length() {
        let map = metadata(&snapshot());
        assert!(map.contains_key("mpris:trackid"));
        assert!(map.contains_key("mpris:length"));
        assert!(map.contains_key("xesam:title"));
        assert!(map.contains_key("xesam:artist"));
        assert!(map.contains_key("xesam:album"));
        assert!(map.contains_key("mpris:artUrl"));
        assert!(map.contains_key("xesam:url"));

        let mut empty = snapshot();
        empty.has_media = false;
        assert!(metadata(&empty).is_empty());
    }

    #[test]
    fn playlists_report_neighbours() {
        let mut state = snapshot();
        assert!(state.can_go_next());
        assert!(state.can_go_previous());

        state.index = 0;
        assert!(state.can_go_next());
        assert!(!state.can_go_previous());

        state.index = 2;
        assert!(!state.can_go_next());
        assert!(state.can_go_previous());
    }

    #[test]
    fn positions_are_microseconds_and_never_overflow() {
        assert_eq!(seconds_to_micros(1.5), 1_500_000);
        assert_eq!(seconds_to_micros(-3.0), 0);
        assert_eq!(seconds_to_micros(f64::NAN), 0);
        assert_eq!(seconds_to_micros(f64::INFINITY), 0);
    }
}
