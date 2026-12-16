# Cerium — Linux integration and compatibility

**Status:** proposed, for approval.
**Target:** CachyOS/Arch first, then one Debian/Fedora base. X11 and native Wayland. No Flatpak in
1.0.

## 1. Desktop entry

Installed as `cerium.desktop`:

```ini
[Desktop Entry]
Type=Application
Name=Cerium
GenericName=Media Player
Comment=Play local video and audio
Exec=cerium %F
Icon=cerium
Terminal=false
Categories=AudioVideo;Player;Video;Audio;
MimeType=video/mp4;video/x-matroska;video/webm;video/x-msvideo;video/quicktime;video/mpeg;video/mp2t;video/ogg;video/x-flv;video/3gpp;video/x-ms-wmv;audio/mpeg;audio/flac;audio/ogg;audio/opus;audio/mp4;audio/x-m4a;audio/aac;audio/wav;audio/x-wav;audio/x-ms-wma;
Keywords=video;audio;player;film;movie;music;mpv;
StartupWMClass=cerium
StartupNotify=true
```

Rules:

- `%F` accepts multiple local files; URLs are not supported in 1.0 and must not be advertised.
- `StartupWMClass` must match the actual X11 `WM_CLASS`. With eframe, set
  `ViewportBuilder::with_app_id("cerium")` for Wayland and verify `xprop WM_CLASS` on X11; adjust
  the desktop file to the measured value, not the other way around.
- `StartupNotify=true` only if the startup id is handled; verify on KDE and GNOME. If it causes a
  stuck cursor, set it to `false`.
- No desktop actions (new window, open recent) in 1.0. A second launch hands its files to the
  running window over `org.cerium.Cerium` and exits.
- `DBusActivatable` is not set; the session-bus service is only the single-instance hand-off.
- “Set as default player…” runs `xdg-mime default` for the MIME types in the installed desktop
  entry; without `xdg-utils` or an installed entry the action reports an error instead of guessing.
- The desktop file name and the AppStream id must agree. Two options:
  - simple `cerium.desktop` + `cerium.metainfo.xml` for a distro package;
  - reverse-DNS `io.github.<owner>.Cerium.desktop` + matching id for Flathub/AppStream catalogs.
  Decide when the repository/domain exists. **Open question.**

## 2. AppStream metainfo

Installed as `cerium.metainfo.xml` (or the reverse-DNS name). Minimum:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>cerium</id>
  <name>Cerium</name>
  <summary>Play local video and audio</summary>
  <description>
    <p>Cerium is a Linux media player built on mpv's playback engine.</p>
  </description>
  <launchable type="desktop-id">cerium.desktop</launchable>
  <provides>
    <binary>cerium</binary>
  </provides>
  <categories>
    <category>AudioVideo</category>
    <category>Player</category>
  </categories>
  <url type="homepage">https://example.invalid/cerium</url>
  <developer id="io.github.example">
    <name>Cerium contributors</name>
  </developer>
  <releases>
    <release version="1.0.0" date="2026-12-01"/>
  </releases>
