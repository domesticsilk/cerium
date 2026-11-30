# Design: Pakhsh  -  mpv-core media player with a Rust UI

**Date:** 2026-11-30 · **Status:** draft, pending user approval

## Intent and why

The user wants to keep mpv as the playback engine but replace its interface with one they design. The result is a CachyOS desktop player where all playback logic comes from mpv and the entire user experience is written in Rust. Explicit quality bar: **maximum performance with the best possible UI/UX in Rust**.

## Goals

- Play video and audio with mpv's quality and performance.
- Render video inside the application's own window, not a second one.
- Deliver a deliberately designed, animated, controllable interface.
- Keep Rust code small, readable, with minimal dependencies.
- Work on both native Wayland and X11.
- English, LTR interface.

## Non-goals / anti-goals

- Reimplementing decoding, demuxing or video filtering in Rust (an anti-goal for performance).
- Library management, folder scanning, skins, plugins or advanced settings in the first release.
- An interface resembling mpv's default OSC.
- Any architecture that produces two windows or depends on `--wid`.

## Constraints (measured on this machine)

- CachyOS, kernel 7.3.6-3-cachyos.
- `mpv v0.42.0`, `libmpv.so.2` (ABI 2.6.0), render headers present in `/usr/include/mpv/`.
- Rust 1.99.1 is installed, but the `rustup` proxies fail in this execution environment (argv[0] is rewritten to `Revolver-x86_64`). Use the direct toolchain path until the environment is fixed.
- `~/.config/mpv/mpv.conf` contains invalid options (`seek`, `seek-key`) and mpv logs errors when reading it. Therefore libmpv must start with `config=no` so user settings cannot affect the player.

## Approaches

### A  -  GTK4/libadwaita + libmpv render API

Window and widgets via gtk-rs; video rendered in a `GtkDrawingArea` with a `GdkGLContext`.

- **Pros:** native GNOME look, system theme, Wayland-native, standard shortcuts and fullscreen.
- **Cons:** GL context and update callback wiring, manual input forwarding, FFI sensitive to libmpv versions. Design is limited to the GTK/libadwaita widget set.

### B  -  GUI + mpv process over JSON IPC

Run mpv as a child process and control it via a JSON IPC socket.

- **Pros:** simplest and most robust against mpv upgrades.
- **Cons:** video plays in a separate window. Embedding via `--wid` only works on X11/XWayland and breaks on native Wayland. **It does not solve the user's core problem (mpv's UI/UX)**, so it was dropped.

### C  -  egui/eframe + egui_glow + libmpv render API (chosen)

Same idea as A, with an immediate-mode UI connected directly to OpenGL.

- **Pros:** complete design freedom and animation control, high performance in the render loop, all-Rust stack, proven prior art (Cinebox uses this exact combination). Video renders into the UI framebuffer: no second window, no extra copy.
- **Cons:** no automatic system theme or native look; we build the style ourselves. Same GL plumbing and input-forwarding responsibility as A.

**C was chosen** because the user's bar is maximum performance plus the best UI/UX, and C delivers both without being constrained by a system widget set. A remains viable if a fully native GNOME appearance is preferred over design freedom.

## Architecture

```
eframe / egui  ── paint callback (glow) ──▶ mpv_render_context_render()
      │                                              │
      ├── ui state (playing, position, volume)       ├── libmpv client
      └── input (key/mouse) ──▶ mpv_command(...)      └── properties / events
```

Render flow:

1. `mpv_create()`, then set options: `config=no`, `vo=libmpv` (confirm exact name for mpv 0.42), `input-default-bindings=no`, `osc=no`.
2. `mpv_render_context_create` with `MPV_RENDER_API_TYPE_OPENGL`, using the same GL context as egui_glow.
3. `mpv_render_context_set_update_callback` → `egui_ctx.request_repaint()`.
4. In the paint callback: set `MPV_RENDER_PARAM_OPENGL_FBO` and call `mpv_render_context_render`.
5. Copy events and properties (`time-pos`, `duration`, `pause`, `volume`, track lists) into UI state.
6. User input is either consumed by the UI (e.g. progress drag) or forwarded as `keypress`/commands to mpv.

## Proposed modules

- `main.rs`  -  eframe and window setup.
- `player.rs`  -  owns `Mpv`, event loop and properties.
- `render.rs`  -  paint callback and FBO.
- `ui/`  -  main screen, control bar, menus and styling.
- `playlist.rs`  -  minimal in-memory playlist (in the first release).

## Builder decisions (post-review)

- **Playlist is in the first release**, minimal and in-memory: add/remove/select and auto-advance; no persistence, reordering or metadata. Without it the playlist button in the layout would be useless and two files could not play in sequence.
- **Audio-only files** get no dedicated view and no artwork; the same window and control bar with a simple title are enough.
- **Opening files** uses drag-and-drop plus a CLI argument. A native picker (the `rfd` crate and xdg-desktop-portal) is deferred; the empty state shows "drop a file here".
- MPRIS/media keys stay out of scope.

## Left to the builder

- Exact commands and property names per mpv 0.42 and the chosen crate.
- FBO construction, depth/flip setup and widget-to-video size coordination.
- Concrete animation implementation and token usage, following `docs/research/03-ui-ux.md`.

## Open questions

1. Which libmpv binding (`libmpv2-rs` vs `rsmpv`) works more cleanly with the render API on mpv 0.42? A short spike will settle it.

## Next stage

After approval, this document becomes an implementation plan (equivalent to `/speckit-plan`), then tasks. No code is written before a separate approval.
