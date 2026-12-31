<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/cerium/assets/cerium-lockup-dark-800.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/cerium/assets/cerium-lockup-light-800.svg">
    <img src="docs/cerium/assets/cerium-lockup-dark-800.svg" alt="Cerium" width="760" height="221">
  </picture>
</h1>

<p align="center">
  <a href="#platforms"><img src="docs/cerium/assets/badges/platform.svg" alt="Platform: Linux and Windows"></a>
  <a href="docs/cerium/08-engineering.md"><img src="docs/cerium/assets/badges/toolkit.svg" alt="Toolkit: Rust + egui"></a>
  <a href="docs/cerium/04-architecture.md"><img src="docs/cerium/assets/badges/engine.svg" alt="Engine: libmpv"></a>
  <a href="docs/cerium/03-roadmap.md"><img src="docs/cerium/assets/badges/status.svg" alt="Status: pre-1.0"></a>
  <a href="docs/cerium/02-requirements.md"><img src="docs/cerium/assets/badges/telemetry.svg" alt="Telemetry: none"></a>
  <img src="docs/cerium/assets/badges/version.svg" alt="Version: 0.4.0">
</p>

<p align="center">
  <strong>A quiet, reliable media player for Linux, with Windows in pre-release.</strong><br>
  Local files only · libmpv engine · Rust + egui interface
</p>

<p align="center">
  <sub><a href="#platforms">Platforms</a> · <a href="#highlights">Highlights</a> · <a href="#features">Features</a> · <a href="#design">Design</a> · <a href="#install">Install</a> · <a href="#build-from-source">Build</a> · <a href="#usage">Usage</a> · <a href="#files-and-state">State</a> · <a href="#status">Status</a> · <a href="#test">Test</a> · <a href="#documentation">Docs</a> · <a href="#licence">Licence</a></sub>
</p>

Cerium plays local files and stays out of the way: no library, accounts or telemetry. Its only
network request is an update check against GitHub releases, which can be turned off in Settings.
Video is drawn into the application's own OpenGL surface through libmpv, and playback state comes
from mpv events and observed properties rather than a timer guessing what the engine is doing.

Playback controls map to real mpv commands and properties, and a setting ships only with a type,
a validated range, a real apply path and a defined failure.

<p align="center">
  <img src="docs/cerium/assets/cerium-empty-state.png" alt="Cerium empty state with the brand mark and an Open file button" width="820">
  <br>
  <sub>Cerium 0.4.0, empty state</sub>
</p>

<p align="center">
  <img src="docs/cerium/assets/cerium-settings-playback.png" alt="Cerium playback settings with searchable navigation, animated toggles and the Custom speed row" width="900" height="506">
  <br>
  <sub>Playback settings, Standard level</sub>
</p>

## Platforms

Linux is the reference platform. The Windows port is pre-release and decodes with D3D11VA copy-back.

| Area | Linux | Windows (pre-release) |
| --- | --- | --- |
| Build and packaging | source build or release tarball; `packaging/linux/install.sh` installs the binary, desktop entry, hicolor icons and AppStream metadata | cross-built from Linux; portable ZIP and per-user NSIS installer |
| Display | X11 or Wayland | Win32 (WGL) |
| Hardware decoding | `auto-safe`, with the active decoder reported | D3D11VA copy-back; the selector is replaced by an explanation and a stored Linux choice is preserved but not applied |
| Always-on-top | X11; Wayland hides the control | supported |
| Media keys | MPRIS `org.mpris.MediaPlayer2.cerium` | SMTC (SystemMediaTransportControls) |
| Single instance | a second launch hands its files to the running window | a second launch hands its files to the running window |
| Screensaver | D-Bus `org.freedesktop.ScreenSaver`, logind fallback | `SetThreadExecutionState` |
| Default player | "Set as default player…" rewrites MIME associations through `xdg-mime` | the installer registers Cerium in Default Apps; choose it there |
| State | XDG config, state and cache directories | `%APPDATA%` and `%LOCALAPPDATA%` |
| Screenshots | `$XDG_PICTURES_DIR/Cerium/` (falling back to `~/Pictures/Cerium/`), configurable | the Pictures known folder's `Cerium\` (relocated folders honoured; falling back to `%USERPROFILE%\Pictures\Cerium\`), configurable |

The remaining Windows limits and the real-hardware checklist are in
[`docs/cerium/13-windows.md`](docs/cerium/13-windows.md).

