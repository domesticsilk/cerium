# Cerium — Windows port

**Status:** merged into `main` and shipped in the `v0.4.0` release; the portable build and
installer are Wine smoke-tested. A real Windows 10/11 pass is still required before the port
leaves pre-release.
**Basis:** `v0.4.0`, cross-compiled on Linux with Rust 1.100.1, Zig 0.15.2 and
cargo-zigbuild 0.25.0, then run under Wine 11.23. Wine is not Windows: every runtime claim below
still needs a pass on real hardware.

## 0. Build and install

Build the portable ZIP and the installer on Linux:

```sh
# zig, cargo-zigbuild, 7z, curl, llvm-windres, llvm-ar and makensis in PATH
scripts/build-windows.sh
```

The script downloads the pinned mpv dev archive into `target/windows-deps`, verifies its
SHA-256, cross-builds with Zig, and writes:

- `dist/cerium-0.4.0-windows-x64.zip` — 51,926,121 bytes,
  SHA-256 `315b88793334c14fb04f32950d767110222e0cbf628113ce44c61bc1a82aefdd`
- `dist/cerium-0.4.0-windows-x64-setup.exe` (when `makensis` is available) — 39,418,545 bytes,
  SHA-256 `a87e0c9fd73c361d0d8c9ba7bc82ba9e4564d4bad43fba3dbb7121eac49a5d2e`

These hashes are for the current build and change with any code or dependency update. The
portable ZIP uses normal ZIP compression (the 117 MB `libmpv-2.dll` barely compresses); the
installer uses solid LZMA.

The installer is per-user (`%LOCALAPPDATA%\Programs\Cerium`), needs no administrator rights, adds
a Start Menu shortcut and an uninstaller, and registers Cerium in Windows' Default Apps list.
Silent installs also accept `/LAUNCH` and `/WAITPID=<pid>` so the in-app updater can wait for the
running instance to exit before replacing files and relaunch Cerium afterwards.
It does not claim any extension as the default handler; choose Cerium in Settings → Apps →
Default apps. Settings live in `%APPDATA%\cerium\settings.toml`; session state and shaders live
in `%LOCALAPPDATA%\cerium\`; screenshots go to `%USERPROFILE%\Pictures\Cerium\`.

Windows decodes on the GPU with D3D11VA copy-back: the native WGL context cannot share D3D11
textures, so decoded frames are copied to system memory for the OpenGL upload. Zero-copy hardware
decoding needs an ANGLE context and is not available. The hardware-decoding selector is replaced
by a one-line explanation and the stored Linux choice is preserved but not applied.

Every mpv core starts quiet: user config, built-in Lua scripts, ytdl, OSC and default input
bindings are off, and all three cores share the same options. The thumbnail core is created on
the first seek-bar hover, decodes with one thread and is dropped after 30 s idle; 1080p/4K hover
runs on Linux rose by about 50 MB instead of 300–370 MB. `hwdec-threads` stays at its default of
four: fewer threads save a few copy-back surfaces but dropped frames at 4K60 in the Linux
control. The D3D11VA copy-back pool itself remains (about 75 MB at 1080p and 300 MB at 4K for
24 NV12 surfaces). Details and Linux measurements are in
[`evidence/2026-12-16-memory.md`](evidence/2026-12-16-memory.md).

## 1. Verdict

The stack ports. `eframe`/`egui_glow`/`winit`, the libmpv OpenGL render API over WGL, `rfd`,
`fontique` and `zbus` all compile for `x86_64-pc-windows-gnu`, and the resulting executable
opens a window, paints egui, loads a video and applies the bundled shaders under Wine.

The port is a platform-integration job — paths, power, single instance, file associations — not
a renderer rewrite. Hardware decoding needs a compromise: zero-copy D3D11 interop through the
libmpv OpenGL render API requires an ANGLE context, and this stack owns a native WGL context.
The port uses mpv's D3D11VA copy-back mode instead: the GPU decodes, frames return to system
memory, and software fallback is automatic.

## 2. What was verified

| Item | Result |
| --- | --- |
| Cross-build | `cargo zigbuild --target x86_64-pc-windows-gnu` links and produces `cerium.exe` |
| Startup | `cerium.exe --version` prints `cerium 0.4.0` |
| GL context | eframe creates a WGL display; GL 4.6 reported; egui shaders compile |
| Playback | libmpv loads a generated MP4 and reaches first playback; Wine has no D3D11VA, so `hwdec-current` falls back to `no` there |
| Shaders | 23 bundled files materialize under the state directory; the Anime4K Fast preset applies with no shader warnings |
| Shader list | `;` separates paths on Windows; `:` is parsed as part of the filename |
| Resources | `objdump -p` reports `Windows GUI`; `llvm-readobj --coff-resources` shows `ICON`, `GROUP_ICON` and `VERSIONINFO` |
| Installer | silent `/S` install creates the per-user tree, Start Menu shortcuts, uninstall key, ProgID and 22 `Capabilities\FileAssociations` entries |
| Uninstaller | silent `/S` removes the install tree, shortcuts and Cerium registry keys, and keeps `%APPDATA%\cerium` and `%LOCALAPPDATA%\cerium` user data |
| zbus | Compiles for Windows; MPRIS and single-instance log a warning and continue |
| Compile blockers | Exactly three: two `OsStrExt` uses in `mpris.rs`, one `OwnedFd` import in `inhibit.rs` |

## 3. Required changes

### 3.1 Compile fixes (P0)

`src/mpris.rs` builds a `file://` URL from a path with Unix-only byte access. Replace
`as_os_str().as_bytes()` with `as_os_str().as_encoded_bytes()` and delete the
`std::os::unix::ffi::OsStrExt` import. `as_encoded_bytes` is stable on every target and returns
the same bytes on Unix, so no `cfg` is needed.

