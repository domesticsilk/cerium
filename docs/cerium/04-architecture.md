# Cerium — system and rendering architecture

**Status:** proposed, for approval.
**Verified against:** `src/` at `c8112f9`; `/usr/include/mpv/render.h` and `render_gl.h`
(libmpv 0.42, API 2.6.0); `libmpv2` 7.0.1; `eframe`/`egui_glow` 0.37; mpv 0.42 option and
property lists on this machine. Where something is an assumption it is marked **assumption**.

## 1. Decision

Keep the current shape: one eframe window, one OpenGL context, egui for the interface, and the
libmpv OpenGL render API drawing video into the application's own framebuffer. Replace the
ownership and callback plumbing, enable hardware decoding with the native display handle, and
move playback state onto events.

This is not a “keep it because it exists” decision. The alternatives were evaluated (ADR-001):
GTK4 constrains the custom interface and still needs the same GL plumbing; Qt/QML adds a large
C++ stack; a child mpv process with `--wid` breaks native Wayland and reintroduces a second
window; a wgpu renderer requires a new video path with no product benefit in 1.0.

The cost of the decision is one genuinely hard area: the lifetime of the mpv render context and
its GL resources. That area gets one owner, one shutdown path, and its own tests.

## 2. Constraints the architecture must satisfy

These are quoted or derived from the installed headers, not from memory:

1. One `mpv_render_context` per mpv core. `mpv_render_context_free()` must be called before the
   core is destroyed; otherwise the behaviour is undefined (`render.h`).
2. For the OpenGL backend, a GL context must be current on the calling thread for every
   `mpv_render_*` call, and it must be the same context the render context was created with.
   The API version in use (2.6.0 ≥ 1.105) allows the context to move threads, but only with the
   GL context current.
3. Never call `mpv_render_*` from the wakeup callback or the update callback. Never call normal
   libmpv functions from those callbacks.
4. Intel/Linux hardware decoding requires the native display in the render context:
   `MPV_RENDER_PARAM_X11_DISPLAY` or `MPV_RENDER_PARAM_WL_DISPLAY`. The display must stay valid
   for the lifetime of the render context (`render_gl.h`).
5. `MPV_RENDER_PARAM_ADVANCED_CONTROL` is a promise that the render thread never waits for the
   core. Enabling it without a dedicated render thread is a deadlock risk. **Decision: do not
   enable advanced control in 1.0.**
6. egui's paint callback runs on the GL thread and egui restores its own GL state after the
   callback (`egui_glow::Painter::paint_primitives`), so the callback only has to restore the
   framebuffer binding and leave sane state.
7. eframe exposes `CreationContext::gl` (`Arc<glow::Context>`), `get_proc_address`, and
   `HasDisplayHandle` on both `CreationContext` and `Frame`. `App::on_exit` is the shutdown hook.
   **Assumption:** `on_exit` runs before eframe destroys the GL context. This must be proven in
   M0 with a deliberate GL call and a log line; if false, shutdown moves to the last
   `App::update` or to a custom `Glow` integration.

## 3. System context

```
┌──────────────────────────── Cerium process ─────────────────────────────┐
│                                                                          │
│  winit event loop (main thread)                                          │
│    │                                                                     │
│    ├── eframe / egui_glow ───────────────┐                               │
│    │     · input, layout, painting        │ owns the GL context           │
│    │     · paint callback ────────────────┤                               │
│    │                                      ▼                               │
│    │                            RenderSession (one per app)              │
│    │                              · mpv core (Player)                    │
│    │                              · mpv render context                   │
│    │                              · offscreen FBO + texture              │
│    │                              · live flag, shutdown                  │
│    │                                      │                               │
│    │                                      ▼                               │
│    │                            libmpv render API (OpenGL)               │
│    │                                      │                               │
│    └── UI state / commands ───────► Player API (load, seek, options)     │
│                                           │                               │
│                                           ▼                               │
│                              libmpv internal threads                     │
│                              demux · decode · audio · video              │
│                                           │                               │
│                                           ▼                               │
│                              PipeWire / PulseAudio / ALSA                │
│                                                                          │
└──────────────────────────────────────────────────────────────────────────┘
```

