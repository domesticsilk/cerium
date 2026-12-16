# Cerium — requirements

**Status:** draft for approval.
**Scope:** Cerium 1.0 for Linux, plus the P2/P3 boundary.

## How to read this document

- **P0** — foundation. Not a user-facing release by itself, but 1.0 cannot ship without it.
- **P1** — Cerium 1.0.
- **P2** — Cerium 1.1, after 1.0 is stable.
- **P3** — explored, not scheduled. Do not design UI around it yet.
- **Must / Should / May** follow RFC 2119 intent.

A requirement is only “done” when it has a test or a documented manual verification. Settings
requirements are expanded in [05-settings.md](05-settings.md); this document defines behaviour,
not every control.

## P0 — foundation

| ID | Requirement | Why it blocks 1.0 |
| --- | --- | --- |
| P0-01 | Replace the render-context `transmute`/raw-pointer callback with an owner that keeps the mpv core alive, exposes a live flag, and frees the context and FBO on the GL thread from `App::on_exit`. | Current code can use freed memory; a crash in a player is not shippable. |
| P0-02 | Pass the native display handle to the render context (`X11_DISPLAY` or `WL_DISPLAY`) and enable hardware decoding with a proven fallback. | Software decode costs most of a core at 1080p60 and blocks the “performance first” promise. |
| P0-03 | Make loading asynchronous: command, loading state, `file-loaded`/`end-file` completion, timeout, cancellation. No blocking poll on the UI thread. | A one-second freeze on every slow file is unacceptable. |
| P0-04 | Drive playback state from events/properties, not per-frame polling; classify audio-only from the loaded track list, not the extension. | Correctness and CPU cost; audio-only `.mp4` is a real case. |
| P0-05 | Add a real error boundary: no `expect` on libmpv/GL init, typed errors, user message, detail, copy, retry/open another. | A malformed file must not panic. |
| P0-06 | Implement frameless window controls, edge/corner resize, click-through correctness, and maximized/fullscreen corner behaviour. | A mouse-only user currently cannot resize or close the window reliably. |
| P0-07 | Add the typed settings/session store (load, validate, migrate, atomic save) before any settings UI. | Every later feature depends on state that survives a restart. |
| P0-08 | Establish CI and a real test harness: fmt, clippy, unit/playback tests, headless render smoke, desktop-file validation, dependency/license audit. | The current 22 tests do not touch the render path. |
| P0-09 | Cargo hygiene: remove unused `libc`, disable eframe’s unused default `wgpu` feature, add release profile, metadata, license and notices. | Build size, legal distribution, reproducibility. |
| P0-10 | Measure the baseline: startup, idle, 1080p60/4K frame drops, memory, seek latency, resize leaks. Record results in the repo. | Performance claims without measurement are guesses. |

## P1 — Cerium 1.0 functional requirements

### Playback

