# Cerium — engineering standards

**Status:** proposed, for approval.
**Applies to:** the implementation phase after approval.

## 1. Repository shape

```
cerium/
  Cargo.toml
  LICENSE
  NOTICE
  README.md
  docs/cerium/                this specification set
  docs/cerium/assets/         brand assets
  docs/cerium/evidence/       measurements with date, hardware, build hash
  assets/
    fonts/                    Instrument Sans and IBM Plex Mono (OFL)
    icons/                    hicolor app icon source sizes, 16–256 px
  src/
    main.rs                   startup, CLI, eframe wiring
    lib.rs                    library root for tests
    player.rs                 libmpv core, commands, events
    thumbs.rs                 hover thumbnail worker (second vo=null mpv core)
    render.rs                 render session, FBO, callback, shutdown
    state.rs                  playback state and derived values
    settings/
      mod.rs                  registry, types, validation
      store.rs                load/save/migrate, atomic write
      schema.rs               the entries
    session.rs                recents, resume, window geometry, playlist state
    input.rs                  keymap, actions, conflicts
    ui/
      mod.rs                  app layout, chrome
      theme.rs                tokens, fonts, egui style
      controls.rs             transport, seek, volume, menus
      settings.rs             full-window settings page
      shortcuts.rs            shortcut editor
      gallery.rs              component gallery (`--gallery`)
    brand.rs                  mark geometry, window icon, brand tests
  tests/
    mpv_binding.rs
    playback.rs
    thumbs.rs
    settings.rs
    render_smoke.rs
    stress.rs
  packaging/
    cerium.desktop
    cerium.metainfo.xml
    cerium.mime.xml
    icons/
```

Rules:

- `main.rs` is thin: argument parsing, logger, engine creation, `eframe::run_native`, exit code.
- `lib.rs` exposes the modules used by integration tests. No product logic hides in `main`.
- No module reaches into another module's private state. The player exposes commands and a
  snapshot; the UI never calls libmpv.
- New files need a reason. This is not a framework.

## 2. Rust standards

- Edition 2024, stable toolchain, `rust-version` pinned to the version used in CI.
- `cargo fmt` default settings. No custom rustfmt that fights the ecosystem.
- Clippy with `-D warnings` in CI. Fix the current 8 warnings before adding features; do not
  `#[allow]` them wholesale.
- `#![deny(unsafe_op_in_unsafe_fn)]`, `#![warn(clippy::undocumented_unsafe_blocks)]` once the
  render module is rewritten.
- Prefer `&str`/`Path` in APIs; own only at boundaries. No `String` cloning in the paint path.
- Error handling: `Result` for fallible operations; no `unwrap` in product code except for
  compile-time invariants. `expect` only with a message that states the invariant and is covered
  by a test. A panic hook writes a local crash file.
- No `println!` in product code except CLI help/version; use `log`.
- No `unsafe` outside `render` and platform handle conversion. Every block has a `SAFETY:`
  comment naming the invariant and the code that maintains it.
- Do not use `mem::transmute` outside the one render-context construction; do not add another
  without an ADR.
- No global mutable state. No `lazy_static`/`OnceLock` for player state. Immutable tables
  (`OnceLock`) are acceptable for the settings registry and default keymap.
- Threads are explicit and named. The thumbnail worker owns a second `vo=null` mpv core and
  exits when its channel closes; the update check and install workers are short-lived and report
  back over a channel. No async runtime in 1.0.
- Time: `std::time::Instant` for intervals; never wall-clock for frame logic. `f64` seconds for
  media time, formatted at the edge.
- Paths: `PathBuf` internally, `String` only at the libmpv boundary, lossy conversion logged when
  it changes the value.

## 3. Unsafe policy

The product is allowed to be unsafe only where FFI and GL require it. The rules:

1. One module (`render`) owns the GL and libmpv render lifetime. Its public API is safe.
2. The single `RenderContext<'static>` construction has a written invariant: the context is
   created on the GL thread, freed before the core, and every render call has the same GL context
   current.
