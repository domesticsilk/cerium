<p align="center">
  <img src="docs/cerium/assets/cerium-readme-banner.png" alt="Cerium" width="760">
</p>

<p align="center">
  <a href="docs/cerium/09-linux.md"><img src="docs/cerium/assets/badges/platform.svg" alt="Platform: Linux"></a>
  <a href="docs/cerium/08-engineering.md"><img src="docs/cerium/assets/badges/toolkit.svg" alt="Toolkit: Rust + egui"></a>
  <a href="docs/cerium/04-architecture.md"><img src="docs/cerium/assets/badges/engine.svg" alt="Engine: libmpv"></a>
  <a href="docs/cerium/03-roadmap.md"><img src="docs/cerium/assets/badges/status.svg" alt="Status: pre-1.0"></a>
  <a href="docs/cerium/02-requirements.md"><img src="docs/cerium/assets/badges/telemetry.svg" alt="Telemetry: none"></a>
  <img src="docs/cerium/assets/badges/version.svg" alt="Version: 0.2.0">
</p>

<p align="center">
  <strong>A quiet, reliable media player for Linux.</strong><br>
  Local files only · libmpv engine · Rust + egui interface
</p>

Cerium plays local files and stays out of the way: no library, accounts, telemetry or network
requests. Video is drawn into the application's own OpenGL surface through libmpv, and playback
state comes from mpv events and observed properties rather than a timer guessing what the engine
is doing.

Playback controls map to real mpv commands and properties, and a setting ships only with a type,
a validated range, a real apply path and a defined failure. The identity follows the same rule:
warm near-black, one amber accent reserved for state, and a mark that is an open C with a
flint-spark tick.

<p align="center">
  <img src="docs/cerium/assets/cerium-empty-state.png" alt="Cerium empty state with the brand mark and an Open file button" width="820">
  <br>
  <sub>Cerium 0.2.0, empty state</sub>
</p>

## Features

### Playback

- Direct libmpv rendering with hardware decoding (`auto-safe`), the active decoder reported, and
  software fallback.
- Asynchronous loading; typed error screens with details, a next action and a copy button.
- Play, pause, stop and replay; frame stepping forward and backward.
- Speed from 0.25× to 4× with pitch correction; loop off, file or playlist, plus shuffle, always visible.
- Seek bar with chapter markers and frame thumbnails on hover; the previous thumbnail stays visible
  and blurs while the next one loads.
- Chapters list and previous/next chapter, with the current title in the chrome.
- A–B loop with markers on the seek bar; setting B jumps back to A and starts looping.
- Audio and subtitle delay from -10 s to +10 s, persisted per file.
- External audio for the current video; it appears in the track list as a real external track and
  is dropped when the next file loads.
- Rotate 90° and flip horizontally or vertically, with aspect-ratio and crop presets from the
  Video menu.
- Picture adjustments: zoom, brightness, contrast, saturation, gamma and hue from the Video menu.
- Anime shader presets (Anime4K Fast/HQ/Ultra and FSRCNNX Anime) from mpv-anime-build, applied
  live to the current file from Settings, the Video right-click menu or the playlist menu.
- Named playback profiles: save speed, loop, shuffle, subtitle style and picture adjustments together,
  then apply or delete them from the app menu.
- Screenshots of the current frame, subtitles included, with a configurable folder and PNG, JPEG
  or WebP output.
- Playlist with auto-advance, per-file resume, recent files, and remembered window geometry.
- M3U/M3U8 playlists open from the file picker, command line or drag-and-drop; export from the
  playlist menu.
- Embedded album art for audio files, with the normal transport and seek behaviour.

### Tracks and subtitles

- Embedded and sidecar subtitle tracks, audio track selection including "no audio", and preferred
  language selection.
- Audio output device picker built from the devices mpv reports, with automatic fallback.
- Subtitle visibility, track and language selection, auto-load and fallback rules, SDH filtering,
  encoding and timing repair.
- Full subtitle appearance applied live: scale, font and size, bold/italic, spacing, text, outline
  and background colours with opacity, outline size, border style, padding, margins and alignment.
- ASS/SSA control: keep, scale, force or strip the file's styling; embedded fonts, margins,
  justification and comma-separated style overrides.
- Named subtitle profiles for the complete appearance and position, with apply, rename, duplicate,
  delete and reset, plus an approximate live preview you can drag to position.
- Subtitle settings use two columns on wide windows and a single column when narrow, with the
  preview pinned above.
- Audio-only layout with no empty video surface.

### Interface

- Six dark themes with matching accents, plus a custom accent clamped to readable contrast.
- Frameless window with drag, edge and corner resize, fullscreen, HiDPI scaling, and a layout that
  stays usable down to 360 × 260.
- Right-click menu for playback, audio and subtitle tracks, fullscreen, Settings and About. Pin
  always-on-top on X11; Wayland hides the control instead of shipping a dead button.
- MPRIS `org.mpris.MediaPlayer2.cerium`: play/pause/stop, next/previous, seek, position, volume,
  loop status, shuffle, metadata, Raise and Quit for desktop media widgets and media keys.