## Highlights

- Plays local video and audio through libmpv, with hardware decoding on Linux and typed error
  screens when a file fails.
- Subtitles done properly: appearance, timing, ASS/SSA control and named profiles, with a live
  draggable preview.
- Searchable settings at Standard, Expert and Advanced levels, applied live, with per-row and
  section resets.
- A playlist with recents, per-file resume, chapter thumbnails and named playback profiles that
  persist between runs.
- In-app updates: check GitHub releases (including prereleases), verify the SHA-256 checksum,
  install and restart from Settings or the playlist menu.
- No library, accounts or telemetry; controls exist only when they map to real behaviour.

## Features

### Playback

- Direct libmpv rendering with hardware decoding (`auto-safe`) on Linux, the active decoder
  reported, and software fallback; the Windows port uses D3D11VA copy-back.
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
- Opening one media file queues the supported media files in its folder, naturally sorted, with
  that file selected.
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
  always-on-top on X11 and Win32; Wayland hides the control instead of shipping a dead button.
- MPRIS `org.mpris.MediaPlayer2.cerium` on Linux: play/pause/stop, next/previous, seek, position,
  volume, loop status, shuffle, metadata, Raise and Quit for desktop media widgets and media keys.
- The screensaver is inhibited while playing: `org.freedesktop.ScreenSaver` with a logind
  idle-inhibitor fallback on Linux, `SetThreadExecutionState` on Windows; released on pause, stop
  and exit.
- One window: a second launch hands its files to the running window and exits; launching with
  no files brings the running window forward. On Linux the hand-off runs over
  `org.cerium.Cerium` on the session bus.
- Playlist popup with a live file-name filter, drag-to-reorder and keyboard reordering
  (<kbd>Alt</kbd>+<kbd>↑</kbd> / <kbd>↓</kbd>); the order is saved with the session.
- “Set as default player…” on Linux, behind a confirmation; it rewrites the associations for the
  MIME types in the installed desktop entry through `xdg-mime`. The Windows installer registers
  Cerium in Default Apps and leaves the choice to you.
- Searchable settings at Standard, Expert and Advanced levels; typed schema, live apply, reset per
  row, section or everything.
- Remappable shortcuts with capture, conflict detection and per-action reset.
- AccessKit roles, labels and values on custom controls; animated controls that honour reduced
  motion; full keyboard operation.
- Vazirmatn for Persian, system font fallback for CJK and RTL-aware ordering for file names.

### Truthful by design

- A control exists only when it maps to verified behaviour; there are no placeholder buttons.
- Media information reports the actual container, codecs, renderer, hardware decoder and dropped
  frames.
- A copyable diagnostics snapshot; settings and session state under the platform's config and
  state directories, written atomically with owner-only permissions on Unix.
- Cerium collects no telemetry and sends nothing about your files or usage. Its only network
  request is the update check against GitHub, which can be disabled under Settings → Updates.

## Design

Cerium is meant to read as an instrument: quiet surfaces, one signal colour, and nothing decorative
that does not carry state.

- **Mark.** An open C with a flint-spark tick. The arc stays off-white and the tick amber on every
  palette; it is not a play triangle, a rounded square or a waveform.
- **Palette.** Warm near-black surfaces (`#0A0B0C`), one amber accent (`#D9A441`) reserved for
  state, and six bundled themes with matching accents.
- **Type.** Instrument Sans for the interface and wordmark, Vazirmatn for Persian, IBM Plex Mono
  for numbers and code, all bundled under the SIL Open Font License.
- **Voice.** Precise, calm, warm, technical: state what happened and what the control does; no
  exclamation marks or emoji in the UI.

The full rules, including clear space, minimum sizes and forbidden uses, are in
[`docs/cerium/07-branding.md`](docs/cerium/07-branding.md).

## Install

### Linux