There is no second window, no `--wid`, no external mpv binary, no socket IPC, and no network
component other than the opt-out update checker in `update.rs`.

## 4. Module map

The current file layout is kept; the responsibilities move slightly.

| Module | Owns | Must not |
| --- | --- | --- |
| `main` | eframe startup, CLI, app lifetime, commands from UI to player | Own GL objects or mpv render calls |
| `render` | Render session, mpv render context, FBOs, display handle, paint callback | Contain playback policy or UI layout |
| `player` | mpv core, options (`quiet_mpv` turns off user config, Lua scripts, ytdl and default bindings on every core), commands, event drain, observed state | Touch GL, egui types, or the filesystem beyond paths given to it |
| `thumbs` | Hover thumbnails: a second `vo=null` mpv core on a worker thread, started on first hover and dropped after 30 s idle, one decoder thread, one frame per second bucket, bounded texture cache | Touch playback, GL, or the window |
| `state` | `PlaybackState`, media classification, derived UI state | Call libmpv |
| `settings` (new) | Typed schema, defaults, validation, apply modes, persistence | Paint or query mpv directly |
| `session` (new) | Recents, resume, window geometry, playlist persistence | Contain engine logic |
| `ui` | Layout, components, chrome, screens, input mapping | Call libmpv directly; use only commands/state |
| `input` | Key/mouse mapping, shortcut registry, conflicts | Mutate the player |
| `brand` (new) | Palette, type scale, tokens, icon paths | Be duplicated as literals across widgets |

Two boundaries matter most:

- **UI → player** is a command enum with typed arguments (`Open(path)`, `Seek(f64)`, `SetSpeed`,
  `SetHwdec`, …). The UI never calls `mpv_set_property` itself. This keeps validation and apply
  modes in one place and makes the command path testable.
- **Player → UI** is a state snapshot updated by events, plus a small number of derived values.
  The UI does not read mpv properties directly.

## 5. Ownership and lifetime

### 5.1 The problem

`RenderContext<'a>` borrows the `Mpv` core by type, but Rust cannot store both in one struct
without self-reference. The current code transmutes the context to `'static`, stores it in a
`MpvRenderContext` that is kept after the player by field order, and then casts a pointer to that
struct back to a reference inside a `Send + Sync` paint callback. Three things are unsafe:

- The drop-order argument is an invariant of one struct's field order, not a compiler guarantee.
- egui can retain callbacks; a callback that runs after the context is freed dereferences freed
  memory.
- `Drop` deletes GL objects with no proof that the GL context is current or that the player is
  still alive.

### 5.2 The owner

One type, `RenderSession`, owns the whole render side for the process:

```
RenderSession
  context: Mutex<Option<RenderContext<'static>>>   // declared first: dropped first
  target:  Mutex<Option<Target>>                   // FBO + texture + size
  player:  Option<Player>                          // the mpv core
  live:    AtomicBool
  display: DisplayHandleKind                       // X11 Display* or wl_display*
  stats:   RenderStats                             // drops, last size, last error
```

Rules:

1. It is created once, on the GL thread, after the player exists, and never recreated during the
   process. Fullscreen and resize change the target, not the session.
2. It is constructed inside the `render` module behind a private constructor. The single
   `transmute` lives there, with a `SAFETY` comment that states the two real invariants: the
   context is freed before the core, and every render call has the original GL context current.
3. `paint()` captures `Arc<RenderSession>` and a clone of `egui::Context`, not a raw pointer. The
   callback checks `live` before doing anything. If `live` is false it returns immediately. The
   `Arc` guarantees the session's memory exists while the callback exists; the flag guarantees no
   GL or mpv call happens after shutdown.
4. `shutdown()` is idempotent and runs on the GL thread from `App::on_exit`:
   `live = false` → `mpv_render_context_free` via dropping the taken context → delete FBO and
   texture → drop the player → mark shut down. Each step is logged at debug level.
5. If the process exits without `shutdown()` (panic, forced exit), `Drop` logs a warning and
   intentionally leaks the context and core instead of freeing GL objects on an unknown thread.
   The process is ending; a deliberate small leak is safer than undefined behaviour.
