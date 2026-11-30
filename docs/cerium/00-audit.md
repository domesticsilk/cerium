# Cerium — repository audit

**Status:** draft for approval.
**Baseline:** `pakhsh` branch `core-player`, commit `c8112f9`, working tree clean at audit start.
**Method:** read every source file, test, manifest and existing document; checked the installed
libmpv 0.42 headers and the crate sources for `libmpv2` 7.0.1, `eframe` 0.37, `egui_glow` 0.37;
re-ran formatting, all tests, and the release build; measured the current binary on this machine.
**Not done:** no product code was changed, no `Cargo.toml` change was made, and no interactive
QA of every popup, drag or resize path was performed.

## Verdict

The repository contains a credible **core prototype**, not a product. The central architectural
bet — a Rust/egui window that renders libmpv video through the libmpv OpenGL render API — is
sound and should be kept. The implementation around that bet has four defects that must be fixed
before feature work, and the product layer (settings, sessions, file opening, window controls,
accessibility, desktop integration) is largely absent.

| Question | Answer |
| --- | --- |
| Is the render architecture viable? | Yes. It is the right foundation for this brief. |
| Is it correct today? | Not yet. The render context lifetime is unsound, hardware decoding is off, and loading blocks the UI. |
| Is it a product? | No. It is a playable single-window prototype with a narrow happy path. |
| Should Cerium replace the stack? | No. Replace the unsafe plumbing and build the product layer on top. |
| Is the documentation accurate? | No. The README still says no code exists. See “Documentation drift”. |

## What is actually implemented

| Area | State | Evidence | Notes |
| --- | --- | --- | --- |
| libmpv embedded rendering | Implemented | `src/render.rs:115-200` | One `mpv_render_context`, offscreen RGBA8 FBO, blit to egui's target. |
| Video in the app window | Implemented | `src/ui/mod.rs:103-107`, `src/main.rs:185-202` | No second window, no `--wid`. |
| Frameless window | Implemented | `src/main.rs:294-310` | 1280×720 default, 640×400 minimum, no decorations. |
| Rounded window mask and hairline | Implemented | `src/ui/mod.rs:386-439` | 12 px corner mask drawn as triangles; 1 px border. |
| Drag title bar / double-click maximize | Implemented | `src/ui/mod.rs:198-217` | `StartDrag`, `ViewportCommand::Maximized`. No edge resize. |
| Fullscreen | Implemented | `src/main.rs:48-49,204-207`; `src/ui/mod.rs:198-227` | `F` toggles; border/mask removed in fullscreen. |
| Play/pause | Implemented | `src/player.rs:65-77`; `src/ui/controls.rs:52-95` | Center control, Space, click on video; replay at EOF. |
| Seek bar | Implemented | `src/ui/controls.rs:214-305` | Click/drag, hover time bubble, 5 s keyboard step. |
| Volume and mute | Implemented | `src/player.rs:84-96`; `src/ui/controls.rs:307-371` | Drag/scroll over bar, `M`, unmute on volume-up. |
| Time display | Implemented | `src/time.rs`; `src/ui/controls.rs:118-153` | `MM:SS` only; no hours. |
| In-memory playlist | Implemented | `src/playlist.rs`; `src/ui/controls.rs:433-496` | Add, remove, select; popup when more than one item. |
| Auto-advance at end | Implemented | `src/main.rs:163-176` | Polls position vs duration; no loop, no persistence. |
| Audio and subtitle track menus | Implemented | `src/player.rs:141-181`; `src/ui/controls.rs:395-431` | Track labels are `id: title`; subtitles can be off. |
| Audio-only view | Implemented | `src/state.rs:26-43`; `src/ui/mod.rs:179-187,258-280` | Static waveform, title, “Audio file”; no metadata or artwork. |
| Empty / error / drop states | Implemented | `src/ui/mod.rs:282-381` | Error has no details or recovery action besides another drop. |
| Auto-hiding chrome | Implemented | `src/ui/mod.rs:26-81` | 2.2 s idle; stays visible when paused/error/menu; cursor hides. |
| Drag and drop | Implemented | `src/input.rs:12-28`; `src/main.rs:250-263` | Adds all dropped files, plays the first. |
| CLI paths | Partial | `src/input.rs:5-10`; `src/main.rs:64-68,126` | Only the first path is played; the rest are dropped. Unknown flags are silently ignored. |
| Keyboard shortcuts | Implemented | `src/input.rs:43-59`; `src/main.rs:209-248` | Space, arrows, M, F, Esc, Q; any modifier disables shortcuts. |
| Tests | Implemented, thin | `tests/`, `src/**/tests` | 22 tests: 15 unit + 2 libmpv + 5 playback. All pass. |
| Formatting / release build | Passing | `cargo fmt --check`; `cargo build --release` | Build is 29 MB; 8 clippy warnings in the library. |