- The screensaver is inhibited while playing through `org.freedesktop.ScreenSaver`, falling back
  to the logind idle inhibitor; released on pause, stop and exit.
- One window: a second launch hands its files to the running window over `org.cerium.Cerium` and
  exits; launching with no files brings the running window forward.
- Playlist popup with a live file-name filter, drag-to-reorder and keyboard reordering
  (<kbd>Alt</kbd>+<kbd>↑</kbd> / <kbd>↓</kbd>); the order is saved with the session.
- “Set as default player…” in the app menu, behind a confirmation; it rewrites the associations for
  the MIME types in the installed desktop entry through `xdg-mime`.
- Searchable settings at Standard, Expert and Advanced levels; typed schema, live apply, reset per
  row, section or everything.
- Remappable shortcuts with capture, conflict detection and per-action reset.
- AccessKit roles, labels and values on custom controls; animated controls that honour reduced
  motion; full keyboard operation.
- System font fallback for CJK and RTL-aware ordering for file names.

### Truthful by design

- A control exists only when it maps to verified behaviour; there are no placeholder buttons.
- Media information reports the actual container, codecs, renderer, hardware decoder and dropped
  frames.
- A copyable diagnostics snapshot; settings and session state under XDG paths, written atomically
  with `0600` permissions.
- Cerium makes no network requests and collects no telemetry.

## Install