| ID | Requirement | Priority | Notes |
| --- | --- | --- | --- |
| PLY-01 | Open one or more local files through the system file picker, drag-and-drop, or CLI. Opening a single media file queues the supported media files in its directory, sorted naturally by name, with the opened file selected; multiple paths and playlists keep their order. | P1 | `rfd`/XDG portal for the picker; no custom file browser. Directory scan is non-recursive and skips hidden files and playlist files. |
| PLY-02 | Play, pause, stop, and replay. At end of file, advance to the next playlist item when autoplay is on; otherwise keep the last frame and offer replay. | P1 | Uses `keep-open` and end-file events; no position-threshold guessing. |
| PLY-03 | Seek by click/drag on the progress bar, by keyboard step, and to the start/end. Show a time preview while scrubbing. | P1 | Defaults: 5 s step; Shift = 1 s. |
| PLY-04 | Volume 0–100 by default, 0–130 when the user unlocks it; mute; keyboard step; persist the level. | P1 | Unmute on volume-up; never surprise-unmute on startup. |
| PLY-05 | Speed from 0.25× to 4× in defined steps, with pitch correction; reset to 1×. | P1 | Speed is session state; it resets on a new file unless the user enables “keep speed” (P2). |
| PLY-06 | Frame step forward and backward; stepping pauses playback. | P1 | Uses mpv `frame-step`/`frame-back-step`; no frame-accurate guarantee beyond mpv. |
| PLY-07 | Loop off, file, or playlist. Loop state is visible in the UI. | P1 | Maps to `loop-file`/`loop-playlist`; no hidden loop. |
| PLY-08 | Chapters: list, display markers on the seek bar, previous/next Chapter, current chapter title in the chrome. | P1 | Skip gracefully when a file has no chapters. |
| PLY-09 | Audio track selection, including “no audio”; remember the preferred language. | P1 | Track list from mpv; no guessed labels. |
| PLY-10 | Subtitle track selection, off, external subtitle auto-load and search paths, preferred language and fallback rules, forced and audio-matching preferences, SDH filtering, visibility, scale, position, alignment, colours, font, bold/italic, spacing, outline/box, margins, ASS override, embedded fonts, ASS margins/justification/style overrides, timing repair, rendering hinting/shaper/margins, and named subtitle profiles. | P1 | Standard covers size, position, background opacity and delay; the rest are Expert or Advanced. The preview is approximate; mpv owns font rendering and ASS layout. |
| PLY-11 | Resume the last position per file; show a recent list; clear history. | P1 | Key by canonical path + size + mtime; ignore if the file changed. |
| PLY-12 | Choose the audio output device from the devices mpv reports; fall back to automatic on failure. | P1 | PipeWire/Pulse/ALSA devices; list is live. |
| PLY-13 | Show media information: container, codecs, resolution, frame rate, duration, tracks, current hardware decoder, renderer. | P1 | Read-only; copyable; no fake graphs. |
| PLY-14 | Classify errors (not found, permission, unsupported, decode, audio device, renderer, settings) and offer a next action. | P1 | No raw libmpv error as the primary message. |
| PLY-15 | Hardware decoding on by default when available, with automatic software fallback and a visible current state. | P1 | `auto-safe`; display handle required; never claim a decoder that is not active. |
| PLY-16 | A-B loop. | P2 | Session state; markers on the seek bar. |
| PLY-17 | Screenshots to a configured directory, with format choice and a confirmation toast. | P2 | `screenshot-to-file`; no silent overwrite. |
| PLY-18 | Subtitle and audio delay adjustment, persisted per file. | P2 | Session controls in 1.0 may expose subtitle delay without persistence. |
| PLY-19 | Shuffle. | P2 | Does not reorder the visible playlist permanently. |
| PLY-20 | External audio file loading. | P2 | Expert setting; no fake “audio track” entry. |
| PLY-21 | Named playback profiles: save and apply speed, loop, shuffle, subtitle style and picture adjustments together. | P2 | Stored in `settings.toml`; up to 20 profiles; no per-file delays or track choices. Playback profiles keep the legacy subtitle subset; `[[subtitle_profiles]]` captures the full style separately. |

### Window and display

| ID | Requirement | Priority | Notes |
| --- | --- | --- | --- |
| WIN-01 | Frameless window with drag, edge/corner resize, minimize, maximize/restore, close, and double-click-title maximize; the layout stays usable down to 360 × 260. | P1 | Custom line icons, no macOS traffic lights. Settings temporarily raises the floor to 640 × 400. |
| WIN-02 | Fullscreen toggle; `Esc` exits fullscreen, never quits the app. | P1 | `F` and the button; F11 may be an optional secondary binding. |
| WIN-03 | Always-on-top toggle on X11. | P1 | `ViewportCommand::WindowLevel`; hidden on Wayland where the backend cannot set it. `--x11` provides it under XWayland. |
| WIN-04 | Remember window size, maximized state and (on X11 where supported) position. | P1 | Do not fight the compositor on Wayland. |
| WIN-05 | Correct HiDPI and fractional scaling; the video render target is always in physical pixels. | P1 | Recreate the target on scale/size change; test 100/125/150/200%. |
| WIN-06 | Multi-monitor: open on the active monitor, fullscreen on the current monitor, survive monitor hotplug. | P1 | No monitor picker in 1.0. |
| WIN-07 | Auto-hide chrome and cursor after a delay while playing; reveal on pointer/keyboard; keep visible when paused, errored or in a menu. | P1 | Respect reduced motion. |
| WIN-08 | Inhibit the screensaver during playback. | P2 | D-Bus `org.freedesktop.ScreenSaver`/systemd; release on pause/exit. |
| WIN-09 | Choose the fullscreen monitor. | P2 | Only if the platform exposes it reliably. |