6. `RenderSession` asserts in debug builds that `render` and `shutdown` are called on the thread
   that created it, using the main-thread id. In release this is a documented invariant and is
   covered by the stress test.

`RenderContext` is `!Send`/`!Sync` in libmpv2 (raw pointer, no impls). The session wrapper gets
one private `unsafe impl Send + Sync` justified by the thread-affinity invariant; no other type
in the crate does this. The alternative — a self-referential crate such as `ouroboros` — was
rejected for 1.0 because it adds a dependency and a proc macro to hide the same invariant
(ADR-004).

### 5.3 Drop order

`RenderSession` declares `context` and `target` before `player`. Rust drops fields in declaration
order, so even the fallback `Drop` path frees the render context before the core. This is defence
in depth, not the primary mechanism; `shutdown()` is.

## 6. Threading model

| Thread | Runs | May call | Must not |
| --- | --- | --- | --- |
| Main / GL | winit, eframe, egui layout and paint, libmpv render, most player commands | egui, GL, `mpv_render_*` during paint, libmpv commands outside paint | Block on the core inside paint; call libmpv from callbacks |
| mpv wakeup/update | mpv internals | `egui::Context::request_repaint()` only | Any libmpv call, any GL call, any lock held by the UI for long |
| mpv event/property | libmpv | write a lock-protected snapshot, then request repaint | Call GL; call back into the UI |
| Audio/video decode | libmpv | — | — |

The single-thread render choice is deliberate. A dedicated render thread with a shared GL context
would satisfy mpv's “preferred” threading model, but eframe does not expose a second shareable
context and creating one means EGL/GLX/GLX-EGL platform code for X11 and Wayland. In 1.0 the video
paint happens inside egui's paint pass on the main thread, with no advanced control. The risk is
that a busy UI delays a frame. Mitigations:

- The interface does no per-frame heavy work and has no async task that can stall paint.
- mpv's update callback marks a frame pending and requests a repaint; egui coalesces and paints once.
  UI repaints without a pending mpv frame blit the cached FBO instead of calling the mpv render API
  again, which would redraw the previous video frame at the UI refresh rate.
- The display-rate timer runs only while the playback chrome is visible. Once it has faded out,
  mpv's frame callback is the only repaint source, so a 30 fps video costs 30 presents per second,
  not 60 or 144. Focus and modifier events do not wake the chrome.
- Frame-drop counters and a frame-time log are always available in diagnostics.
- If measurements show UI-induced drops, the fallback is a dedicated render thread and shared
  context, recorded as ADR-006. That is a real project, not a tweak, so it is not done first.

Normal libmpv calls (load, seek, option changes) happen in `update()` before the paint callback,
never inside it. The render callback only calls `mpv_render_context_render` and GL.

## 7. Frame flow

```
winit event / update callback / timer
        │
        ▼
request_repaint()
        │
        ▼
App::update
  · drain mpv events (bounded, non-blocking)
  · apply commands → libmpv
  · read the state snapshot
  · build UI, schedule paint callback for the video rect
        │
        ▼
egui_glow paint
  · draws background and chrome
  · invokes the callback:
      live? ──no──► return
        │yes
        ▼
      size = viewport_in_pixels()  (physical pixels)
      target exists at size? ──no──► create FBO + texture, delete old
        │yes
        ▼
      frame pending or target recreated? ──no──► skip render, keep cached FBO
        │yes
        ▼
      bind FBO, viewport, clear black opaque
      mpv_render_context_render(fbo, width, height, flip=true)
      clear pending flag
      blit FBO → painter.intermediate_fbo() at the viewport offset
      bind intermediate FBO, force alpha = 1
        │
        ▼
  · egui restores its state and finishes the frame
        │
        ▼
SwapBuffers
```

`flip=true` is required because mpv renders with OpenGL's bottom-left origin while the default
framebuffer convention used by egui expects the flip; the current code is correct here. The
offscreen target exists because egui gives the callback a viewport inside the window, while mpv
always renders to the framebuffer origin. `painter.intermediate_fbo()` is `None` in egui_glow
0.37; the code must keep working if it becomes `Some` (bind `None` as the draw target only when it
is `None`).

