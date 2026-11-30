# Research 2  -  GUI stack and performance

## GUI comparison

| GUI | mpv render connection | Design freedom | Native look | Note |
| --- | --- | --- | --- | --- |
| GTK4 / libadwaita (gtk-rs) | `GdkGLContext` + `glow` | medium | native GNOME | Solid, but limited to GTK widgets |
| iced (wgpu) | difficult (wgpu ↔ GL interop) | high | no | Dropped: interop adds cost |
| egui / eframe (`egui_glow`) | direct, same GL context | full | no (we build it) | **Chosen** |
| TUI | impossible for video |  -  |  -  | Dropped |

## Why egui_glow

`egui_glow` draws the UI with OpenGL and supports paint callbacks: arbitrary OpenGL code can run inside a frame. The same framebuffer egui draws into becomes the target of `mpv_render_context_render`. Consequences:

- Video and controls live in one surface and one window.
- No second window, no extra swap and no framebuffer copy.
- All Rust code; the only FFI boundary is libmpv.

The Cinebox project uses exactly this combination (`egui_glow` + mpv render API), so practical precedent exists.

## Render pattern

```
mpv update callback ──▶ egui_ctx.request_repaint()
egui paint callback ──▶ mpv_render_context_render(OPENGL_FBO)
mpv events/properties ──▶ UiState (time-pos, duration, pause, volume, tracks)
UiState + input ──────▶ mpv_command(...)
```

Notes:

- FBO size must track the widget/video region, including DPI scaling.
- `MPV_RENDER_PARAM_FLIP_Y` depends on egui's framebuffer orientation.
- Preserve the video aspect ratio inside its region in the layout.

## Performance budget

| Target | Value / behaviour |
| --- | --- |
| Video | no dropped frames at 144 Hz / 4K; decoding and scaling stay in mpv |
| Hot loop | no allocation, no lock contention on properties |
| Repaint | only when mpv has a new frame or the UI changed |
| Idle | CPU near zero, no constant timer |
| Allocation | property buffers built once and reused |

## Risks and mitigations

1. **GL context sharing**  -  egui_glow and mpv must share one context. If this fails, a small spike comes before the full architecture.
2. **ABI version**  -  libmpv 2.6.0 (mpv 0.42) is installed; the chosen crate must match it.
3. **Input**  -  the render API does not forward input, so each key/click is either consumed by the UI or sent to mpv as a command; the mapping will be defined in `main.rs`.
4. **UI language**  -  English/LTR, so no RTL shaping work is needed (explicit user decision).

## Notes on UI/UX

The visual direction is documented in `03-ui-ux.md`. General rule: motion is short and cancellable, controls fade over the video, and no element exists without a job.