### Playlist and history

| ID | Requirement | Priority | Notes |
| --- | --- | --- | --- |
| PL-01 | Add, remove, select, clear; auto-advance; show current item and count. | P1 | Removing the current item must select and load the next sensible item or stop cleanly. |
| PL-02 | Persist the playlist and current index for the next session. | P1 | Paths only; no copied media. |
| PL-03 | Reorder by drag or keyboard. | P2 | Accessible alternative required. |
| PL-04 | Search/filter the playlist. | P2 | Keyboard-first; no global library search in 1.0. |
| PL-05 | Multi-select and batch remove. | P2 | Not needed for a first release. |
| HIS-01 | Recent files list, capped and clearable. | P1 | Empty state and app menu. |
| HIS-02 | Per-file resume position, duration, last played. | P1 | Atomic store; debounced writes; skip very short files. |
| HIS-03 | Per-file audio/subtitle/delay memory. | P2 | 1.0 remembers language preference, not every per-file choice. |

### Settings and shortcuts

| ID | Requirement | Priority | Notes |
| --- | --- | --- | --- |
| SET-01 | A typed settings registry with key, type, default, range, apply mode, level, label, description and validation. | P1 | Single source for UI and docs; see [05-settings.md](05-settings.md). |
| SET-02 | Standard, Expert and Advanced levels. Advanced is curated, not a raw property dump. | P1 | No fake controls; unsupported controls are hidden or disabled with a reason. |
| SET-03 | Apply live, next-file, or restart; show pending/restart state; revert the UI if an apply fails. | P1 | Never display a value that the engine did not accept. |
| SET-04 | Persist to XDG config with schema version, validation, migration, atomic writes and a 0600 mode. | P1 | Corrupt file → defaults + visible warning, not a crash. |
| SET-05 | Search settings; reset one row, a section, or everything. | P1 | Reset-all requires confirmation. |
| SET-06 | A settings page with no OK/Cancel for live values; autosave; explicit restart banner for restart-only values. | P1 | No fake Apply button. |
| SHT-01 | Default keymap for all core actions; shortcuts work only when focus is appropriate. | P1 | No shortcuts while typing in a text field. |
| SHT-02 | Shortcut editor with capture, conflict detection, per-action reset and reset-all. | P1 | Reserved keys documented. |
| SHT-03 | Persist keybindings; reject duplicate bindings and reserved combinations. | P1 | Display using the current keyboard layout where possible. |

### Interface and accessibility

| ID | Requirement | Priority | Notes |
| --- | --- | --- | --- |
| UI-01 | States: empty, loading, video, audio-only, error, drop target, playlist, settings, about. | P1 | Each has a defined layout, copy, focus target and escape path. |
| UI-02 | A design system with tokens, components, focus/hover/active/disabled states, and motion rules. | P1 | See [06-ui-ux.md](06-ui-ux.md). |
| UI-03 | Reduced-motion setting; no essential information conveyed only by animation. | P1 | No bouncing or parallax. |
| UI-04 | Keyboard-only operation of every action; visible focus ring; logical tab order. | P1 | Test a full session without a pointer. |
| UI-05 | AccessKit roles, names and values for every custom control; screen-reader labels. | P1 | Custom-painted controls must be registered, not just drawn. |
| UI-06 | Context menu on the video with the actions that make sense there. | P1 | Play/pause, stop, open, tracks, fullscreen, always on top (X11), settings, shortcuts, about. Scrolls rather than overflowing a small window. |
| UI-07 | About page with version, libmpv/FFmpeg versions, license, credits and “Copy diagnostics”. | P1 | No external links required. |
| UI-08 | Settings search and section navigation. | P1 | Search results show the level badge. |
| UI-09 | Error state with expandable details and “Copy details”. | P1 | Technical detail is available, not forced. |

### Integration and diagnostics