Prebuilt x86_64 archives are attached to the
[v0.2.0 release](https://github.com/domesticsilk/cerium/releases/tag/v0.2.0). The binary needs
glibc 2.43 or newer, the system `libmpv` and OpenGL, and an XDG Desktop Portal backend for the Open
dialog. On Arch / CachyOS:

```sh
sudo pacman -S --needed mpv libglvnd xdg-desktop-portal
tar xzf cerium-0.2.0-x86_64-linux-gnu.tar.gz
sha256sum -c cerium-0.2.0-x86_64-linux-gnu.tar.gz.sha256
install -Dm755 cerium-0.2.0/cerium ~/.local/bin/cerium
cerium /path/to/video.mkv
```

The archive does not install a desktop entry or icons yet; launch `cerium` from a terminal until
packaging lands. On distributions with an older glibc, or for a system-wide install, build from
source below.

## Build from source

Requirements:

- current stable Rust;
- system `libmpv` and OpenGL;
- an X11 or Wayland session;
- an XDG Desktop Portal backend for the Open dialog (most desktops provide one).

CachyOS / Arch:

```sh
sudo pacman -S --needed mpv libglvnd xdg-desktop-portal
```

Debian / Ubuntu:

```sh
sudo apt install libmpv-dev libgl1-mesa-dev xdg-desktop-portal
```

Then:

```sh
cargo build --release
./target/release/cerium /path/to/video.mkv
```

`RUST_LOG=cerium=debug` enables debug logging. Without a file argument the player opens empty and
accepts dropped files.

### Windows

The Windows port is built from Linux with Zig and packages a per-user NSIS installer. It needs
`zig`, `cargo-zigbuild`, `7z`, `llvm-windres`, `llvm-ar` and, for the installer, `makensis`:

```sh
scripts/build-windows.sh
```

Artifacts land in `dist/`: a portable ZIP and `cerium-0.2.0-windows-x64-setup.exe`. The installer
does not require administrator rights and registers Cerium in Windows' Default Apps list. Windows
decodes in software in this port; see [`docs/cerium/13-windows.md`](docs/cerium/13-windows.md)
for the limits and the real-hardware test checklist.

## Usage

```text
cerium [options] [files…]

  -h, --help       show help and exit
  -V, --version    show the version and exit
      --fullscreen start fullscreen
      --no-resume  do not restore the saved position
      --x11        use the X11 backend (enables always-on-top under XWayland)
```

`--x11` unsets `WAYLAND_DISPLAY` when `DISPLAY` is set and is ignored otherwise. Always-on-top is
offered only on X11; native Wayland does not expose a window-level protocol that winit can set.

Multiple paths form a playlist. Default shortcuts:

| Action | Keys | Action | Keys |
| --- | --- | --- | --- |
| Play / pause | <kbd>Space</kbd> | Stop | <kbd>S</kbd> |
| Seek | <kbd>←</kbd> / <kbd>→</kbd> | Fine seek (1 s) | <kbd>Shift</kbd>+<kbd>←</kbd> / <kbd>→</kbd> |
| Volume | <kbd>↑</kbd> / <kbd>↓</kbd> | Mute | <kbd>M</kbd> |
| Fullscreen | <kbd>F</kbd> | Leave fullscreen | <kbd>Esc</kbd> |
| Previous / next chapter | <kbd>Ctrl</kbd>+<kbd>←</kbd> / <kbd>→</kbd> | Frame step | <kbd>.</kbd> / <kbd>,</kbd> |
| Speed down / up | <kbd>[</kbd> / <kbd>]</kbd> | Reset speed | <kbd>Backspace</kbd> |
| Loop | <kbd>L</kbd> | Shuffle | <kbd>Shift</kbd>+<kbd>S</kbd> |
| Playlist item up / down | <kbd>Alt</kbd>+<kbd>↑</kbd> / <kbd>↓</kbd> | | |
| Subtitles | <kbd>V</kbd> | Rotate 90° right | <kbd>R</kbd> |
| A–B loop: set A / B | <kbd>Shift</kbd>+<kbd>[</kbd> / <kbd>Shift</kbd>+<kbd>]</kbd> | Flip horizontal / vertical | <kbd>Shift</kbd>+<kbd>H</kbd> / <kbd>V</kbd> |
| Screenshot | <kbd>Ctrl</kbd>+<kbd>S</kbd> | Media information | <kbd>I</kbd> |
| Subtitle delay earlier / later | <kbd>Alt</kbd>+<kbd>←</kbd> / <kbd>→</kbd> | Audio delay earlier / later | <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>←</kbd> / <kbd>→</kbd> |
| Open file | <kbd>Ctrl</kbd>+<kbd>O</kbd> | Shortcut editor | <kbd>Ctrl</kbd>+<kbd>,</kbd> |
| Picture adjustments | <kbd>P</kbd> | Quit | <kbd>Q</kbd> |

Bindings can be remapped in the shortcut editor; reserved keys stay fixed. The full reference is in
[`docs/cerium/05-settings.md`](docs/cerium/05-settings.md#9-shortcut-schema).

## Files and state

| What | Where |
| --- | --- |
| Preferences | `$XDG_CONFIG_HOME/cerium/settings.toml` (default `~/.config/cerium/`) |
| Session | `$XDG_STATE_HOME/cerium/session.toml` (recents, resume, per-file delays, playlist, geometry) |
| Cache | `$XDG_CACHE_HOME/cerium/` (reserved) |

Writes are debounced and atomic, with the previous settings file kept as `.bak`. A corrupt or
invalid file falls back to defaults with a visible warning instead of a crash.

## Status

Cerium is pre-1.0. The playback, track, subtitle, settings, theme and diagnostics scope is
implemented. What remains before 1.0:

- release packaging: desktop entry, hicolor icons, MIME associations, AppStream metadata and a
  PKGBUILD for Arch/CachyOS;
- a human usability gate and a screen-reader pass;
- performance and soak evidence on real GPU hardware, including display pacing.

A pre-1.0 x86_64 binary is attached to the
[v0.2.0 release](https://github.com/domesticsilk/cerium/releases/tag/v0.2.0); building from source
is still the recommended path. Linux is the reference platform; the Windows port is pre-release
and decodes in software. Network streams, a media library, plugins and HDR passthrough are
deliberately out of 1.0.

## Test

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The suite needs `libmpv` but no display server. It covers the settings schema and migration, mpv
binding, playback state machine and generated media fixtures, and the thumbnail worker. Runtime
evidence from the reference machine is recorded under
[`docs/cerium/evidence/`](docs/cerium/evidence/).

## Documentation

| Document | Purpose |
| --- | --- |
| [`docs/cerium/README.md`](docs/cerium/README.md) | Index of the specification set |
| [`01-vision.md`](docs/cerium/01-vision.md) | What Cerium is for, and what it refuses to be |
| [`02-requirements.md`](docs/cerium/02-requirements.md) | Scope and P0–P3 priorities |
| [`03-roadmap.md`](docs/cerium/03-roadmap.md) | Milestones, gates and risks |
| [`04-architecture.md`](docs/cerium/04-architecture.md) | Rendering ownership, threading, lifecycle |
| [`05-settings.md`](docs/cerium/05-settings.md) | Typed settings schema and storage |
| [`06-ui-ux.md`](docs/cerium/06-ui-ux.md) | Design system, screens, interaction, accessibility |
| [`07-branding.md`](docs/cerium/07-branding.md) | Mark, palette and typography |
| [`08-engineering.md`](docs/cerium/08-engineering.md) | Standards, dependencies, build policy |
| [`09-linux.md`](docs/cerium/09-linux.md) | Desktop integration and compatibility |
| [`10-adr.md`](docs/cerium/10-adr.md) | Architecture decision records |
| [`11-errors.md`](docs/cerium/11-errors.md) | Error taxonomy and recovery |
| [`12-testing.md`](docs/cerium/12-testing.md) | Test matrix and evidence rules |
| [`13-windows.md`](docs/cerium/13-windows.md) | Windows port: build, installer, platform limits |

## Licence

Cerium is free software under the **GNU General Public License, version 3 or later**
(GPL-3.0-or-later). The full text is in [`LICENSE`](LICENSE). Third-party components, theme
palette credits, bundled fonts and assets are recorded in [`NOTICE`](NOTICE).

Cerium is built on [libmpv](https://mpv.io) and FFmpeg, with
[egui/eframe](https://github.com/emilk/egui) for the interface. It links against the system libmpv
and FFmpeg rather than bundling them. Instrument Sans and IBM Plex Mono are bundled under the SIL
Open Font License.
