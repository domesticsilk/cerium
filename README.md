# Cerium

A Linux media player with a libmpv engine and a Rust/egui interface. Local files only in 1.0.

The package and binary are still named `pakhsh` during the M0 foundation milestone; the rename is
part of the release work. Product documentation lives in [`docs/cerium/`](docs/cerium/README.md)
and is the authority for scope, architecture and design.

## Status

M0 (core player foundation) is in progress on top of a local player that already:

- opens a file asynchronously and reports a recoverable error screen instead of panicking;
- plays video in-window through libmpv with hardware decoding (`auto-safe`) and software fallback;
- shows tracks, audio-only and empty states, and selects audio/subtitle tracks;
- drives playback state from mpv events and polls position at 10 Hz;
- has a frameless window with minimize/maximize/close, title drag and edge/corner resize;
- stores typed settings and session state under XDG paths, with atomic private writes;
- copies a diagnostics snapshot (version, OS, display, GL, mpv/FFmpeg, hwdec, drops).

Not yet present: file picker, recents/resume, persisted playlist and geometry, settings UI,
shortcut editor, media keys, network playback. See the roadmap for the milestone order.

## Build

Requirements: Rust stable (edition 2021), system `libmpv` with development headers, OpenGL, and
an X11 or Wayland session.

CachyOS / Arch:

```sh
sudo pacman -S --needed mpv libglvnd
```

Debian / Ubuntu:

```sh
sudo apt install libmpv-dev libgl1-mesa-dev
```

```sh
cargo build --release
./target/release/pakhsh /path/to/video.mkv
```

`RUST_LOG=pakhsh=debug` enables debug logging. Without an argument the player opens empty and
accepts dropped files.

## Test

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The unit suite needs `libmpv` but no display server. Runtime smoke tests are kept outside the
repository; the method and reference-machine numbers are recorded under `docs/cerium/evidence/`.

## Documentation

| Path | Purpose |
| --- | --- |
| `docs/cerium/README.md` | Index of the approved 1.0 specification |
| `docs/cerium/02-requirements.md` | Scope and priorities |
| `docs/cerium/03-roadmap.md` | Milestones and gates |
| `docs/cerium/04-architecture.md` | Rendering ownership, threading, lifecycle |
| `docs/cerium/08-engineering.md` | Dependencies and build policy |
| `docs/cerium/12-testing.md` | Test matrix and evidence rules |
| `docs/research/` | Historical research from before the approved spec |

## Licence

The project licence is not decided yet. No licence is granted by this repository; see
[`NOTICE`](NOTICE) for third-party components.