`src/inhibit.rs` imports `zbus::zvariant::OwnedFd`, which does not exist on Windows. Keep the
D-Bus implementation under `#[cfg(unix)]` and add a Windows implementation of the same
`Inhibitor` API using `SetThreadExecutionState`:

```rust
ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED  // active
ES_CONTINUOUS                                             // released
```

Add `windows-sys` 0.61 (already in the lockfile) with the `Win32_System_Power` feature. The call
is per-thread, so keep it on the UI thread. The API stays `start()` / `set(bool)`.

`src/instance.rs` compiles on Windows but has no bus to claim. Under Wine it logs
`session bus unavailable` and the app continues, so two instances can run. Do not advertise
single-instance on Windows until it is real. The smallest real fix is a local socket
(`interprocess` 2.4, backed by a named pipe on Windows) carrying file paths as lines; a named
mutex alone would prevent a second window but could not hand files over.

### 3.2 Paths (P0)

`settings/store.rs` resolves `XDG_CONFIG_HOME`/`XDG_STATE_HOME` and falls back to `HOME`. On
Windows `HOME` is normally unset, so both paths collapse to a relative `.config\cerium` under the
current directory — observed under Wine. Use the platform directories:

| Purpose | Linux | Windows |
| --- | --- | --- |
| Settings | `$XDG_CONFIG_HOME/cerium/settings.toml` | `%APPDATA%\cerium\settings.toml` |
| Session, shaders | `$XDG_STATE_HOME/cerium/` | `%LOCALAPPDATA%\cerium\` |
| Screenshots | `$XDG_PICTURES_DIR/Cerium` | `%USERPROFILE%\Pictures\Cerium` |

Implement `cfg(unix)` / `cfg(windows)` inside the existing `xdg_base`-style helper, with
`USERPROFILE\AppData\Roaming` and `USERPROFILE\AppData\Local` as fallbacks when the environment
variables are missing. Keep the XDG tests under `cfg(unix)` and add Windows path-shape tests under
`cfg(windows)`. The settings file is small enough to roam; shaders and session state are machine
state and belong in `LocalAppData`.

`src/screenshot.rs` has the same `HOME` assumption. `%USERPROFILE%\Pictures` is the simple
version; `SHGetKnownFolderPath(FOLDERID_Pictures)` is the correct one because Pictures can be
relocated, but it is not required for the first port.

### 3.3 Shader path list (P0)

`src/player.rs` joins preset paths with `":"`. mpv uses the platform list separator: `;` on
Windows, `:` elsewhere. A direct test with the shipped `mpv.exe` confirms that `:` makes mpv
treat the whole string as one missing file. Use:

```rust
paths.join(if cfg!(windows) { ";" } else { ":" })
```

Do not use `std::env::join_paths`: it quotes entries that contain the separator, and mpv's option
parser does not strip those quotes. Add a small target-conditional unit test for the separator.

### 3.4 Desktop integration (P1)

- **Open config folder**: `Command::new("explorer").arg(&dir)` instead of `xdg-open`. Do not
  check the exit status; Explorer returns non-zero even on success.
- **Set as default player**: Windows 10/11 does not allow an application to set itself as the
  default handler silently. `xdg-mime` has no equivalent. Either hide the menu action on Windows
  or register a ProgID plus `Capabilities` in `HKCU\Software\Classes` at install time and open
  `ms-settings:defaultapps` with an explanation. A confirmation that cannot work is worse than
  no action.
- **Screenshots**: as in 3.2. `XDG_PICTURES_DIR` is Linux-only.
- **Arguments**: `std::env::args()` panics on an argument that is not valid Unicode. Windows
  paths are UTF-16 and can contain unpaired surrogates; this is rare, but a player opened from
  Explorer should not panic on a filename. `args_os` plus lossy conversion at the boundary is the
  safer shape.
- **`--x11`**: hide or reject on Windows. The current code already no-ops when `DISPLAY` is
  unset, but the flag is meaningless there.

### 3.5 Display kind and hardware decoding (P0/P1)

`src/render.rs` knows `X11`, `Wayland` and `None`. Add `Win32` with no pointer: the WGL render
context needs no native display parameter. Map `RawDisplayHandle::Windows(_)` to it and label it
`Win32`.

`RenderSession::new` currently forces `hwdec=no` whenever the display is `None`. On Windows the
reason is different: WGL cannot provide the ANGLE context that zero-copy d3d11va needs. Make the
decision explicit for `Win32`: apply `auto-copy`, which decodes with D3D11VA and copies frames
back to system memory, and log a Windows-specific line instead of “no native display handle”.

The truthful interface on Windows is to replace the hardware-decoding selector with a one-line
explanation of the copy-back mode. Keep the persisted `Hwdec` enum and do not rewrite a settings
file that came from Linux: a shared config must not lose the user's choice just because it was
opened on another platform. `VA-API`, `NVDEC` and `Vulkan` are Linux-only in this stack;
exposing them on Windows would be a control that does nothing.

`pin_supported` is currently X11-only. `WindowLevel::AlwaysOnTop` works through winit on Windows,
so include `Win32`. The same applies to restoring the outer position: Windows honours client
placement, so `apply_window_geometry(..., x11)` should take “placement supported” rather than
“is X11” and include `Win32`.

### 3.6 Build (P0)

**GNU toolchain, cross-compiled from Linux.** The verified path is Zig 0.15.2 with
cargo-zigbuild 0.24.1. Zig's linker searches for `mpv.dll`, `mpv.lib` and `libmpv.a`; it does not
find the MinGW-style `libmpv.dll.a` by the `-lmpv` name. Copy or symlink the import library to
`libmpv.a` in the native library directory (or pass the exact file), and pass
`RUSTFLAGS=-L native=<dir>`. A normal MinGW `ld` finds `libmpv.dll.a` without the rename.

Pin the mpv archive by SHA-256. The tested build is
`mpv-dev-x86_64-20261111-git-bcde6b93cc.7z`:

- archive `273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452`
- `libmpv-2.dll` `88504ee5560942a955405e99dfb5971368e4cf851321f36565bf2a667271db1b`
- `libmpv.dll.a` `bef1b89f534bc86b33135e1f04fa2d5064b9d48b5de8bc9866665bbf43def793`

**MSVC.** The dev archive ships only a GNU import library. Generate `mpv.lib` from
`libmpv-2.dll` (`gendef` + `llvm-dlltool`, or `lib.exe /def`) in the Windows build job. Do not
make the release depend on a hand-made binary that is not reproducible.

**Runtime files.** `libmpv-2.dll` (about 117 MB) must sit beside `cerium.exe`. The runtime
archive also carries `d3dcompiler_43.dll`; the OpenGL/WGL path does not appear to need it, but
test a package without it before dropping it. Ship `LICENSE` and third-party notices.

**Subsystem.** The current executable is `Windows CUI`; launching it from Explorer flashes a
console window. For release, set `windows_subsystem = "windows"` and call
`AttachConsole(ATTACH_PARENT_PROCESS)` when `--version` or `--help` is used, or keep the console
subsystem. Do not ship a GUI binary that silently swallows `--version` output.

**Icon and version metadata.** `winresource` 0.1.34 (or `tauri-winres`) writes the icon and
version resource. It needs an RC compiler (`rc.exe`, `windres`, or `llvm-rc`; this host has
`llvm-rc`, and Zig also ships `zig rc`), so it can run in either build job. Verify the resulting
`.exe` with `objdump -p` or Explorer before release.

**Tests.** The pure modules (settings, input, time, state, playlist) run on `windows-latest` with
no display. Keep the libmpv integration and render smoke tests on a machine with a real GPU; the
Wine run is a useful early signal, not evidence.

### 3.7 Packaging (P1)

- Portable ZIP: `cerium.exe`, `libmpv-2.dll`, `LICENSE`, `README`, third-party notices. This is
  the first artifact to publish; it has no installer or registry side effects.
- Installer: NSIS via `cargo-packager` 0.11.8 (it supports NSIS `.exe` output) or a small
  hand-written NSIS script. WiX/MSI is possible but heavier than the project needs.
- File associations: register a ProgID and `Capabilities` under `HKCU\Software\Classes` during
  install, then let the user confirm the default in Settings. Refresh with
  `SHChangeNotify(SHCNE_ASSOCCHANGED)`.
- SmartScreen: an unsigned executable downloaded from GitHub warns. Code signing is a release
  decision, not a port blocker.
- Licence: Cerium is GPL-3.0-or-later and the shinchiro libmpv builds are GPLv2-or-later, so
  redistribution is compatible. Ship the licences and a written offer or a link to the exact
  mpv/FFmpeg build sources.

## 4. Hardware decoding in detail

`render_gl.h` states that zero-copy Windows hardware decoding requires ANGLE. `libmpv2-rs` 7.0.1
exposes only the OpenGL render API and no D3D11 render parameters, and eframe creates a native WGL
context. There is no path from this context to zero-copy `d3d11va` interop.

The port uses `auto-copy` instead. mpv decodes with D3D11VA on the GPU and copies each frame back
to system memory, where the OpenGL renderer uploads it. This works with WGL and falls back to
software when the GPU or codec cannot decode. It is not zero-copy: expect PCIe traffic and some
CPU cost, but much less CPU decode work than software.

Consequences:

- 1080p H.264/HEVC decodes on the GPU. 4K HEVC/AV1 should improve on hardware with the matching
  decoder, but the copy-back cost limits the gain.
- `hwdec-current` reports `d3d11va-copy` when the GPU is decoding and `no` after a software
  fallback; the media information panel shows the same value.
- A future zero-copy path means ANGLE (a different GL context owned by eframe), the D3D11 render
  API (raw FFI or a libmpv2 fork), or a different video output. None of these belong in this
  port yet.

## 5. Risks and open questions

- **Wine is not Windows.** WGL, D3D, audio backends, font fallback, DPI handling, file dialogs
  and codec behaviour all differ. A real Windows 10/11 test pass is required before release.
- **RDP and VMs** often expose OpenGL 1.1. eframe needs a usable GL context; the failure mode
  should be a clear message, not a crash.
- **Custom chrome.** Cerium uses `with_decorations(false)`. On Windows, verify resize borders,
  dragging, the window shadow, Windows 11 rounded corners and Snap Layouts. Snap Layouts need a
  native `WM_NCHITTEST` answer for the maximize button; winit may not provide it for an
  undecorated window.
- **Single instance** is currently a no-op on Windows.
- **Mixed-DPI multi-monitor** geometry restore uses physical outer positions; test 100/125/150/
  200% and moving a saved window to a different monitor.
- **Long paths** over 260 characters: Rust uses wide APIs, but mpv and FFmpeg may need a `\\?\`
  prefix. Test a deep path.
- **Media keys / SMTC** do not exist without MPRIS. Optional later: `smtc` crates or a small
  Windows.Media FFI layer.
- **Antivirus and SmartScreen** on an unsigned, freshly built executable.

## 6. Implementation status

1. **Compile and run — done:** compile fixes, Windows paths, shader separator,
   `DisplayKind::Win32`, D3D11VA copy-back hwdec, cross-check. The portable ZIP plays under Wine.
2. **Desktop integration — done:** icon/version resource, GUI subsystem with console attach,
   Explorer for the config folder, Pictures path, pin and geometry, portable ZIP and NSIS
   installer. The installer is registered in Default Apps but does not seize associations; its
   silent install, launch and uninstall pass under Wine.
3. **Parity — later:** single instance with file hand-off, an explicit "Choose default apps"
   menu action, SMTC media keys, code signing.

## 7. How this was verified

- `cargo zigbuild --target x86_64-pc-windows-gnu` with Zig 0.15.2, cargo-zigbuild 0.25.0,
  Rust 1.100.1, `RUSTFLAGS=-L native=<mpv-dev-dir>`.
- `wine cerium.exe --version` prints `cerium 0.4.0` and exits 0.
- On the `v0.2.0-windows.2` build, a GUI run with a generated 640×360 H.264 MP4 reached first
  frame and first playback in about 0.7 s and 1.4 s; the test pattern, controls, timeline and
  speed indicator rendered. The 0.3.0 release session could not repeat the GUI pass because the
  Wayland compositor did not expose Wine's window; `--version` and the installer were re-verified.
- On 0.3.1, an X11 Wine session (`DISPLAY=:0`, `WAYLAND_DISPLAY` unset) played the generated
  640×360 30 fps H.264 MP4 and logged UI and render statistics. For the same file and ~19 s
  window, 0.3.0 invoked the mpv render 2677 times and spent 1921 ms in paint callbacks at
  `ui-fps 143.9`; 0.3.1 rendered 579 frames (about one per source frame) and spent 725 ms at the same
  `ui-fps 143.9`. This checks the frame-cache fix through the Windows binary under Wine; it is
  not a GPU-load measurement on real Windows hardware.
- On 0.3.2, the same X11 Wine session with the chrome faded out held `ui-fps 30.0` over 30 s
  (`render-frames` 885, `paint-ms` 492, drops unchanged), against `ui-fps 143.6–143.7` for 0.3.1.
  The Windows binary now repaints on video frames alone when the chrome is hidden.
- On 0.3.3, the Windows binary in an X11 Wine session played the 640×360 H.264 MP4 to first
  playback in 717 ms (startup first frame 158 ms) with the quiet mpv options accepted, and held
  `hwdec no` as Wine has no D3D11VA. Idle RSS of the `cerium.exe` process fell from 324–327 MB
  (33 threads) on 0.3.2 to 316–321 MB (17 threads); 1080p software-decode runs were noisy under
  Wine (0.3.2: 492–493 MB / 59 threads; 0.3.3: 476–498 MB / 43 threads), so playback memory on
  real D3D11VA hardware is not measured here.
- The same run with `shader_preset = "anime4k-fast"` and `custom_speed = 1.5` materializes all
  23 shader files, applies the preset without warnings, keeps the speed at 1× and preserves both
  settings.
- A separate `mpv.exe` run with `--glsl-shaders="<a>.glsl;<b>.glsl"` and the same command with
  `:` to confirm the separator.
- `objdump -p cerium.exe` for the subsystem and imported DLLs; `objdump -p libmpv-2.dll` for its
  runtime dependencies (including `vulkan-1.dll` and `OPENGL32.dll`).
- `llvm-readobj --coff-resources` for the icon and version resources.
- Installer, `v0.2.0-windows.2`: `wine cerium-0.2.0-windows-x64-setup.exe /S`, then checked the
  install tree, both Start Menu shortcuts, `HKCU\Software\Cerium\Capabilities\FileAssociations`
  (22 extensions), `RegisteredApplications`, the uninstall key and the ProgID. Launched the
  installed `cerium.exe` with the MP4 (first playback), then ran `uninstall.exe /S` and checked
  that the install tree, shortcuts and registry keys were gone while user data survived.
- Installer, `v0.3.0`: silent install and the installed `cerium.exe --version` were re-verified;
  the full install/launch/uninstall pass was not repeated.
- Installer, `v0.3.1`: silent install, the installed `cerium.exe --version` (`cerium 0.3.1`) and
  silent uninstall were re-verified under Wine.
- Installer, `v0.3.2`: silent install, the installed `cerium.exe --version` (`cerium 0.3.2`) and
  silent uninstall were re-verified under Wine.
- Installer, `v0.3.3`: silent install, the installed `cerium.exe --version` (`cerium 0.3.3`) and
  silent uninstall were re-verified under Wine.
- Installer, `v0.4.0`: silent install, the installed `cerium.exe --version` (`cerium 0.4.0`) and
  silent uninstall were re-verified under Wine.
- Compile errors were reproduced with plain `cargo check --target x86_64-pc-windows-gnu` before
  the spike fixes.