</component>
```

The URL and developer id are placeholders and must be replaced before packaging. Screenshots are
required for a store listing; they are produced after the UI exists, not invented now. Validate
with `appstreamcli validate --no-net`.

## 3. Icons

- Install under `/usr/share/icons/hicolor/<size>x<size>/apps/cerium.png` for 16, 24, 32, 48, 64,
  128, 256, 512, plus `scalable/apps/cerium.svg`.
- The app icon is a rounded square that fills the nominal size; the transparent corners are part
  of the icon. Do not add an extra margin.
- A symbolic monochrome icon is not required in 1.0; if added, use `cerium-symbolic.svg` with
  `currentColor` and the mark only, no background.
- Validate lookup with `gtk-launch cerium` or the desktop environment's launcher; check
  `xdg-icon-resource` after install.

## 4. XDG directories

| Purpose | Variable | Fallback | Contents |
| --- | --- | --- | --- |
| Settings | `XDG_CONFIG_HOME` | `~/.config` | `cerium/settings.toml` |
| State | `XDG_STATE_HOME` | `~/.local/state` | `cerium/session.toml`, crash files |
| Cache | `XDG_CACHE_HOME` | `~/.cache` | `cerium/` (empty in 1.0) |
| Pictures | `XDG_PICTURES_DIR` | `~/Pictures` | `Cerium/` screenshots |
| Runtime | `XDG_RUNTIME_DIR` | required | Not used by Cerium; single instance runs on the session bus |

Rules:

- Never write to `$HOME` root, the current working directory, or the install prefix.
- Create directories with `0700`; settings files with `0600`.
- If `XDG_*` is relative, ignore it and use the fallback (the spec requires absolute paths).
- Do not follow a symlinked settings file outside the config dir without a warning; a symlink is
  allowed for dotfile users but the target is logged at debug level.
- `--config <path>` is a developer/debug flag only if added; 1.0 uses the XDG location.

## 5. File opening

Paths come from:

1. The XDG desktop portal file picker (`org.freedesktop.portal.FileChooser`) through `rfd` with
   the portal backend. This is the only picker on Wayland.
2. Drag and drop (`winit::WindowEvent::DroppedFile` on X11; the Wayland data device on Wayland),
   including multiple files.
3. CLI arguments.

No custom file browser, no recent-files database independent of the session file, no network
URLs.

### Drag and drop

- Accept regular files and symlinks to regular files. Directories are rejected with “Folders
  can't be opened yet. Drop a file.” (folder scanning is P3).
- Percent-encoded URIs are decoded correctly; non-UTF-8 paths are passed as bytes where the
  platform allows, otherwise rejected with a clear message.
- Dropping a file while one is playing replaces playback and queues the rest; the previous file's
  resume position is saved first.
- A drop of an unsupported/corrupt file does not clear the current playlist until it is clear the
  file cannot be opened.

### CLI

```
cerium [OPTIONS] [FILE…]
  --fullscreen        start in fullscreen
  --no-resume         ignore the saved position for this launch
  --x11               use the X11 backend (unsets WAYLAND_DISPLAY when DISPLAY exists)
  --help              print usage and exit 0
  --version           print version and exit 0