3. The paint callback holds an owning handle, not a raw pointer. `live` is checked before any GL
   or mpv call.
4. `RenderSession` is the only type with `unsafe impl Send/Sync`, justified by thread affinity and
   documented; no other type gets one.
5. Shutdown is idempotent and runs on the GL thread. A missing shutdown leaks rather than frees
   on an unknown thread.
6. Platform display-handle extraction is isolated in one function per backend (X11/Wayland) with
   a null check and a test where the environment allows.
7. No `transmute` of function pointers, no `static mut`, no manual `Send` for egui state.
8. Every unsafe change requires a stress scenario in `tests/render_smoke.rs` or `stress.rs`.
9. Run `cargo miri test` on the pure modules (settings, input, time, state) in CI where feasible;
   Miri cannot execute the FFI, so the render path uses ASAN on a nightly job instead.

The goal is not zero `unsafe`; it is one auditable place.

## 4. Dependency policy

Current and planned dependencies, with the reason:

| Crate | Reason | Notes |
| --- | --- | --- |
| `eframe` | Window, event loop, GL integration | `default-features = false`, features `glow`, `x11`, `wayland`, `accesskit`, `clipboard`, `default_fonts` |
| `egui` / `egui_glow` | Immediate-mode UI and GL painter | Same versions as eframe |
| `libmpv2` | Safe-ish libmpv binding and render API | Pin 7.x; capability-check at runtime |
| `serde` + `toml` | Typed settings/session files | Derive, `preserve_order` not needed |
| `serde_json` + `sha2` | Release metadata and update checksum verification | Parsed into typed structs; SHA-256 checked before install |
| `ureq` + `native-tls` | GitHub release update check and download | Only network client; platform TLS roots, HTTPS only; no default features |
| `flate2` + `tar` | Extract the Linux update archive | Linux only; writes a temporary file and renames it over Cerium |
| `rfd` | File picker through the portal | Must use the XDG portal on Wayland; fallback documented |
| `dirs` | XDG config/state/cache/pictures | Or a 30-line XDG resolver; choose one, not both |
| `log` + `env_logger` | Diagnostics | File logging is P2; `RUST_LOG` for developers |
| `thiserror` | Error boilerplate | Optional; if the manual `Display` stays small, skip it |

Removed: `libc` (unused), eframe's unused `wgpu` feature.

Rules:

- No dependency for something the standard library or the existing stack does already.
- No async runtime, no telemetry, no plugin framework, no image decoding beyond what egui needs
  in 1.0 (album art may need `image`; decide when the audio view is built, and document it).
  `ureq` is the only HTTP client and exists solely for updates.
- Every new dependency: licence compatible, maintained, builds on stable, no default features
  that pull a second renderer or network stack.
- `cargo deny` checks licences, duplicates and advisories. `cargo audit` runs in CI.
- Dependency updates are their own commits with a test run; no drive-by major upgrades.

## 5. Commands and state boundaries

The UI sends a typed command; the player applies it and emits state.

```rust
enum Command {
    Open(PathBuf),
    PlayPause,
    Seek { to: f64, mode: SeekMode },
    SetVolume(f64),
    ToggleMute,
    SetSpeed(f64),
    StepFrame(i32),
    SetTrack { kind: TrackKind, id: Option<i64> },
    SetLoop(LoopMode),
    NextChapter,
    PreviousChapter,
    SetOption(SettingKey, SettingValue),
    Stop,
}
```

- Validation happens before the command is sent and again at the player boundary. The player
  never trusts a float from the UI.
- A command that fails returns a typed error to the caller, which shows it; no silent `let _ =`.
  The current code drops nearly every `set_property` result; that is acceptable only for
  best-effort session writes, and must be marked.
- Read-back after a set: for options where mpv can clamp, read the effective value and update the
  snapshot. The UI displays the effective value.

## 6. Settings and session implementation

- The registry is data; the UI iterates it. No hand-written settings row without a registry key.
- Values are a typed enum (`Bool`, `Int`, `Float`, `Enum`, `Text`, `PathList`, `Keymap`), not
  `serde_json::Value`.