Prebuilt x86_64 archives are attached to the
[v0.4.0 release](https://github.com/domesticsilk/cerium/releases/tag/v0.4.0). The binary needs
glibc 2.43 or newer, the system `libmpv` and OpenGL, system OpenSSL (for verified update
downloads), and an XDG Desktop Portal backend for the Open dialog. On Arch / CachyOS:

```sh
sudo pacman -S --needed mpv libglvnd openssl xdg-desktop-portal
tar xzf cerium-0.4.0-x86_64-linux-gnu.tar.gz
sha256sum -c cerium-0.4.0-x86_64-linux-gnu.tar.gz.sha256
cd cerium-0.4.0
PREFIX="$HOME/.local" ./packaging/linux/install.sh
cerium /path/to/video.mkv
```

`packaging/linux/install.sh` installs the binary, the `cerium.desktop` desktop entry, the
hicolor icons and the AppStream metadata under `PREFIX` (default `/usr/local`, so a system-wide
install is `sudo ./packaging/linux/install.sh`). It finds the binary as `./cerium` in an
extracted archive or `target/release/cerium` in a source checkout after
`cargo build --release`; point `BIN` at the binary to override that, and set `DESTDIR` to stage
an install for packaging. `PREFIX="$HOME/.local" ./packaging/linux/install.sh uninstall`
removes exactly the files it installed and leaves settings and state alone.

In-app updates on Linux replace the binary in place, so the install folder must be writable —
a per-user `PREFIX="$HOME/.local"` install is the recommended setup, with `~/.local/bin` on
`PATH` so the desktop entry can launch `cerium`. On distributions with an older glibc, build
from source below and install the same way.

### Windows (pre-release)

Prebuilt x86_64 archives are attached to the
[v0.4.0 release](https://github.com/domesticsilk/cerium/releases/tag/v0.4.0):
a portable ZIP and a per-user NSIS installer. Installation needs no administrator rights. The
installer adds a Start Menu shortcut and an uninstaller and registers Cerium in Windows' Default
Apps list without claiming any file type. Windows decodes on the GPU with D3D11VA copy-back:
frames are copied to system memory because the WGL renderer cannot share D3D11 textures.
Zero-copy decoding is not available, and the hardware-decoding selector is replaced by a one-line
explanation; a stored Linux choice is preserved but not applied. The port is Wine smoke-tested; a
real Windows 10/11 pass is still required. Limits and the checklist are in
[`docs/cerium/13-windows.md`](docs/cerium/13-windows.md); the artifacts can also be built from
source with `scripts/build-windows.sh`.

## Build from source

On Linux:

- current stable Rust;
- system `libmpv` and OpenGL;
- OpenSSL development files for HTTPS update downloads;
- an X11 or Wayland session;
- an XDG Desktop Portal backend for the Open dialog (most desktops provide one).

CachyOS / Arch:

```sh
sudo pacman -S --needed mpv libglvnd openssl xdg-desktop-portal
```

Debian / Ubuntu:

```sh
sudo apt install libmpv-dev libgl1-mesa-dev libssl-dev xdg-desktop-portal
```

Then:

```sh
cargo build --release
./target/release/cerium /path/to/video.mkv
```

To install the built binary with its desktop entry, icons and AppStream metadata, run
`PREFIX="$HOME/.local" ./packaging/linux/install.sh` from the checkout (see
[Install](#linux)).

`RUST_LOG=cerium=debug` enables debug logging. Without a file argument the player opens empty and
accepts dropped files.

### Windows

Windows is cross-built from Linux with Zig and needs `zig`, `cargo-zigbuild`, `7z`, `llvm-windres`,
`llvm-ar` and, for the installer, `makensis`:

```sh
scripts/build-windows.sh
```

The script verifies a pinned mpv archive by SHA-256 and writes the portable ZIP and the installer
to `dist/`. Installation is described under [Install](#windows-pre-release); the platform limits
and checklist are in [`docs/cerium/13-windows.md`](docs/cerium/13-windows.md).

## Usage

```text
cerium [options] [files…]

  -h, --help       show help and exit
  -V, --version    show the version and exit
      --fullscreen start fullscreen
      --no-resume  do not restore the saved position
      --x11        use the X11 backend (enables always-on-top under XWayland)
```

On Linux, `--x11` unsets `WAYLAND_DISPLAY` when `DISPLAY` is set and is ignored otherwise; it is
ignored on Windows. Always-on-top is offered on X11 and Win32; native Wayland does not expose a
window-level protocol that winit can set.

Multiple paths form a playlist. Default shortcuts:

| Action | Keys | Action | Keys |
| --- | --- | --- | --- |
| Play / pause | <kbd>Space</kbd> | Stop | <kbd>S</kbd> |
| Seek | <kbd>←</kbd> / <kbd>→</kbd> | Fine seek (1 s) | <kbd>Shift</kbd>+<kbd>←</kbd> / <kbd>→</kbd> |
| Volume | <kbd>↑</kbd> / <kbd>↓</kbd> | Mute | <kbd>M</kbd> |
| Fullscreen | <kbd>F</kbd> | Leave fullscreen | <kbd>Esc</kbd> |
| Previous / next chapter | <kbd>Ctrl</kbd>+<kbd>←</kbd> / <kbd>→</kbd> | Frame step | <kbd>.</kbd> / <kbd>,</kbd> |
| Speed down / up | <kbd>[</kbd> / <kbd>]</kbd> | Reset speed | <kbd>Backspace</kbd> |
| Toggle 1× / custom speed | <kbd>Shift</kbd>+<kbd>Backspace</kbd> | | |
| Loop | <kbd>L</kbd> | Shuffle | <kbd>Shift</kbd>+<kbd>S</kbd> |
| Playlist item up / down | <kbd>Alt</kbd>+<kbd>↑</kbd> / <kbd>↓</kbd> | | |
| Subtitles | <kbd>V</kbd> | Rotate 90° right | <kbd>R</kbd> |
| A–B loop: set A / B | <kbd>Shift</kbd>+<kbd>[</kbd> / <kbd>Shift</kbd>+<kbd>]</kbd> | Flip horizontal / vertical | <kbd>Shift</kbd>+<kbd>H</kbd> / <kbd>V</kbd> |
| Screenshot | <kbd>Ctrl</kbd>+<kbd>S</kbd> | Media information | <kbd>I</kbd> |
| Subtitle delay earlier / later | <kbd>Alt</kbd>+<kbd>←</kbd> / <kbd>→</kbd> | Audio delay earlier / later | <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>←</kbd> / <kbd>→</kbd> |
| Open file | <kbd>Ctrl</kbd>+<kbd>O</kbd> | Shortcut editor | <kbd>Ctrl</kbd>+<kbd>,</kbd> |
| Picture adjustments | <kbd>P</kbd> | Quit | <kbd>Q</kbd> |

The custom speed defaults to 1.5× and is set under Settings → Playback; the toggle switches between
1× and that value. Bindings can be remapped in the shortcut editor; reserved keys stay fixed. The
full reference is in [`docs/cerium/05-settings.md`](docs/cerium/05-settings.md#9-shortcut-schema).

## Files and state

| What | Linux | Windows |
| --- | --- | --- |
| Preferences | `$XDG_CONFIG_HOME/cerium/settings.toml` (default `~/.config/cerium/`) | `%APPDATA%\cerium\settings.toml` |
| Session | `$XDG_STATE_HOME/cerium/session.toml` (recents, resume, per-file delays, playlist, geometry) | `%LOCALAPPDATA%\cerium\session.toml` |
| Shaders and cache | `$XDG_CACHE_HOME/cerium/` (reserved) | `%LOCALAPPDATA%\cerium\` (bundled shaders are extracted here) |

Writes are debounced and atomic, with the previous settings file kept as `.bak`. A corrupt or
invalid file falls back to defaults with a visible warning instead of a crash.

## Status

Cerium is pre-1.0. The playback, track, subtitle, settings, theme and diagnostics scope is
implemented. What remains before 1.0:

- release packaging: ship the desktop entry, hicolor icons, MIME associations and AppStream
  metadata (in `packaging/linux/`) in the release tarball, and a PKGBUILD for Arch/CachyOS;
- a human usability gate and a screen-reader pass;
- performance and soak evidence on real GPU hardware, including display pacing.

A pre-1.0 x86_64 binary is attached to the
[v0.4.0 release](https://github.com/domesticsilk/cerium/releases/tag/v0.4.0); building from source
is still the recommended path. Linux is the reference platform; the Windows port is pre-release
and decodes with D3D11VA copy-back. Network streams, a media library, plugins and HDR passthrough
are deliberately out of 1.0.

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
[egui/eframe](https://github.com/emilk/egui) for the interface. On Linux it links against the
system libmpv and FFmpeg rather than bundling them. The Windows portable ZIP and installer bundle
`libmpv-2.dll` from the pinned shinchiro build; the licence split and source pointers are in
[`packaging/windows/THIRD-PARTY.txt`](packaging/windows/THIRD-PARTY.txt). Instrument Sans,
Vazirmatn and IBM Plex Mono are bundled under the SIL Open Font License.