The update callback sets an atomic pending flag; the paint callback swaps it to false when it
renders. Initial creation starts pending so the first paint renders, and a recreated target forces
one render. If a render fails, the flag is set again so the next repaint retries. Pausing or
seeking re-renders when mpv signals a new frame or redraw request.

The update and wakeup callbacks request the repaint after 1 ms rather than immediately: egui counts
a zero-delay `request_repaint()` as two passes, and the second pass would only blit the same cached
frame. A 1 ms delay presents each new video frame once.

Alpha: mpv leaves alpha undefined outside the video; the FBO is cleared to opaque black, and the
final blit forces alpha to 1 so the compositor cannot blur the desktop through the window. This
also means the video is opaque by design; transparent video is out of scope in 1.0.

## 8. Resize, fullscreen, HiDPI, multi-monitor

### Resize

- The render target is always the widget's **physical** pixel size from
  `PaintCallbackInfo::viewport_in_pixels()`.
- The target is recreated when the size changes. During a drag this is once per size step; the
  old FBO is deleted only after the new one is complete. A failed creation keeps the old target
  and shows an error state rather than panicking.
- The blit is 1:1 (same pixel size), so no filtering is introduced. mpv letterboxes inside the
  target according to its aspect settings.
- Window resize handling uses `ViewportCommand::BeginResize(ResizeDirection)` on the pointer
  press of an edge/corner hit zone. Hit zones are 6 logical pixels wide inside the window edge,
  suppressed in fullscreen. **Assumption:** `BeginResize` is supported by both X11 and Wayland
  under winit 0.30; verify on KDE and GNOME in M1.
- Rounded corners are drawn only when the window is neither maximized nor fullscreen. Maximized
  windows use square corners and no hairline; fullscreen uses no mask and no chrome.

### Fullscreen

- `F` and the window button toggle fullscreen on the current monitor; `Esc` exits fullscreen and
  never quits.
- The video rect becomes the full window; chrome is hidden unless the pointer or keyboard wakes
  it. The target follows the window size; no target is created for a zero-sized viewport.
- On fullscreen exit, the window returns to its previous geometry. On Wayland the compositor owns
  placement; the app does not attempt to position itself.

### HiDPI

- All UI sizes are in logical points; only the render target and hit-test conversion use physical
  pixels.
- Fractional scale (125%, 150%) is supported by using egui's `pixels_per_point` for layout and the
  viewport's physical pixels for GL. No rounding of the target to even sizes; GL accepts any
  positive size.
- Fonts are rasterised by egui at the current scale; the app does not pre-render text.

### Multi-monitor

- **Assumption:** the window opens on the monitor chosen by the compositor/window manager (the
  eframe default), not a forced monitor. Cerium does not add a monitor picker in 1.0. On X11 a
  saved position is clamped to the nearest monitor; on Wayland position is not persisted.
- Fullscreen uses the monitor that contains the window. Monitor hotplug triggers a repaint and a
  target size check; no target is retained for a removed monitor.
- A saved X11 position that is now off-screen is clamped to the nearest monitor on restore. On
  Wayland, position is not persisted.
- Scale changes when moving between monitors are handled by egui's scale factor event; the target
  is recreated on the next paint.

## 9. Hardware decoding

### Configuration

- `hwdec=auto-safe` is the default. This avoids unsafe decoders and is mpv's recommended general
  setting. The setting is exposed as `Automatic` / `Off` / a curated list on Expert level; it is
  applied with `set_property("hwdec", …)` and takes effect on the next file (apply mode:
  next-file), with a live `hwdec-current` readout.
- The render context receives the native display at creation:
  - Wayland: `RenderParam::WaylandDisplay(wl_display)` from
    `RawDisplayHandle::Wayland(WaylandDisplayHandle { display })`.
  - X11: `RenderParam::X11Display(Display*)` from `RawDisplayHandle::Xlib` or, for Xcb, an Xlib
    `Display*` obtained via `xcb_connect_to_display_with_xcb_display`. The display must live as
    long as the render context; winit owns it, and the app never closes it.
  - If the handle is unavailable, create the context without it, log once, and force
    `hwdec=no` with a visible diagnostics note. Do not leave `auto-safe` enabled while the
    display handle is missing: it invites a decoder that cannot initialise.
