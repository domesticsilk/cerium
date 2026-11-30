# Feature Specification: Core Player

**Status:** draft  -  research phase. **Date:** 2026-11-30

## Why

mpv is a complete player, but its interface does not match our taste. We want to keep its engine with a UI we design ourselves, without losing performance. The UI language is English, LTR.

## Scope

A single desktop window that:

1. Opens and plays a video or audio file.
2. Renders video inside that window, beneath the UI controls.
3. Provides basic controls: play/pause, seek, volume, fullscreen, close.
4. Keeps a simple playlist (add/remove/select; no persistence or reordering).
5. Selects subtitles and audio tracks through mpv.
6. Supports main keyboard shortcuts (Space, arrows, F, M, Q).

## Non-goals

- Library management, folder scanning, metadata or artwork.
- Network streaming, yt-dlp, URLs.
- A separate playback window or reliance on `--wid`.
- Advanced settings, plugins, skins or a theme engine.
- macOS/Windows support in the first release.

## User Stories

### US1  -  Open and play (P1)

As a user, I open a video file by drag-and-drop or a command-line argument and it plays.

**Acceptance criteria:**
- Video appears inside the application window, with no second window.
- Audio and video stay in sync (mpv owns sync).
- A failed open shows a short message in the UI rather than a panic.
- Audio-only files use the same window and controls; the video area shows only the title and time, without artwork.
- A native file picker is not part of the first release; the empty state says "drop a file here".

### US2  -  Playback controls (P1)

As a user, I play/pause and seek to reach the part of the film I want.

**Criteria:**
- Space toggles play/pause.
- Left/right arrows seek by mpv's configured step.
- Click and drag on the progress bar moves the position.
- Current and total time render as `01:23 / 02:10`.

### US3  -  Volume and fullscreen (P1)

As a user, I control volume and fullscreen.

**Criteria:**
- M toggles mute; scrolling or dragging the volume bar changes volume.
- F toggles fullscreen; the video is scaled without distortion (aspect ratio preserved).

### US4  -  Playlist and tracks (P1)

As a user, I play several files in sequence and switch tracks.

**Criteria:**
- The next file starts automatically when the current one ends.
- The track menu lists tracks detected by mpv.

## Non-functional requirements

- Video rendering uses the same OpenGL context as the UI.
- Idle CPU usage is near zero: repaint only when needed.
- Do not inherit the user's `~/.config/mpv/mpv.conf` (a broken example exists on this machine).
- `cargo build --release` works on CachyOS without manual system patches.

## Builder decisions (after design review)

- **Playlist is in the first release**, minimal and in-memory: add/remove/select and auto-advance, without persistence, reordering or metadata.
- **Audio-only files** get no dedicated view and no artwork; the same control bar with a simple title is enough.
- **Opening files** uses drag-and-drop plus a CLI argument. A native picker (and the `rfd` crate plus portal) is deferred; the empty state shows "drop a file here".
- **UI language is English and LTR** (explicit user decision).

## Open questions

- Which libmpv binding (`libmpv2-rs` vs `rsmpv`) works more cleanly with the render API on mpv 0.42? Needs a short spike.
