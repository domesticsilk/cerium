# Research 1  -  mpv core

## Measured environment (2026-11-30)

| Item | Result |
| --- | --- |
| System | CachyOS, kernel `7.3.6-3-cachyos` |
| mpv | `v0.42.0` (built 2026-11-20) |
| libplacebo | `v7.387.0` |
| Library | `libmpv.so.2`, ABI `2.6.0`, `libmpv.so` symlink present |
| Headers | `/usr/include/mpv/{client.h,render.h,render_gl.h,stream_cb.h}` |
| `pkg-config --modversion mpv` | `2.6.0` |
| Rust | `1.99.1` via direct toolchain path |

No extra libmpv installation or source build is needed; `pkg-config` finds it.

## Two ways to talk to mpv

### 1. Client API (`client.h`)

Create an `mpv_handle` with `mpv_create()`, set options, call `mpv_initialize()`, then:

- `mpv_command()` / `mpv_command_async()`  -  send commands (`loadfile`, `set_property`, `keypress`).
- `mpv_get_property()` / `mpv_set_property()`  -  position, duration, volume, pause, track lists.
- `mpv_event` / event context  -  property changes and end-of-file.

### 2. Render API (`render.h`, `render_gl.h`)

Render video into a framebuffer owned by the application:

- `mpv_render_context_create()` with `MPV_RENDER_PARAM_API_TYPE = MPV_RENDER_API_TYPE_OPENGL` (string `"opengl"`).
- `mpv_render_context_set_update_callback()`  -  mpv signals that a new frame is ready.
- `mpv_render_context_render()` with `MPV_RENDER_PARAM_OPENGL_FBO` (`mpv_opengl_fbo` with `fbo`, `w`, `h`) and `MPV_RENDER_PARAM_FLIP_Y`.
- The header also defines timing, draining and software-rendering parameters.

Important: with the render API, mpv does not receive user input automatically; we must forward events.

## Binding crates

| Crate | State | Note |
| --- | --- | --- |
| `mpv` | deprecated | Its README points to `libmpv-rs`  -  do not use. |
| `libmpv-rs` (`libmpv = "2.0.1"`) | older, widely referenced | Common in blog examples. |
| `libmpv2-rs` / `libmpv2-sys` | more active | Targets libmpv 2.0 (mpv 0.35+) and advertises "including a rendering implementation"  -  best current candidate. |
| `rsmpv` (`0.2.1`) | clean-room, tidy API | Builder + event loop; render API support not yet verified. |

Current choice: start with `libmpv2-rs`, but run a short spike first to see which crate works more cleanly with the render API on mpv 0.42.

## Important finding: do not inherit user config

`~/.config/mpv/mpv.conf` on this machine contains:

```
seek=5
seek-key=5
```

and mpv logs errors when reading it:

```
Error parsing option seek (option not found)
Error parsing option seek-key (option not found)
```

libmpv can read user config too, so always set `config=no` at `mpv_create()` time to keep player behaviour predictable.

Other startup options:

- `vo=libmpv` (the render API VO; verify exact name on mpv 0.42)
- `osc=no`  -  remove mpv's default on-screen controls
- `input-default-bindings=no`  -  we handle input ourselves
- `force-window=no`  -  the window is created by egui

## Dropped alternative: JSON IPC

Running `mpv --input-ipc-server=...` and sending JSON commands from Rust is simple and stable, but produces two windows. Embedding via `--wid` works on X11/XWayland only and fails on native Wayland. Since the main goal is fixing the UI/UX, this route was dropped.

## Sources

- `/usr/include/mpv/render.h` and `render_gl.h` on this machine (authoritative for parameter names)
- https://github.com/mpv-player/mpv-examples/tree/master/libmpv  -  official render API example
- https://docs.rs/libmpv2-sys  -  FFI docs for `mpv_render_context_render`
- https://crates.io/crates/rsmpv