```

- Unknown options print usage to stderr and exit 2; no silent swallowing.
- Multiple files become the playlist in argument order; the first is played.
- A single media file queues the supported media files in its directory, sorted naturally by
  name, with that file selected. An M3U/M3U8 argument expands its entries and is not scanned.
- `--` ends option parsing, so a file named `--weird.mkv` is openable.
- No `--mpv-option` passthrough in 1.0; it would bypass validation.

## 6. Display servers

Both backends share the frameless layout and a 360 × 260 minimum window; the settings page
temporarily raises the floor to 640 × 400 and grows the window if it is smaller.

### Wayland (primary)

- Native winit Wayland; `with_app_id("cerium")` sets the app id used by the compositor and the
  desktop file association.
- Frameless (`decorations = false`), rounded corners drawn by the app. The compositor may add its
  own shadow or not; Cerium does not rely on it.
- Client-side positioning is not available. Do not restore window position; restore size and
  maximized state.
- Fractional scaling comes from the compositor; egui receives the scale factor and the video
  target uses physical pixels. Test 100%, 125%, 150%, 200%.
- Drag-and-drop on Wayland does not come from winit 0.30, which eframe still pins; the app
  attaches `guth-wayland-dnd` to the window's `wl_display` and accepts `text/uri-list`. Verify on
  KDE Plasma and GNOME. Clipboard text still goes through egui/arboard.
- The XDG portal is the file picker. A missing portal is an error with a fallback only if a
  GTK file chooser is available; do not silently do nothing.
- Always-on-top is not exposed by winit's Wayland backend. The pin control is absent on Wayland;
  it is not drawn disabled and no window-level request is sent.
- Hardware decode: pass `wl_display` to the render context. Without it, VAAPI on Intel fails to
  initialise in the render path even though `mpv --vo=gpu` works.

### X11

- Native winit X11; GLX or EGL chosen by glutin/eframe. Test both Intel and NVIDIA.
- Frameless windows can be moved by the app's drag handler; edge resize uses
  `ViewportCommand::BeginResize` or a manual resize fallback.
- Save window position only if `window.remember_geometry` is on and the position is on a current
  monitor; clamp off-screen positions.
- Compositing is assumed for the rounded mask; without a compositor the corners show the window
  background. Acceptable and documented.
- `WM_CLASS` must match the desktop file; verify with `xprop`.
- Always-on-top uses `ViewportCommand::WindowLevel(AlwaysOnTop)` and is offered only here. The pin
  sits left of minimize; its active state is session-only and is not persisted.
- Hardware decode: pass `X11_DISPLAY` (a `Display*`). If winit exposes Xcb, obtain an Xlib display
  with `xcb_connect_to_display_with_xcb_display` or use an independent connection; the display
  must outlive the render context.

### XWayland

Not a target. If the user runs the binary under XWayland, it behaves as X11 with the limitations
above. Always-on-top needs the X11 backend, so launch with `--x11`; without the flag the binary
would otherwise negotiate native Wayland and hide the pin. Native Wayland is preferred and is what
the package should launch.

## 7. Audio

| Backend | Support | Notes |
| --- | --- | --- |
| PipeWire | Primary on modern desktops | Through mpv's PipeWire/Pulse output; device list is live |
| PulseAudio | Supported | Through the Pulse output |
| ALSA | Supported | Direct hardware; `audio-exclusive` may be required for bit-perfect |
| JACK | Not a target | mpv may expose it; do not test or claim it in 1.0 |

- `audio-device=auto` is the default. The device list comes from mpv's `audio-device-list`; the
  selected device is stored by name and falls back to `auto` if it disappears.
- Device hotplug: subscribe to mpv's audio device list changes if available, otherwise refresh on
  menu open and on `AudioReconfig`; a removed active device shows a toast and falls back.
- Volume is mpv's software volume (0–100 default, 130 max when unlocked). No ReplayGain by
  default; it is an Expert setting.
- Channel layouts: `auto-safe` by default; downmix normalization is Advanced and off by default.
- Exclusive mode bypasses the sound server; the UI warns that other apps may lose audio.
- No custom DSP, equalizer, or visualizer in 1.0.

## 8. GPU and hardware decoding

| Vendor | Linux API | Expectation | Notes |
| --- | --- | --- | --- |
| Intel iGPU | VAAPI via EGL | Work when libva and the driver are present; display handle required | Test UHD 620/630 and newer |
| AMD | VAAPI via Mesa | Work with `radeonsi`; display handle required | Test on an AMD APU/dGPU |
| NVIDIA proprietary | NVDEC via GLX/EGL | `nvdec-copy` likely; zero-copy depends on driver/GL interop | Test RTX 40 laptop hybrid |
| NVIDIA nouveau | Varies | Treat as unknown; fall back to software | Do not claim |
| Software | FFmpeg | Always available | The reference fallback |

- Default `hwdec=auto-safe`. The UI shows `hwdec-current`, not the request.
- Hybrid graphics: the app does not force a GPU. `DRI_PRIME` and NVIDIA environment variables are
  user/driver concerns; diagnostics records the renderer string.
- A failed decoder must not break playback: mpv falls back, the UI reports “Using software
  decoding”, and the file continues.
- 10-bit, HDR, and Dolby Vision are decoded but output as tone-mapped SDR in 1.0. HDR passthrough
  is P2 and requires a verified render path.
- Deinterlacing `auto` is enabled by default; hardware deinterlacing depends on the decoder.

## 9. Session, power and hotplug

| Event | Behaviour |
| --- | --- |
| Monitor hotplug | Repaint; recreate target if the window size changed; do not keep a target for a removed monitor |
| Scale change | Recreate target at the next paint; UI reflows |
| Audio device removed | Fall back to `auto`, toast; stored choice kept for when it returns |
| Suspend/resume | On resume, request repaint, re-check audio device, resume playback where mpv left it; if the render context is lost, show a recoverable error |
| GPU reset / driver loss | Render call fails; show “Video rendering stopped” with details; offer reload; do not crash |
| Screensaver | Inhibit during playback is P2; until then, the desktop may blank during a long film |
| Power profile | No special handling; hardware decode reduces CPU |

## 10. Packaging

### Arch/CachyOS

`PKGBUILD` (sketch; real file at implementation time):

```bash
pkgname=cerium
pkgver=1.0.0
pkgrel=1
pkgdesc="A precise Linux media player built on mpv"
arch=('x86_64' 'aarch64')
url="https://example.invalid/cerium"
license=('GPL-3.0-or-later')
depends=('mpv' 'hicolor-icon-theme')
optdepends=('xdg-desktop-portal: file picker on Wayland')
makedepends=('cargo' 'rust')
source=("$pkgname-$pkgver.tar.gz")
sha256sums=('SKIP')
```

- Arch's `mpv` package provides `libmpv.so=2-64`; depend on `mpv`, not on a separate libmpv
  package that does not exist on Arch.
- `cargo build --release --locked`, install the binary, desktop file, metainfo, icons, licence,
  notices, and font licences.
- Use `--offline` with vendored crates only if the packaging policy requires it; document the
  vendor checksum update.
- Do not strip symbols twice; the release profile already strips.
- Test in a clean chroot, not in the developer's home.

### Debian/Fedora

- Debian: `libmpv2`, `libmpv-dev` for building, `libegl1`, `libgl1`, `libx11-6`,
  `libwayland-client0`, `xdg-desktop-portal`, fonts. Version names may change; verify.
- Fedora: `mpv-libs`, `mpv-libs-devel`, `mesa-libEGL`, `libX11`, `wayland-devel` at build time.
- The binary must not bundle libmpv or FFmpeg; link the system library.
- Rust crates are vendored or fetched at build time per distro policy.

### Flatpak

Deferred to 1.1. A Flatpak needs the mpv/FFmpeg extension or a bundled libmpv, GPU access, portal
file chooser, and a sandbox-compatible config path. It is a packaging project, not a manifest
checkbox.

## 11. Licence and distribution

- `libmpv` and FFmpeg on Arch are `GPL-2.0-or-later AND LGPL-2.1-or-later`; a GPL-compatible
  application licence is required for the default build.
- Chosen: **GPL-3.0-or-later** for Cerium. It is compatible with the GPL/LGPL components and
  with the OFL fonts (which remain under the OFL).
- Ship `LICENSE`, `NOTICE` with libmpv/FFmpeg/egui/font attributions, and the OFL text for both
  fonts.
- Do not use a more permissive licence unless the libmpv build is confirmed LGPL-only; that is a
  distribution-specific legal question, not a default.
- The brand assets have their own licence proposal (CC BY-ND 4.0); see
  [07-branding.md](07-branding.md).

## 12. Compatibility matrix

Fill every cell with a measurement or “not tested”; do not infer.

| System | Session | GPU | Scale | Audio | hwdec | Result |
| --- | --- | --- | --- | --- | --- | --- |
| CachyOS | KDE Wayland | Intel UHD + RTX 4050 | 100% | PipeWire | TBD | Reference machine |
| CachyOS | KDE Wayland | Intel UHD | 125% | PipeWire | TBD | |
| CachyOS | KDE Wayland | NVIDIA RTX 4050 | 150% | PipeWire | TBD | Hybrid; verify PRIME |
| CachyOS | KDE X11 | Intel UHD | 100% | PulseAudio | TBD | |
| Arch | GNOME Wayland | AMD | 100% | PipeWire | TBD | |
| Fedora | GNOME Wayland | Intel | 200% | PipeWire | TBD | |
| Debian | X11 | NVIDIA proprietary | 100% | ALSA | TBD | |
| Any | Xvfb + llvmpipe | software GL | 100% | null | no | CI render smoke |

For each: startup time, idle CPU/RSS, 1080p60 CPU/drops, 4K30 CPU/drops, seek latency, resize
behaviour, fullscreen, monitor hotplug, suspend/resume, audio device switch, error file.

## 13. Known limitations in 1.0

- No native window shadow on Linux frameless windows; the hairline is the edge.
- No window position restore on Wayland.
- No HDR passthrough, ICC profile handling, or Dolby Vision output.
- The screensaver is inhibited while playing through `org.freedesktop.ScreenSaver`, with a logind
  fallback; MPRIS and the single-instance hand-off are available on the session bus.
- No Flatpak in 1.0; source/PKGBUILD first.
- Hardware decoding depends on driver/display-handle support; software fallback is always
  available.
- No network playback, no yt-dlp, no library, no plugins.
- English-only UI.

These are stated in the README and About, not discovered by users.