### Measured baseline

Machine: CachyOS, kernel `7.3.6-3-cachyos`, KDE Plasma on Wayland, Intel i7-13620H, Intel UHD
iGPU + NVIDIA RTX 4050 Laptop, 16 GB RAM. Rust 1.100.1. mpv 0.42.0, libmpv ABI 2.6.0,
libplacebo 7.387.0.

| Scenario | CPU (one core = 100%) | RSS | Threads | Notes |
| --- | --- | --- | --- | --- |
| Idle, no file | 0% | 214 MB | 21 | Good idle behaviour; repaint is event-driven. |
| 1080p60 H.264, software decode | ~61% | 358 MB | 42 | Synthetic `testsrc2` clip; hwdec not requested by the app. |
| 4K30 H.264, software decode | ~67% | 691 MB | 42 | Synthetic clip; memory after a few seconds of playback. |

These are baseline observations, not benchmarks. Hardware decoding was not active in the app,
because `Player::new` never sets `hwdec` and libmpv therefore stays at its default `no`. A CLI
probe with `--hwdec=auto --vo=null` selected `nvdec-copy` on this hybrid machine; zero-copy
VAAPI/NVDEC still has to be validated with a real GL context and the required display handle.

## Fragile or incomplete implementation

### 1. Render lifetime is unsound

`src/render.rs:130` transmutes `RenderContext<'_>` to `RenderContext<'static>`, and
`src/render.rs:145-147` casts the context to `usize` and back to a reference inside a
`Send + Sync` paint callback. The safety comment says the context is stored after the player
and is therefore dropped first. That is true only for the current field declaration order in
`PakhshApp` (`render` before `player`), and it does not protect against a queued paint callback
running after the context is freed. `Drop` also deletes GL objects without guaranteeing that the
GL context is current or that the player still exists. This is the highest-severity defect.

The fix is not a small edit: the render context needs a dedicated owner that keeps the mpv core
alive, an explicit `shutdown` on the GL thread from `App::on_exit`, a live flag checked by the
callback, and no raw pointer in the callback. See [04-architecture.md](04-architecture.md) and
ADR-004.

### 2. Hardware decoding is disabled

`src/player.rs:16-23` sets `config=no`, `vo=libmpv`, `osc=no`, `input-default-bindings=no`,
`force-window=no` — but not `hwdec`. The libmpv default is `no`, so every frame is software
decoded. On Intel/Linux, `render_gl.h` also requires the native display to be passed to the
render context (`MPV_RENDER_PARAM_X11_DISPLAY` or `MPV_RENDER_PARAM_WL_DISPLAY`) for hardware
decoding interop. `src/render.rs:122-128` passes only API type and GL init params. The binding
does expose `RenderParam::X11Display` and `RenderParam::WaylandDisplay`, so this is fixable
without changing crates.

This is a P0 performance defect, not a “nice to have”: it is the difference between a player
that idles at a few percent and one that spends most of a core on 1080p60.

### 3. File loading blocks the UI thread

`src/player.rs:46-63` sends `loadfile` and then polls `duration` every 10 ms for up to one
second. On a slow file, a network mount, or a malformed container, the UI freezes. The correct
model is: send the command, show a loading state, and let the `file-loaded` / `end-file` events
complete the transaction. This also makes “cancel open” possible later.

### 4. State and track classification are polled and guessed

`src/player.rs:113-139` reads `path`, `time-pos`, `duration`, `pause`, `eof-reached`, `volume`,
`mute`, `track-list/count`, `aid` and `sid` every frame. Track lists are rebuilt only when
`(path, count)` changes, which is a reasonable cache, but the design is still polling. More
importantly, `src/state.rs:26-43` decides audio-only by an extension allowlist
(`wav/mp3/flac/aac/ogg/m4a/opus`). An audio-only `.mp4`, `.webm`, `.mkv`, `.m4b` or `.wma` is
treated as video; a video file with an audio extension is treated as audio. The source of truth
must be the loaded track list, specifically whether there is a real video track (album art must
not count).

### 5. Error handling is incomplete

- `src/main.rs:61` calls `Player::new().expect(...)`. A failed libmpv initialization panics
  instead of showing an error screen.
- `src/player.rs:102-107` compares the end-file reason to the literal `4`.
- `src/render.rs:49,72` uses `expect` for GL object creation.
- `src/render.rs:164-170` prints a render failure once to stderr and continues.
- `src/ui/mod.rs:306-346` shows a generic error with no detail, retry, copy, or “open another”.