| ID | Requirement | Priority | Notes |
| --- | --- | --- | --- |
| INT-01 | Resolve XDG config/state/cache/pictures directories correctly; no files in `$HOME` root. | P1 | `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`. |
| INT-02 | Install a desktop entry, hicolor icon (including 16/32/48/256), MIME associations and AppStream metadata. | P1 | Validate with `desktop-file-validate` and `appstreamcli`. |
| INT-03 | CLI: `cerium [files…]`, `--help`, `--version`, `--fullscreen`, `--no-resume`; unknown options fail with usage. | P1 | No silent flag swallowing. |
| INT-04 | “Set as default player” action with a clear confirmation. | P2 | Never silently hijack associations. |
| INT-05 | Single-instance: open files in the running window. | P2 | D-Bus/portal; Wayland-friendly. |
| INT-06 | MPRIS: metadata, play/pause/next/previous/seek, position. | P2 | Desktop media widgets. |
| INT-07 | Media key handling (play/pause, next, previous). | P2 | Where the desktop exposes it; no global shortcut grab. |
| INT-08 | Use the XDG desktop portal file picker on Wayland; graceful fallback. | P1 | `rfd` is acceptable if it uses the portal. |
| DIA-01 | Local logs with levels; no telemetry; paths only at debug level. | P1 | `log` + `env_logger`; file logging in P2. |
| DIA-02 | A diagnostics snapshot: version, renderer, GL, display server, scale, hwdec, codecs, dropped frames. | P1 | Copyable text; no upload. |
| DIA-03 | Cerium's only network request is a user-configurable update check against GitHub releases (prereleases included, SHA-256 verified before install): no telemetry, accounts, URL opening or remote metadata. | P1 | `src/update.rs`; `[updates] auto_check` defaults to true and can be disabled in Settings; libmpv may be built with network support, but Cerium does not expose URL opening. |
| DIA-04 | Local crash report written on panic, offered on next start. | P2 | No automatic upload. |

## P2 — Cerium 1.1

- MPRIS, media keys, single instance, screensaver inhibit, default-player action.
- Screenshots, A-B loop, subtitle/audio delay persistence, shuffle.
- Playlist reorder and search, batch operations.
- HDR/ICC investigation, display-sync modes, renderer diagnostics.
- File logging, local crash report, settings import/export.
- Flatpak and a second distribution package.
- Optional tray? Not planned; do not add without a user need.

## P3 — later or never

- Library: folder scanning, metadata, artwork, search, smart collections.
- Network streams/URLs, yt-dlp, DLNA, casting.
- Plugins, scripting, a skin engine or theme marketplace.
- Multi-window, video wall, editing, conversion.
- Windows/macOS. Linux is the product, not a stepping stone.
- Any cloud sync, account, telemetry, or “AI” feature.

A P3 item can be promoted only by a new decision record and a scope review. It cannot leak into
1.0 through a “small” settings toggle.

## Non-functional requirements

### Performance budgets (reference machine)

| Metric | Budget | Measurement |
| --- | --- | --- |
| Window visible after launch | < 400 ms | Timestamp from process start to first presented frame. |
| First video frame, local 1080p H.264 | < 1.2 s | From open to first `file-loaded` frame. |
| UI thread block during open | < 50 ms | No synchronous wait for duration. |
| Idle CPU (window open, no file) | < 1% of one core | 60 s sample after settle. |
| Idle RSS | < 250 MB | After settle. |
| 1080p60 H.264 with hwdec | < 15% of one core; zero dropped frames over 10 min | App + mpv threads. |
| 4K30 H.264 with hwdec | < 35% of one core; zero dropped frames where the GPU supports it | Reference iGPU/dGPU. |
| 1080p60 software fallback | Playable on the reference CPU; document drops | No promise of zero drops at 4K software. |
| Render callback | < 4 ms at 1080p, < 8 ms at 4K | GPU timer or frame-time log. |
| Seek feedback | < 16 ms visual; < 200 ms typical seek | Local file, keyframe-dependent. |
| Resize | No flicker; target recreated without leaks; < 50 ms per resize step | Drag-resize 200 times. |
| Memory stability | ±5% over a 1 h loop; no growth over 100 resizes/file switches | RSS sampling. |

Budgets are targets for 1.0, not measured claims. The audit baseline is software decode; P0-02
must change it before these numbers mean anything.

### Reliability

- 8-hour soak: playlist of mixed codecs, repeated seeks, pause/resume, fullscreen toggles,
  window resizes, track switches, monitor hotplug, suspend/resume, audio-device change.
