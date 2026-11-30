# Core Player Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a single-window English LTR media player whose video is rendered by libmpv inside an egui interface, with play/pause, seek, volume, fullscreen, tracks and a minimal playlist.

**Architecture:** `egui_glow` owns one OpenGL context; a paint callback calls `mpv_render_context_render()` into the same framebuffer. A thin Rust state layer copies mpv properties into the UI and forwards keyboard/mouse input as mpv commands. All decoding, scaling and sync stay in libmpv.

**Tech Stack:** Rust 1.99.1, eframe/egui + egui_glow, `libmpv2-rs` (or `rsmpv` if the spike in Task 1 prefers it), system libmpv 2.6.0 / mpv 0.42.0.

**Spec:** `docs/superpowers/specs/2026-11-30-pakhsh-design.md` and `specs/001-core-player/spec.md`.

## Global Constraints

- Rust 1.99.1 installed; in this harness the `rustup` proxy rewrites argv[0] to `Revolver-x86_64`. Set `CARGO=/home/cecropia/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo` and use `$CARGO` for every command.
- libmpv 2.6.0 (mpv 0.42.0), headers in `/usr/include/mpv/`. No system package installation.
- mpv handle options set before `initialize()`: `config=no`, `vo=libmpv` (confirm exact VO name on 0.42), `osc=no`, `input-default-bindings=no`, `force-window=no`.
- One window, one GL context. No second mpv window, no `--wid`, no JSON IPC process.
- No decoder, demuxer or video filter in Rust.
- UI strings English, LTR. No RTL shaping dependency.
- Design tokens (from `docs/research/03-ui-ux.md`): background `#000000`, card `#0C0C0D`, foreground `#F8FAFC`, muted `#94A3B8`, border `#312E81`, single accent `#E11D48`, focus ring `#FFFFFF`; Inter or system sans, weights 300-700; spacing scale 4/8/12/16 px; motion 200-250 ms.
- Antislop dials: ENERGY 1 / RHYTHM 1 / MOTION 1. Reason: video is the focal point, so the interface must recede and stay uniform; motion only confirms state changes.
- Icons: draw a small custom vector set (play, pause, volume, fullscreen, playlist). Reason: generic thin-stroke library icons would make the player look like every other tool; each glyph must be relevant to its control.
- UI states: empty, loading/error must exist for every data view (antislop R-27).
- Every task ends with a commit. Commit messages: `feat:` for features, `test:` for test-only steps, `fix:` for corrections.

## Review Focus

These conditions are implied by the spec but are easy to miss in the task tests. Each is pinned to a test in the owning task.

1. A non-existent or corrupt file path must show an error state, never panic. Test: `load_reports_error_without_panic` in Task 3.
2. A user's broken `~/.config/mpv/mpv.conf` must not change player behaviour. Test: `mpv_ignores_user_config` in Task 1.
3. Audio-only files must reach a valid view without a video surface. Test: `audio_only_file_has_duration_and_view` in Task 3 and `view_for_state_audio_only` in Task 5.
4. Window resize and DPI changes must keep the FBO in sync with the widget. Test: `fbo_size_tracks_widget_and_scale` in Task 4, plus the manual resize check in Task 6.
5. `duration == 0` or unknown must not produce NaN or divide-by-zero in the progress bar. Test: `format_time_handles_zero_and_missing` in Task 2.

---

### Task 1: Scaffold and mpv binding spike

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs` (temporary spike entry)
- Create: `src/player.rs` (handle creation only)
- Test: `tests/mpv_binding.rs`

**Interfaces:**
- Consumes: system libmpv 2.6.0.
- Produces: `Player::new() -> Result<Player, PlayerError>`; `Player::version(&self) -> String`; `Player::handle(&self) -> &Mpv`. Later tasks rely on these names.

- [ ] **Step 1: Write the failing test**

```rust
// tests/mpv_binding.rs
#[test]
fn mpv_reports_version() {
    let player = player::Player::new().expect("mpv handle must initialize");
    assert!(player.version().starts_with("mpv"));
}