### 6. Window controls and interaction are incomplete

The window is frameless but has no minimize, maximize/restore or close buttons, and no edge or
corner resize handles. A mouse-only user cannot resize or close the window normally. `Esc`
currently exits fullscreen and then closes the window; accidental exit is easy. The video click
area (`src/ui/mod.rs:165-178`) overlaps the seek/volume controls and may toggle playback when a
control is clicked; this needs a hit-test test and a single interaction model. Rounded corners
remain when maximized because `root_ui` only receives `fullscreen`.

`with_has_shadow(true)` is a macOS/Windows option; on Linux it does nothing. The current window
therefore has a 1 px border and no native drop shadow. That is an acceptable design choice, but
it must be stated, not assumed.

### 7. Typography depends on the local machine

`src/ui/theme.rs:68-137` loads SF Pro from `~/.local/share/fonts` and falls back to internal
family names such as `"Ubuntu-Light"` and `"Hack"`. SF Pro is not redistributable with Cerium,
and the fallback names are not a guaranteed contract. The product needs a bundled, licensed UI
face and a documented fallback strategy for filenames in non-Latin scripts.

### 8. No product state

There is no settings file, no recent list, no resume position, no playlist persistence, no
window geometry persistence, no volume persistence, no last-folder memory, no shortcut editor,
and no migration/validation. `Q` quits with no session save. This is the largest gap between
the prototype and the brief.

### 9. No file picker or application menu

The only ways to open a file are drag-and-drop and a CLI argument. The empty state says “Drop a
video to play”, but the player supports audio and has no “Open” button. There is no menu for
Open, Recent, Settings, Shortcuts, About or Quit.

### 10. No accessibility or diagnostics

Custom controls are painted with `ui.interact` and raw shapes; they do not register roles,
labels, values or focus order with AccessKit. Keyboard coverage is partial and there is no
focus ring. There is no log file, no diagnostics report, no render statistics, no media info
panel, and no way to copy an error. There is no telemetry, which is good, but there is also no
local observability.

### 11. Cargo and build hygiene

- `libc = "0.2.191"` is declared but unused.
- `eframe` is used with `features = ["glow"]` but default features are not disabled; the
  default feature set includes `wgpu`, so the build compiles a renderer that is never used.
- No `[profile.release]` (LTO, codegen units, stripping); the binary is 29 MB.
- No `rust-version`, `license`, `description`, `repository` or `authors` metadata.
- No `LICENSE` file and no third-party notices. This is a release blocker for distribution.
- No CI: formatting, clippy, tests, build, desktop-file validation, AppStream validation,
  dependency/license audit, or headless render smoke test.
- The test suite has no render, settings, session, UI, resize, HiDPI, hwdec, or soak coverage.
  `set_track_selects_audio_track` sets `aid` without a loaded file and only proves that the
  property call does not fail.

### 12. Smaller defects found during the read

- Multiple CLI paths are parsed but only the first is inserted into the playlist.
- Removing the currently playing playlist item does not change playback.
- Auto-advance uses a fixed 0.2 s threshold and runs even when playback is paused at the end.
- `clock()` formats `90:00` instead of `1:30:00`; `format_time()` exists but is unused by the UI.
- The empty-state copy says “Drop a video”, although audio is supported.
- The playlist popup closes on select but not on remove; removing the last item leaves an empty
  popup open.
- `Playlist` has `len()` but no `is_empty()`; clippy flags it.
- One input test is duplicated (`action_for_key_maps_fullscreen_and_play` repeats the earlier
  assertions).
- There is no handling of suspend/resume, audio-device hotplug, monitor hotplug, or GPU reset.
- `Player::load` returns `Ok` when `loadfile` is accepted, even if decoding later fails; the
  error arrives asynchronously and is reported only generically.
- The UI assumes `state.path` remains the old file after end/stop (`sync_state_keeps_path_when_mpv_has_none`),
  which can show a stale title or view after a failed transition.

## Documentation drift

| Document | Claim | Reality |
| --- | --- | --- |
| `README.md:5` | “No product code or `Cargo.toml` exists yet.” | A complete core prototype and manifest exist at `c8112f9`. |
| `README.md:11-15` | Architecture is “proposed (pending approval)”. | It is implemented, with the defects above. |
| `README.md:31-33` | Rust 1.99.1, rustup proxies broken. | `rustc 1.100.1`; the proxy workaround is still needed in this environment. |
| `docs/superpowers/specs/2026-11-30-pakhsh-design.md:86` | Audio-only files get no dedicated view. | `src/ui/mod.rs` implements an audio-only view with a waveform. |
| `.specify/memory/constitution.md:23` | No complex settings or library until a real need. | Cerium’s brief requires a real settings system; the constitution must be revised for Cerium. |
| `.specify/memory/constitution.md:11` | Target 4K/144 Hz without dropped frames. | Hardware decoding is off and no frame-drop measurement exists. |
| `specs/001-core-player/spec.md:47` | Arrow keys seek by mpv’s configured step. | The app hardcodes 5 s. |
| `docs/research/01-mpv-core.md` | Research state. | Still useful, but no longer describes the current implementation. |