- TOML is parsed into a permissive raw struct, then validated into the typed struct. Unknown keys
  are collected for warnings.
- Atomic write: create temp in the target directory with `0600`, write, `sync_all`, rename,
  fsync the directory. Keep `.bak`.
- Session writes are debounced (300 ms) and also flushed on exit. A crash loses at most the last
  few seconds of position, not the settings.
- Migrations are pure functions with fixtures. A migration never deletes user data without a
  warning.
- No settings write on startup unless a migration or repair happened.

## 7. Testing strategy

### Pyramid

| Layer | What | Runs |
| --- | --- | --- |
| Unit | time formatting, track classification, settings validation/migration, keymap conflicts, command validation, chapter math | Every commit |
| Integration | real libmpv: generated WAV/MP4, load, play, seek, track select, end-file, error file, event ordering | Every commit (local and CI with libmpv installed) |
| Render smoke | create eframe window under Xvfb/llvmpipe, render a frame, read pixels, resize, shutdown | CI nightly and release; local when a display exists |
| Stress | 500 resizes, 500 open/close, 1000 seeks, 100 file switches, fullscreen toggles | Nightly / pre-release |
| Soak | 8 h playlist with mixed codecs, monitor/drop counters, RSS sampling | Pre-release |
| Manual matrix | KDE Wayland, GNOME Wayland, X11; Intel/AMD/NVIDIA; 100/125/150/200%; PipeWire/Pulse/ALSA | Pre-release |
| Usability | keyboard-only session, screen reader, error matrix | Pre-release |

### Specific tests to add in M0/M1

- `render_session_shutdown_is_idempotent`.
- `paint_after_shutdown_does_nothing` (callback with `live=false`).
- `resize_500_times_keeps_one_target` (no GL object growth; count creations).
- `hwdec_current_is_reported` (on the reference machine, ignored elsewhere with a reason).
- `open_missing_file_returns_error_state`.
- `open_corrupt_file_returns_error_state` (truncated MKV/MP4).
- `open_slow_file_does_not_block` (a named pipe or a large file; UI thread time budget).
- `audio_only_mp4_classifies_as_audio` (real generated file with no video track).
- `album_art_video_track_does_not_make_it_video`.
- `end_file_error_uses_typed_reason`.
- `settings_round_trip`, `settings_corrupt_file`, `settings_unknown_key`, `settings_clamp`,
  `settings_migration_v1`.
- `shortcut_conflict_rejected`, `shortcut_reserved_escape`.
- `time_formats_hours`.
- `remove_current_playlist_item_loads_next_or_stops`.
- `cli_multiple_paths_become_playlist`.
- `directory_playlist_lists_media_files_in_natural_order`.
- `resolve_open_paths_does_not_scan_a_playlist_file`.
- `open_files_with_one_file_queues_its_directory`.

### Test data

- Generate media with FFmpeg at test time (available on the target), not binary fixtures in git.
- Use tiny files (1–3 s, 320×180, low bitrate) to keep CI fast.
- A corrupt file is a valid header truncated at a known byte.
- Do not depend on a specific codec being hardware-decoded in CI.

### Render smoke harness

`tests/render_smoke.rs` is an ignored-by-default test that:

1. Starts eframe with the app, in a virtual display (`xvfb-run -a`), with `LIBGL_ALWAYS_SOFTWARE=1`.
2. Opens a generated 2 s video.
3. Waits for two presented frames.
4. Reads the framebuffer with `glReadPixels` and asserts it is not uniformly black.
5. Resizes the window and repeats.
6. Closes the window and asserts the process exits within 5 s with code 0.

This catches the lifetime bug class, FBO leaks and shutdown hangs that unit tests cannot. It is
not a pixel-perfect screenshot test; the goal is “a frame was rendered and teardown was clean”.

## 8. Performance work

- Budgets live in [02-requirements.md](02-requirements.md). Every performance change cites
  before/after numbers in `docs/cerium/evidence/`.