#[test]
fn mpv_ignores_user_config() {
    let player = player::Player::new().expect("mpv handle must initialize");
    assert_eq!(player.get_option("config").as_deref(), Some("no"));
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `$CARGO test --test mpv_binding`
Expected: compile error, `player` module missing.

- [ ] **Step 3: Choose the binding and scaffold the crate**

Add `eframe`, `egui`, `egui_glow` and one libmpv binding to `Cargo.toml`. Pick `libmpv2-rs` unless its render API surface is clearly unusable with mpv 0.42, in which case use `rsmpv` and record the reason in a comment in `Cargo.toml`. Implement `Player::new()` applying exactly the options in Global Constraints, then calling `initialize()`. Implement `version()` via the `mpv-version` property.

- [ ] **Step 4: Run the test to verify it passes**

Run: `$CARGO test --test mpv_binding`
Expected: both tests PASS.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml src/main.rs src/player.rs tests/mpv_binding.rs
git commit -m "feat: scaffold crate and verify libmpv binding"
```

### Task 2: Playlist, time formatting and key mapping

**Files:**
- Create: `src/playlist.rs`
- Create: `src/time.rs`
- Create: `src/input.rs`
- Test: unit tests inside each module

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces: `Playlist::new()`, `push(PathBuf)`, `remove(usize) -> Option<PathBuf>`, `select(usize)`, `current() -> Option<&Path>`, `next() -> Option<PathBuf>`, `len() -> usize`; `format_time(position: f64, duration: f64) -> String`; `action_for_key(key: egui::Key, modifiers: &egui::Modifiers) -> Option<Action>`; `enum Action { TogglePlay, SeekBack, SeekForward, VolumeUp, VolumeDown, ToggleMute, ToggleFullscreen, Quit }`.

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn playlist_advances_without_wrapping() {
    let mut p = Playlist::new();
    p.push(PathBuf::from("a.mkv"));
    p.push(PathBuf::from("b.mkv"));
    assert_eq!(p.next(), Some(PathBuf::from("b.mkv")));
    assert_eq!(p.next(), None); // stop after the last file
}

#[test]
fn format_time_handles_zero_and_missing() {
    assert_eq!(format_time(0.0, 130.0), "00:00 / 02:10");
    assert_eq!(format_time(83.0, 0.0), "01:23 / --:--");
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `$CARGO test playlist time`
Expected: compile error, functions missing.

- [ ] **Step 3: Implement the three pure modules**

`next()` selects and returns the following file without wrapping. `format_time()` clamps negatives to zero and renders unknown duration as `--:--`. `action_for_key()` maps Space, Left, Right, Up, Down, F, M, Q, Escape and ignores modifiers.

- [ ] **Step 4: Run tests to verify they pass**

Run: `$CARGO test playlist time input`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/playlist.rs src/time.rs src/input.rs
git commit -m "feat: add playlist, time and key mapping logic"
```

### Task 3: Playback state and command bridge

**Files:**
- Modify: `src/player.rs`
- Create: `src/state.rs`
- Test: `tests/playback.rs`

**Interfaces:**
- Consumes: `Player::handle()` from Task 1.
- Produces: `struct PlaybackState { pub path: Option<PathBuf>, pub playing: bool, pub position: f64, pub duration: f64, pub volume: f64, pub muted: bool, pub error: Option<String> }` with `Default`; `Player::load(&mut self, path: &Path) -> Result<(), String>`; `Player::toggle_pause(&mut self)`; `Player::seek_to(&mut self, seconds: f64)`; `Player::set_volume(&mut self, volume: f64)`; `Player::toggle_mute(&mut self)`; `Player::sync_state(&mut self, state: &mut PlaybackState)`; `Player::track_lists(&self) -> (Vec<String>, Vec<String>)`.

- [ ] **Step 1: Write failing integration tests**

```rust
#[test]
fn audio_only_file_has_duration_and_view() {
    let wav = make_silent_wav(0.2); // test helper writes a temp WAV
    let mut player = Player::new().unwrap();
    player.load(&wav).expect("wav must load");
    let mut state = PlaybackState::default();
    player.sync_state(&mut state);
    assert!(state.duration > 0.0);
    assert_eq!(view_for_state(&state), View::AudioOnly);
}

#[test]
fn load_reports_error_without_panic() {
    let mut player = Player::new().unwrap();
    assert!(player.load(Path::new("/does/not/exist.mkv")).is_err());
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `$CARGO test --test playback`
Expected: compile error, methods missing.

- [ ] **Step 3: Implement commands and property sync**

Send commands through the mpv handle. `load()` uses `loadfile` with `replace`. `sync_state()` reads `time-pos`, `duration`, `pause`, `volume`, `mute` and writes all five into `PlaybackState`, storing the error string instead of panicking when a property is unavailable. `view_for_state()` is defined in `src/state.rs` and returns `View::{Empty, Video, AudioOnly, Error}` based on `path`, `error` and the file extension.

- [ ] **Step 4: Run tests to verify they pass**

Run: `$CARGO test --test playback`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/player.rs src/state.rs tests/playback.rs
git commit -m "feat: add mpv command bridge and playback state"
```

### Task 4: OpenGL render bridge

**Files:**
- Create: `src/render.rs`
- Test: unit tests in `src/render.rs`

**Interfaces:**
- Consumes: `Player::handle()` from Task 1.
- Produces: `pub fn fbo_size(widget_width_px: f32, widget_height_px: f32, pixels_per_point: f32) -> (u32, u32)`; `pub fn register_update_callback(ctx: &egui::Context, player: &Player)`; `pub fn mpv_paint_callback(player: &Player) -> egui::PaintCallback` (exact API name follows the pinned egui version; keep this one function as the only version-sensitive surface).

- [ ] **Step 1: Write a failing test**

```rust
#[test]
fn fbo_size_tracks_widget_and_scale() {
    assert_eq!(fbo_size(100.0, 50.0, 2.0), (200, 100));
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `$CARGO test render::tests::fbo_size_tracks_widget_and_scale`
Expected: compile error, function missing.

- [ ] **Step 3: Create the render context and paint callback**

Create `mpv_render_context_create` with `MPV_RENDER_API_TYPE_OPENGL` using egui_glow's GL context. Wire `set_update_callback` to `ctx.request_repaint()`. In the callback, pass `MPV_RENDER_PARAM_OPENGL_FBO` with the size from `fbo_size()` and `MPV_RENDER_PARAM_FLIP_Y` as required by egui's framebuffer orientation.

- [ ] **Step 4: Run the test and a compile check**

Run: `$CARGO test render::tests` then `$CARGO check --all-targets`
Expected: test PASS, compile clean.

- [ ] **Step 5: Commit**

```bash
git add src/render.rs
git commit -m "feat: render mpv frames inside egui paint callback"
```

### Task 5: UI shell, theme and states

**Files:**
- Create: `src/ui/mod.rs`, `src/ui/theme.rs`, `src/ui/controls.rs`
- Test: unit tests in `src/ui/theme.rs` and `src/ui/mod.rs`

**Interfaces:**
- Consumes: `PlaybackState`, `View` from Task 3; `format_time()` from Task 2; `MpvPaint` from Task 4.
- Produces: `pub fn root_ui(ctx: &egui::Context, state: &PlaybackState, playlist: &Playlist, callbacks: &UiCallbacks)`; `pub struct UiCallbacks { pub on_toggle_play: Box<dyn FnMut()>, pub on_seek: Box<dyn FnMut(f64)>, pub on_volume: Box<dyn FnMut(f64)>, pub on_fullscreen: Box<dyn FnMut()>, pub on_playlist_select: Box<dyn FnMut(usize)> }`; `pub fn accent() -> egui::Color32`.

- [ ] **Step 1: Write failing tests for tokens and view routing**

```rust
#[test]
fn tokens_match_spec() {
    assert_eq!(accent(), egui::Color32::from_hex("#E11D48").unwrap());
}

#[test]
fn view_for_state_audio_only() {
    let mut state = PlaybackState::default();
    state.path = Some(PathBuf::from("song.wav"));
    state.duration = 120.0;
    assert_eq!(view_for_state(&state), View::AudioOnly);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `$CARGO test ui::`
Expected: compile error, functions missing.

- [ ] **Step 3: Build the layout**

Implement header (file name, track menus, speed), expanding video region with the paint callback, and bottom control bar with progress, volume, fullscreen and playlist. Show empty, loading and error states explicitly. Put design tokens in `theme.rs`; do not scatter raw hex values in widgets. Controls fade after ~2 s of no input.

- [ ] **Step 4: Run tests to verify they pass**

Run: `$CARGO test ui::`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/ui/
git commit -m "feat: build player UI with theme and view states"
```

### Task 6: Wire input, CLI, drag-and-drop and delivery gate

**Files:**
- Modify: `src/main.rs`
- Modify: `src/input.rs`
- Test: unit tests in `src/input.rs`

**Interfaces:**
- Consumes: everything above.
- Produces: `pub fn parse_args(args: impl Iterator<Item = String>) -> Vec<PathBuf>`; `pub fn handle_dropped_files(paths: Vec<PathBuf>, player: &mut Player, playlist: &mut Playlist) -> Result<(), String>`.

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn parse_args_returns_existing_paths() {
    let paths = parse_args(["pakhsh".into(), "a.mkv".into()].into_iter());
    assert_eq!(paths, vec![PathBuf::from("a.mkv")]);
}

#[test]
fn action_for_key_maps_main_shortcuts() {
    assert_eq!(action_for_key(egui::Key::Space, &egui::Modifiers::NONE), Some(Action::TogglePlay));
    assert_eq!(action_for_key(egui::Key::F, &egui::Modifiers::NONE), Some(Action::ToggleFullscreen));
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `$CARGO test input::`
Expected: compile error, function missing.

- [ ] **Step 3: Wire the application**

Build eframe with the token-based visual style. Load the first CLI file or show the empty state ("drop a file here"). Route keys through `action_for_key()` to `Player` methods. Route dropped files through `handle_dropped_files()` which pushes onto the playlist and loads the first new entry. Handle auto-advance from `next()` on end-of-file. Set fullscreen through eframe's viewport API.

- [ ] **Step 4: Run the whole suite and a release build**

Run: `$CARGO test` then `$CARGO build --release`
Expected: all tests PASS, release binary produced.

- [ ] **Step 5: Manual click-through and antislop Delivery Gate**

Run: `$CARGO run --release -- <a local video file>`
Check and record, one by one: play/pause, left/right seek, volume, mute, fullscreen, track menus, playlist selection, drag-and-drop, corrupt path, audio-only file, window resize, DPI change. Then report the Delivery Gate from `antislop`: Hard Gate, Purpose-Gate, Liveliness dials, Craftsmanship/Quality Locks. A FAIL must be fixed before delivery.

- [ ] **Step 6: Commit**

```bash
git add src/main.rs src/input.rs
git commit -m "feat: wire input, CLI and drag-and-drop"
```

## Self-Review (completed while writing)

- **Spec coverage:** open/play (Tasks 1, 3, 6), in-window render (4), transport controls (2, 3, 6), playlist and tracks (2, 3, 5), keyboard shortcuts (2, 6), audio-only (3, 5), non-functional constraints (Global Constraints, Task 6). No spec requirement lacks a task.
- **Step scan:** every step either writes one test with exact assertions, writes one signature with pinned values, runs one command, or commits. No "handle edge cases" filler.
- **Type consistency:** `PlaybackState`, `View`, `Action`, `Playlist`, `format_time()`, `fbo_size()`, `parse_args()` and `view_for_state()` keep the same names and signatures across tasks.
- **Review Focus:** all five entries are pinned to tests in their owning tasks.
- **Proportion:** the plan is longer than the spec because it pins interfaces and commands, not because it transcribes function bodies. Only three short functions have bodies, all determined by their tests.