- 1,000 seeks and 100 file switches without a crash, leak, or stuck state.
- Failed open, unsupported codec, missing file, permission error, corrupt settings, missing
  audio device, failed GL context, and failed hwdec all produce a defined state.
- Closing during load, during seek, and during fullscreen exits cleanly.
- No panic reachable from user input, a malformed local file, or a corrupt config.

### Accessibility

- WCAG 2.2 AA where it applies to a desktop app: 4.5:1 text contrast, 3:1 non-text UI,
  visible focus, no colour-only status.
- Full keyboard operation; focus is never trapped; Escape always has a defined dismiss action.
- AccessKit roles/names/values for every custom control; tested with a screen reader where
  possible (Orca on GNOME/KDE).
- Motion can be reduced; no flashing; no auto-playing animation that cannot be stopped.
- Text scaling up to 200% without clipped essential controls; the layout reflows.

### Security and privacy

- No telemetry, accounts, or remote content. The only network access is the update check
  against GitHub releases, which can be disabled under Settings → Updates; downloaded updates
  are verified by SHA-256 before installation.
- No shell execution. If an external command is ever needed, use an argument vector, never a
  shell string.
- Treat file paths and metadata as untrusted; never interpolate them into commands or logs at
  info level.
- Settings/history are local, mode 0600; clear-history is real deletion.
- No unsafe deserialization; TOML parsed into typed structs; size limits.
- Dependency audit and license checks in CI.

### Maintainability

- `unsafe` is confined to FFI/render/platform boundaries, each block with a `SAFETY` comment and
  a test or stress scenario. No `transmute` without an ADR-level justification.
- The UI, player and settings modules have clear ownership; no global mutable state beyond the
  egui temp store.
- A new setting requires: schema entry, default, validation, apply path, UI row, docs, test.
- A new shortcut requires: action enum, default, conflict check, editor row, docs, test.
- Dependencies are few and justified in the ADR/engineering doc; no async runtime in 1.0.

## 1.0 acceptance criteria

A release candidate is Cerium 1.0 only when all of the following are true:

1. A video and an audio file open through the picker, drag-and-drop, and CLI; video has no
   second window; the window title and app identity are Cerium.
2. Play, pause, seek, volume, mute, speed, frame step, loop, chapters, track selection, subtitle
   visibility/style basics, playlist, recent and resume all work from the keyboard and pointer.
3. Hardware decoding is active on at least one tested GPU path and falls back cleanly; the
   diagnostics panel reports the truth.
4. The window can be moved, resized from every edge/corner, minimized, maximized, restored,
   fullscreened and closed with the mouse; Escape never quits.
5. Settings are typed, validated, persisted, searchable, resettable, and honest about apply
   modes; a corrupt file produces defaults plus a warning.
6. The full keyboard-only session passes; focus is visible; custom controls expose AccessKit
   labels.
7. The error matrix passes; no panic path from malformed files or config.
8. The performance budgets are measured and recorded on the reference machine; no unbounded
   memory growth in the soak.
9. `cargo fmt --check`, clippy with warnings denied, all tests, release build, desktop-file and
   AppStream validation pass in CI.
10. The license, third-party notices, icon, desktop entry and AppStream metadata are present.

## Assumptions and open questions

- **Assumption:** libmpv 0.42 is representative of the 1.0 target; the app will capability-check
  options at runtime and state a minimum mpv version in the packaging docs.
- **Assumption:** the XDG portal file picker is available on the tested Wayland desktops; a
  fallback is required.
- **Open:** name clearance. The project licence is GPL-3.0-or-later.
- **Open:** whether 1.0 ships as a source build/PKGBUILD only or also as a Flatpak; Flatpak is P2.
- **Open:** the exact minimum mpv/FFmpeg versions; test on Arch/CachyOS first, then one Debian
  or Fedora base.
- **Open:** whether “keep speed across files” belongs in 1.0; currently P2 to avoid surprise.

## Traceability

The settings keys behind these requirements are listed in [05-settings.md](05-settings.md).
The architecture that satisfies the P0 requirements is in [04-architecture.md](04-architecture.md).
The release sequence is in [03-roadmap.md](03-roadmap.md).