- Baseline script: launch release build with a generated 1080p60 H.264 and 4K30 file, sample
  `/proc/<pid>/stat` and `/proc/<pid>/status` every second for 60 s, record CPU, RSS, threads,
  `frame-drop-count`, `decoder-frame-drop-count`, `mistimed-frame-count`, `hwdec-current`.
- The UI must not allocate per frame in the paint callback. UI allocations are measured with a
  debug counter if a regression is suspected.
- No property reads inside layout. State is a snapshot updated by events.
- A 1% idle CPU regression is a bug; a 5% playback CPU regression needs a reason.

## 9. Logging and diagnostics

- `log` levels: error, warn, info, debug, trace. Default `warn`; `RUST_LOG=cerium=debug` for
  development.
- Log once per state change, not per frame. Render failures are rate-limited.
- Never log file contents, subtitle text, or full paths at info. Paths at debug only, and the
  diagnostics snapshot redacts the home directory to `~`.
- The diagnostics snapshot is a plain text block: app version, build hash, OS/desktop, session
  type, scale, GPU/GL, mpv/FFmpeg/libplacebo, hwdec requested/current, codecs, drops, settings
  hash. No telemetry, no network.
- A crash file goes to `$XDG_STATE_HOME/cerium/crash-<timestamp>.txt`; the next start offers
  “Copy crash details”, not an upload.

## 10. CI

Stages:

1. `cargo fmt --check`.
2. `cargo clippy --all-targets -- -D warnings`.
3. `cargo test` on Linux with libmpv and FFmpeg installed; unit + integration.
4. `cargo build --release`; record binary size and `ldd` for unexpected libraries.
5. `cargo deny check` (licences, advisories, duplicates).
6. `desktop-file-validate packaging/cerium.desktop`.
7. `appstreamcli validate packaging/cerium.metainfo.xml`.
8. Nightly: render smoke under Xvfb + llvmpipe; stress test; soak is pre-release only.
9. A second distribution job (Fedora or Debian container) builds and runs the integration tests to
   catch libmpv version drift.

CI must not require a GPU, a display server, or network access at runtime. The app itself must
not make network requests.

## 11. Release engineering

| Item | Decision |
| --- | --- |
| Versioning | SemVer; `0.x` during development, `1.0.0` at the gate; settings schema version independent |
| Release profile | `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `panic = "abort"` |
| Binary target | Under 30 MB stripped after removing wgpu; record the actual size, do not claim a number |
| Reproducibility | Set `SOURCE_DATE_EPOCH`; document non-reproducible parts if any |
| Signing | Distro package signing; no self-update, no auto-download |
| Changelog | Human-written, grouped by Fixed/Changed/Added; no raw commit list |
| Breaking changes | Settings migrations and a note in the changelog; never silently reset |
| Deprecations | A setting or shortcut stays for one minor release with a warning, then migrates |
| Supported platforms | Arch/CachyOS first; one Debian/Fedora base; Wayland and X11; see [09-linux.md](09-linux.md) |

Release checklist:

- [ ] Version and changelog updated.
- [ ] `LICENSE`, `NOTICE`, font licences present and packaged.
- [ ] App icon at 16/24/32/48/64/128/256/512, desktop file, MIME XML, AppStream metainfo.
- [ ] `cargo fmt`, clippy, tests, release build green.
- [ ] Render smoke and stress pass on the reference machine.
- [ ] Performance budgets measured and recorded.
- [ ] Settings migration tested from the previous release.
- [ ] Clean chroot/PKGBUILD install launches and plays.
- [ ] Known limitations documented.
- [ ] Name/trademark clearance confirmed before a public release.

## 12. Documentation policy

- `docs/cerium/` is the source of truth for the product. Code comments explain why, not what.
- A feature change updates its requirements, settings row (if any), UI copy, and changelog in the
  same change.
- ADRs are append-only decision records; supersede with a new ADR, do not rewrite history.
- Measurements include hardware, OS, build hash, date and method. A number without a method is
  an anecdote.
- The README is for users: what it is, how to install, how to build, where the docs are. It does
  not claim features that are not implemented.
- The old Pakhsh docs remain as history; Cerium docs supersede them after approval.