The old documents are retained as history. Cerium documents supersede them for the next phase.
The README and constitution will be revised when the rename is approved; this audit does not
rewrite them silently.

## Architecture assessment

### Keep

`eframe` + `egui_glow` + `libmpv2` + system `libmpv`, with one window and one OpenGL context.

Why it remains the best fit:

- The libmpv render API gives the app a GPU texture/ framebuffer path without a second window,
  without `--wid`, and without reimplementing decode or colour conversion.
- egui gives complete control over layout, typography and motion, which the brief requires. A
  native widget toolkit would constrain the design and still require the same GL/FFI plumbing.
- The stack is proven on Linux, including native Wayland, and the crate sources confirm the
  APIs needed for display handles, resize commands and callbacks.
- The measured idle CPU is 0%, so the immediate-mode loop is not inherently wasteful when
  repaints are event-driven.

### Fix before extending

1. Render ownership and shutdown (P0).
2. Hardware decode plus X11/Wayland display parameters, with measured fallback (P0).
3. Non-blocking load and event-driven playback state (P0).
4. Track-based media classification, not extensions (P0).
5. Window controls, edge resize, and click-through correctness (P0).
6. A real error boundary and diagnostics path (P0).
7. Settings/session foundation (P0).
8. CI and a render smoke test (P0).

### Alternatives considered and rejected

| Alternative | Why not now |
| --- | --- |
| GTK4/libadwaita + libmpv | Native look, but constrains the custom design, adds a large C dependency, and still needs the same GL render-context plumbing. |
| Qt/QML + libmpv | Strong media UI toolkit, but C++/QML build and licensing complexity, and the design would inherit Qt idioms. |
| mpv child process over JSON IPC + `--wid` | Two windows or X11-only embedding; breaks on native Wayland. It recreates the problem the product exists to solve. |
| wgpu custom renderer | Would require a new video render path and interop layer; more code, more risk, no product benefit at this stage. The OpenGL render API is already the supported path. |
| Electron/web UI | Wrong resource profile and no direct libmpv render integration. |

The full decision record is ADR-001 in [10-adr.md](10-adr.md).

## Risk register

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Render-context use-after-free during resize/exit | Medium until fixed | Crash / undefined behaviour | Dedicated owner, live flag, `on_exit` shutdown, no raw pointer callback; stress test. |
| Hardware decoding fails on a GPU/driver combination | High across the matrix | High CPU, dropped frames | `auto-safe` default, display handles, explicit fallback, `hwdec-current` diagnostics, test matrix. |
| Wayland frameless windows lack shadows and positioning | Certain | Visual/UX limitation | Draw a hairline, document it; do not fake a shadow; accept compositor behaviour. |
| HDR output is not supported by the render path in 1.0 | High | HDR looks tone-mapped | State it; tone-map to SDR; investigate HDR in P2, do not expose a fake HDR toggle. |
| libmpv ABI/version drift | Medium | Build/runtime breakage | Pin binding, runtime capability checks, minimum version, CI against Arch and a second distro. |
| Font licensing or missing glyphs | Medium | Legal/UI defect | Bundle OFL fonts, document fallback, test non-Latin filenames. |
| Project license incompatible with libmpv distribution | Medium | Cannot ship | Decide before release; GPL-3.0-or-later is the conservative default; add notices. |
| “Cerium” name already used | Unknown | Brand/legal | Name clearance before public release; keep the code name until then. |
| Scope creep into a library/media centre | High | Delays 1.0 | P3 boundary and explicit non-goals; library only after 1.0. |
| Performance regressions from UI layers | Medium | Stutter | Budgets, frame-drop counters, soak tests, no per-frame heavy property queries. |

## Recommendation

Approve the architecture **with conditions**: keep the stack, but treat the eight P0 items as
the first implementation milestone, not as polish. After those are fixed and measured, build
Cerium 1.0 against the requirements and settings schema in this set. Do not start with the
rebrand or the settings UI; both depend on a stable foundation.

The next document, [01-vision.md](01-vision.md), defines what the product is for. The
requirements and roadmap translate that into a release boundary.