- After a file loads, read `hwdec-current` and `hwdec-interop`. Show a real decoder name or
  “Software”; never a generic “Hardware acceleration: on”.
- If hwdec fails during playback, mpv falls back to software internally for most decoders; the app
  must reflect the actual `hwdec-current`, not the requested value.

### Verified environment expectations

On this machine `--hwdec=auto --vo=null` selected `nvdec-copy` on the hybrid Intel/NVIDIA system;
zero-copy device creation failed for both VAAPI and NVDEC in that probe. With the app's real GL
context and display handle the result may differ. The matrix in [09-linux.md](09-linux.md) records
what is verified per driver; no zero-copy claim is made in the UI or docs without a measurement.

### Rendering path and colour

The render API performs mpv's own scaling, colour conversion and subtitle compositing. Cerium
does not implement a video shader. Defaults: `gpu-api=auto`, `gpu-context=auto`, `vo=libmpv`,
`icc-profile-auto=no` in 1.0 (HDR/ICC is P2). Tone mapping defaults are mpv's; the Expert level
may expose `tone-mapping` only after the HDR investigation, not before.

## 10. Eventing and state

### Events that matter

`StartFile`, `FileLoaded`, `EndFile(reason, error)`, `Idle`, `Seek`, `PlaybackRestart`,
`PropertyChange`, `AudioReconfig`, `VideoReconfig`, `Shutdown`. The binding exposes typed
variants; do not compare end-file reason to a magic integer. `EndFile` reasons are normal EOF,
stop, quit, error, redirect, and the binding's enum is the source of truth.

### State model

`PlaybackState` is a plain struct:

```
phase:       Empty | Loading { path } | Ready | Paused | Ended | Error { kind, detail }
path:        Option<PathBuf>
position:    f64        // last observed, interpolated in UI while playing
duration:    f64
paused:      bool
volume:      f64
muted:       bool
speed:       f64
tracks:      TrackSet { audio, subtitle, video_count, has_real_video }
audio_id, subtitle_id: Option<i64>
chapter:     Option<(index, title)>
hwdec:       Option<String>
loop:        LoopMode
```

- Discrete properties (`pause`, `volume`, `mute`, `speed`, `aid`, `sid`, `path`, `duration`,
  `eof-reached`, `chapter`, `hwdec-current`) are observed once via `mpv_observe_property` and
  written to a mutex-protected snapshot by the property callback. The callback does not allocate
  unboundedly, does not lock the UI, and requests a repaint.
- `time-pos` is observed as well, but the UI interpolates between observations using a monotonic
  clock while playing, and resyncs on seek/pause/observation. The progress bar is redrawn on
  every UI frame while chrome is visible; the 10 Hz observation rate only feeds the clock.
- Track lists are rebuilt only on `FileLoaded` and `VideoReconfig`/`AudioReconfig`, from
  `track-list/count` and per-index properties, or from `current-tracks` where available.
- Audio-only classification is `has_real_video == false`, where a video track with
  `image=yes` (album art) does not count as video but does select the cover view. Extension
  allowlists are removed.
- The UI reads the snapshot once per frame; no property getters are called from layout code.

### Loading transaction

```
Open(path)
  → validate (exists, readable)  [fast, on UI thread]
  → phase = Loading, remember previous state
  → command loadfile path replace
  → return to the event loop (no sleep, no poll)
FileLoaded or EndFile(error) or timeout (10 s)
  → phase = Ready/Paused or Error
  → restore previous state on failure
```

A user can open another file or close the window during loading. A late `FileLoaded` for a
superseded load is discarded by comparing a monotonically increasing load id. This is what removes
the one-second UI freeze and makes cancellation possible.

### Wakeups

- `mpv_set_wakeup_callback` → `ctx.request_repaint()`.
- Render update callback → `ctx.request_repaint()`.
- No locks are taken in either callback. The `egui::Context` clone is cheap and thread-safe.

## 11. Error model

One error type at the boundary, `CeriumError`, with kinds:

| Kind | Example | Primary message | Detail | Action |
| --- | --- | --- | --- | --- |
| `EngineInit` | libmpv failed to initialise | “Cerium could not start its playback engine.” | mpv error string | Copy details, quit |
| `RenderInit` | GL or render context creation failed | “Cerium could not create the video renderer.” | GL/renderer info | Copy details, try software? (not in 1.0: quit with details) |
| `FileNotFound` | path missing | “That file is no longer there.” | path | Open another |
| `Permission` | EACCES | “Cerium can't read this file.” | path | Open another |
| `Unsupported` | no decoder | “This file uses a format Cerium can't decode.” | mpv log line | Open another, details |
| `Decode` | corrupt stream | “Playback stopped because the file could not be decoded.” | mpv error | Replay, open another |
| `AudioDevice` | device removed | “The audio device is unavailable.” | device name | Use automatic |
| `Settings` | corrupt config | “Settings could not be loaded. Defaults are in use.” | line/reason | Open settings, reset |
| `RenderRuntime` | render call failed | “Video rendering stopped.” | error | Copy details, reopen |

Rules:

- No `expect`/`unwrap` on libmpv or GL creation in the product path. The startup path returns a
  `Result` to `main`, which shows an error window or a terminal message and exits non-zero if the
  window cannot exist.
- A runtime render failure is rate-limited (one message per state change) and offers a reload of
  the file; it does not spam stderr once per frame.
- Raw engine strings are secondary details, not the primary copy. Details are selectable and
  copyable.
- Panics in the app are caught by a panic hook that writes a local crash file and attempts a clean
  shutdown log; no upload.

## 12. Shutdown

Order is normative:

1. Stop accepting commands; set the session `live` flag false.
2. Stop playback (`stop`), drain remaining events with a short bounded wait.
3. From `App::on_exit` on the GL thread: free the render context, then the FBO/texture, then the
   mpv core.
4. Persist session state (resume position, playlist, window geometry) before the core is dropped,
   using the last known position; do not block for more than a few milliseconds.
5. eframe destroys the GL context and window.

If the window is closed while a load is in progress, step 2 cancels it. If the render session was
never created (engine init failed), shutdown skips the render steps. Every step is idempotent.

## 13. Performance instrumentation

Always-on, cheap counters:

- frames presented, `frame-drop-count`, `decoder-frame-drop-count`, `mistimed-frame-count`
  (mpv properties), render callback duration (a CPU timer around the render + blit), target
  recreations, UI frame time.
- `hwdec-current`, `video-format`, `video-codec`, `container-fps`, `estimated-vf-fps`,
  `display-fps`, `audio-device`.
- No timers or logging in the paint callback beyond two `Instant::now()` calls; no allocation.

These feed the diagnostics panel and the soak test. They are not a graph in the player chrome.

## 14. What is deliberately not in 1.0

- Advanced render control, frame timing callbacks, `report_swap`, display-resample sync tuning.
- HDR passthrough, ICC profiles, custom tone mapping.
- A dedicated render thread with a shared GL context.
- Software render API fallback. If GL cannot be created, Cerium reports the failure; it does not
  silently degrade to a CPU blit path.
- Multiple windows, multiple render contexts, picture-in-picture, video walls.
- Transparent video or compositing the desktop through the video plane.

Each has a reason in the ADRs. None is exposed as a settings toggle that does nothing.

## 15. Open technical questions

1. Does `App::on_exit` run before the GL context is destroyed in eframe 0.37 on both backends?
   Prove with a GL call in a test app in M0.
2. Which raw display handle does winit expose on X11 in this build — Xlib or Xcb? Verify at
   runtime and implement the conversion only if needed.
3. Does the X11 `Display*` from winit remain valid for the process lifetime under eframe? The
   header requires it for the render context lifetime; verify and, if not, obtain an independent
   display connection.
4. Does `mpv_render_context_render` on the egui paint thread hold the core long enough to stall
   UI input at 4K? Measure; if it does, revisit the render-thread decision before 1.0.
5. Is `BeginResize` reliable on Wayland in winit 0.30 across KDE and GNOME? If not, implement
   manual resize via `ViewportCommand::InnerSize` with a pointer grab, which is worse but
   portable.
