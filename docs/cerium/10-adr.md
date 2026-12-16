# Cerium — architecture decision records

**Status:** proposed. An ADR is accepted only with the specification set. Supersede with a new
record; do not rewrite an accepted one.

---

## ADR-001 — Keep eframe + egui_glow + libmpv

**Status:** proposed.
**Context:** The prototype already renders libmpv through the libmpv OpenGL render API into an
egui paint callback. The brief requires a custom, minimal interface, native Wayland and X11,
reliable playback, and no second window. The alternatives all have known costs.

**Decision:** Keep `eframe` as the window/event/GL host, `egui_glow` as the painter, `libmpv2`
with the system `libmpv`, and the libmpv render API for video. Do not introduce a second UI
toolkit, a child mpv process, or a wgpu path in 1.0.

**Consequences:**

- Positive: full control of layout and type; one GL surface; no `--wid`; proven on Linux; the
  video path is mpv's own colour conversion and scaling; small dependency set.
- Negative: we own the render-context lifetime and GL state; eframe's immediate-mode loop must be
  kept event-driven; no native widgets means accessibility work is manual (AccessKit).
- Neutral: the interface will not look like GTK or Qt, which is the point.

**Alternatives:**

| Alternative | Rejected because |
| --- | --- |
| GTK4/libadwaita | Constrains the custom design, adds a large C stack, and still needs the same render API plumbing for embedded video. |
| Qt/QML | Strong media toolkit, but C++/QML build, licensing, and Qt idioms; the design would fight the toolkit. |
| mpv child process + `--wid` | X11-only embedding or a second window; breaks native Wayland; reintroduces the problem. |
| wgpu custom renderer | New video interop path, more unsafe code, no product benefit now. |
| Electron/web UI | Wrong resource profile, no direct libmpv render integration. |

**Revisit if:** eframe cannot provide a safe render-context lifecycle, native Wayland regresses,
or the UI thread cannot meet frame pacing after measurement.

---

## ADR-002 — One frameless window with custom chrome

**Status:** proposed.
**Context:** The brief asks for a full-bleed video and a distinct identity. Linux decorations are
inconsistent across desktops, and a decorated window cannot draw the rounded mask and hairline
the design calls for. Frameless windows on Wayland have no native shadow and no client-side
positioning.

**Decision:** One frameless window. Draw the rounded mask, hairline, title bar, and window
controls in the app. Implement drag, double-click maximize, edge/corner resize, minimize,
maximize/restore, close, and fullscreen. Accept the missing native shadow on Linux and document
it; do not fake a shadow. Do not restore position on Wayland.

**Consequences:**

- Positive: the video is truly full-bleed; the identity is consistent; the chrome can auto-hide.
- Negative: we implement window controls and resize hit-testing; compositor differences; no
  shadow; accessibility of custom controls is our job.
- Risk: `BeginResize` support on Wayland; fallback to manual resize if needed.

**Alternatives:** native decorations (rejected: inconsistent and breaks the full-bleed mask);
CSD via a toolkit (rejected: same as ADR-001); a borderless window with no controls (rejected:
mouse users cannot close or resize).

**Revisit if:** a desktop environment provides a reliable, stylable CSD that matches the design,
or frameless resize proves unstable on a supported compositor.

---

## ADR-003 — Event-driven playback state, not per-frame polling

**Status:** proposed.
**Context:** The prototype polls `path`, `time-pos`, `duration`, `pause`, `eof-reached`,
`volume`, `mute`, `track-list/count`, `aid`, and `sid` every frame. This is unnecessary work, and
the load path blocks for up to one second waiting for `duration`. Track classification uses a file
extension allowlist.

**Decision:** Use libmpv events and property observation for discrete state. Keep a
lock-protected snapshot written by callbacks. Observe `time-pos` and interpolate between
observations while playing; repaint the progress while the chrome is visible, with a configurable
redraw floor (`.interface.frame_rate`; `auto` follows the display and 30–144 cap it) that changes
UI smoothness only, never video frame rate or engine timing. A hidden chrome is repainted by video
frames alone. Set `video-timing-offset=0` so the render API never
blocks the UI thread until a video frame's due time. Load asynchronously with a load id, a loading
state, and `FileLoaded`/`EndFile` completion. Classify audio-only from the loaded track list
(`has_real_video` or an album-art stream), not the extension.

**Consequences:**

- Positive: no UI freeze on open; correct classification; less property traffic; cancellation
  becomes possible.
- Negative: more state machinery and event-ordering tests; interpolation must resync on seek,
  pause, and file change.
- Constraint: callbacks only write the snapshot and request a repaint; they never call libmpv or
  GL.

**Alternatives:** keep polling but throttle (rejected: still guesses duration and blocks);
dedicated event thread (possible later, but the wakeup callback plus a non-blocking drain is
enough for one player).

**Revisit if:** event delivery through the binding proves unreliable for a property, or the UI
needs sub-100 ms state that observation cannot provide.

---

## ADR-004 — One render-session owner; bounded unsafe; no raw pointer callback

**Status:** proposed.
**Context:** `RenderContext<'a>` borrows the `Mpv` core by type, and Rust cannot store both in one
struct without self-reference. The current code transmutes to `'static`, relies on field drop
order, and casts a raw pointer back inside a `Send + Sync` callback. A queued callback after
shutdown is a use-after-free. The GL objects are deleted in `Drop` without proving the GL context
is current.

**Decision:** Introduce `RenderSession`, owned once per process:

- It owns the `Mpv` core, the `RenderContext<'static>`, the target FBO/texture, the native display
  handle, and a `live: AtomicBool`.
- Construction is private to the render module; the one `transmute` is documented with its two
  invariants: free the context before the core, and keep the original GL context current for every
  render call.
- The paint callback captures `Arc<RenderSession>`, not a raw pointer, and returns immediately if
  `live` is false.
- `shutdown()` runs on the GL thread from `App::on_exit`, sets `live=false`, frees the render
  context, deletes the target, and drops the core. It is idempotent.
- **Assumption:** eframe 0.37 calls `on_exit` before destroying the GL context. This is verified
  in M0 with the render smoke test; if false, the design falls back to the last safe paint and
  leaks rather than frees (see [04-architecture.md](04-architecture.md) §12).
- If shutdown is missed, `Drop` logs and leaks the context/core instead of freeing GL objects on
  an unknown thread.
- `RenderSession` is the only type with `unsafe impl Send + Sync`, justified by thread affinity.

**Consequences:**

- Positive: no use-after-free from queued callbacks; one auditable unsafe module; clean teardown;
  resize and fullscreen can recreate the target without touching the context.
- Negative: one deliberate leak-on-miss path; the session asserts main-thread affinity in debug.
- Cost: a small amount of unsafe code is unavoidable; it is now bounded and tested.

**Alternatives:**

| Alternative | Why not |
| --- | --- |
| `ouroboros`/self-referential crate | Hides the same invariant behind a proc macro and a dependency; does not solve callback ownership. |
| Leak the `Mpv` with `Box::leak`, keep `RenderContext<'static>` | Removes the transmute but adds a manual deallocation contract and still needs callback ownership; not simpler. |
| Keep the raw-pointer callback with a live flag | The flag can be freed with the session; ownership is still unsound. |
| Dedicated render thread with a shared GL context | eframe does not expose a shareable context; platform EGL/GLX work; deferred (ADR-006). |

**Revisit if:** eframe changes its callback/teardown contract, a safe self-referential pattern
becomes available without cost, or ASAN finds a lifetime bug the design missed.

---

## ADR-005 — Hardware decoding on by default, with display handle and fallback

**Status:** proposed.
**Context:** The app never sets `hwdec`, so libmpv stays at `no`; 1080p60 software decode uses
~61% of one core on the reference machine. `render_gl.h` requires the native display for
Intel/Linux hwdec; the render context currently passes neither X11 nor Wayland. The installed
binding exposes `X11Display` and `WaylandDisplay`.

**Decision:** Default `hwdec=auto-safe`. Pass the native display to the render context at
creation. Read `hwdec-current` and `hwdec-interop` after load and display the truth. If the display
handle is unavailable, force software decode and log why. If a decoder fails, let mpv fall back
and report software decoding.

**Consequences:**

- Positive: large CPU reduction where the driver supports it; a visible, honest state; no
  zero-copy claim without measurement.
- Negative: driver-specific failures; the display handle must outlive the render context; hybrid
  graphics can pick a different GPU than the one driving the window.
- Constraint: the UI must never show “hardware decoding on” based on the request; only on
  `hwdec-current`.

**Alternatives:** default `hwdec=no` (rejected: defeats the performance promise); `hwdec=auto`
(rejected: can enable unsafe decoders); force VAAPI/NVDEC (rejected: not portable).

**Revisit if:** a supported driver cannot provide stable zero-copy, or the display handle cannot
be kept valid; then ship copy-back as the default and document it.

---

## ADR-006 — Render on the UI/GL thread in 1.0; no advanced control

**Status:** proposed.
**Context:** mpv recommends a separate render thread. eframe owns the GL context on the main
thread, and the paint callback is the only supported hook. Advanced control requires a strict
no-wait guarantee that a shared UI thread cannot make.

**Decision:** Render inside the egui paint callback on the main/GL thread, with no
`MPV_RENDER_PARAM_ADVANCED_CONTROL`. Do not call normal libmpv commands inside the callback.
Request repaints from mpv's update and wakeup callbacks. Instrument frame drops and callback
duration.

**Consequences:**

- Positive: no second GL context, no EGL/GLX share-context platform code, no deadlock promise we
  cannot keep; the video is composited in the same pass as the UI.
- Negative: a busy UI can delay a video frame; the mpv “preferred” threading model is not
  satisfied; cannot use frame timing/report_swap.
- Mitigation: keep paint cheap, measure drops, revisit with ADR-006a if the budget fails.

**Alternatives:** dedicated render thread with a shared context (deferred: real platform work);
advanced control on the UI thread (rejected: deadlock risk); software render API (rejected: slow,
CPU colour conversion).

**Revisit if:** 4K playback shows UI-induced drops, or a future feature needs frame timing.

---

## ADR-007 — Typed settings registry; three levels; no raw mpv options

**Status:** proposed.
**Context:** The brief requires real, validated, documented settings with defaults, apply modes
and unsupported states. A raw mpv option editor would be easy to build and impossible to
guarantee. Settings and session state have different failure costs.

**Decision:** A typed registry is the single source for the UI, defaults, validation, apply mode
and docs. Standard, Expert and Advanced are curated levels. Advanced is not a key/value editor.
Preferences live in `settings.toml` under XDG config; recents/resume/playlist/window live in
`session.toml` under XDG state. Atomic writes, schema version, migrations, corruption recovery.

**Consequences:**

- Positive: no fake controls; every row has a test; UI and docs cannot drift; corrupt settings do
  not kill playback.
- Negative: adding a setting costs schema + apply + UI + test; some mpv options are deliberately
  unavailable; power users cannot set arbitrary options.
- Constraint: a setting whose apply path is unknown is not shipped.

**Alternatives:** raw `mpv.conf` include (rejected: unvalidated, unreproducible); a single
settings/state file (rejected: losing state is not losing settings); two UI levels (rejected: the
brief asks for three and the Advanced curation is real).

**Revisit if:** a legitimate use case needs an option outside the registry, or the schema becomes
a maintenance burden; add a debug-only env override for developers, not a UI.

---

## ADR-008 — Cerium 1.0 is a local player, not a media centre

**Status:** proposed.
**Context:** Scope creep is the largest delivery risk. Library, network, plugins, MPRIS and
single-instance are all adjacent and all expand the surface.

**Decision:** 1.0 ships local playback, tracks, subtitles (basic styling), playlist, recents,
resume, chapters, speed, frame step, loop, settings, shortcuts, diagnostics and Linux desktop
integration, plus the six dark palettes and optional custom accent promoted by ADR-011. Library,
network/URLs, yt-dlp, plugins, a light theme, a skin engine or theme marketplace, MPRIS, media
keys, single instance, screenshots, A-B loop, HDR, Flatpak and other platforms are out of 1.0.
Some are P2; none may delay the gate.

**Consequences:**

- Positive: a finishable release with a clear promise; the foundation is fixed before the surface
  grows.
- Negative: users who expect a media centre will be disappointed; some “obvious” desktop
  integrations wait.
- Rule: promotion requires a new ADR and a scope review; a “small toggle” cannot smuggle a P3
  feature into 1.0.

**Alternatives:** ship a broader 1.0 (rejected: current foundation is not stable enough); ship a
narrower 0.9 with no settings (rejected: the brief requires real settings and the product needs
them).

**Amendment 2026-12-01:** MPRIS, media keys, screenshots and A–B loop were promoted into 1.0
after the foundation held and the gaps proved small and self-contained. The rest of the decision
stands.

**Revisit after:** 1.0 is stable and used; then the P2 list in the roadmap in order.

---

## ADR-009 — Licence: GPL-3.0-or-later

**Status:** accepted 2026-12-01.
**Context:** libmpv/FFmpeg on Arch are distributed under `GPL-2.0-or-later AND LGPL-2.1-or-later`.
The render API links the system library. The fonts are OFL. The brand assets have a separate
proposed licence.

**Decision:** License the application code under GPL-3.0-or-later. Ship `LICENSE`, `NOTICE`, the
font OFL files, and third-party attributions. Do not bundle libmpv or FFmpeg in the 1.0 package.

**Consequences:**

- Positive: compatible with the GPL/LGPL libmpv build; simple for a Linux desktop application;
  aligns with the ecosystem.
- Negative: copyleft; some users or distributions may object; a permissive licence would require
  an LGPL-only libmpv build and a legal review.
- Constraint: the brand assets are not automatically GPL; their licence is separate.

**Alternatives:** MIT/Apache-2.0 (rejected for the default build: incompatible with GPL libmpv);
LGPL-2.1-or-later (possible only if the linked libmpv is LGPL and the distribution can guarantee
it; not the default); dual licensing (out of scope).

**Revisit if:** legal review shows the target libmpv build is LGPL-only and a permissive licence
is desired, or a distribution requires a different arrangement.

---

## ADR-010 — Packaging: source/PKGBUILD first; Flatpak deferred

**Status:** proposed.
**Context:** Cerium targets CachyOS/Arch first. Flatpak requires sandbox-compatible paths, GPU
access, portal integration, and an mpv/FFmpeg runtime or bundled libmpv. MPRIS and single instance
also need D-Bus work.

**Decision:** 1.0 ships a source build and an Arch PKGBUILD, with desktop entry, icons,
metainfo and MIME associations. Flatpak, Debian/Fedora packages, MPRIS, media keys, single
instance and screensaver inhibit are P2.

**Consequences:**

- Positive: the first release is testable in the target environment; no sandbox variables before
  the app is stable.
- Negative: users on immutable distributions wait; no desktop media widget integration in 1.0.
- Constraint: paths and IPC are written so a sandbox is possible later (XDG, portal picker, no
  `$HOME` writes).

**Alternatives:** Flatpak first (rejected: adds a second packaging/runtime matrix before the app
is stable); AppImage (rejected: bundling libmpv/FFmpeg has licence and driver implications);
static binary (rejected: libmpv and GPU drivers are system components).

**Revisit after:** 1.0 is stable; Flatpak is the first P2 packaging target.

---

## ADR-011 — Six dark themes and a validated custom accent in 1.0

**Status:** proposed.
**Context:** The 1.0 boundary originally excluded themes (ADR-008), because a theme engine can
become a skin engine: arbitrary CSS-like overrides, layout drift, unreadable user colours and
per-theme bug reports. At the same time, the interface already routes every colour through
`theme.rs`, and users asked for palette choice without asking for layout control.

**Decision:** Ship six curated dark palettes — Cerium, Gruvbox, Nord, Catppuccin Mocha, Tokyo
Night and Dracula — as plain token data in `src/ui/theme.rs`. A theme replaces colour tokens only:
background, surfaces, text, hairlines, accent family, danger family and their soft variants.
Layout, spacing, typography, motion and component geometry never change. Each palette is
contrast-tested: body text ≥ 7:1 and accent ≥ 4.5:1 against both `bg` and `surface`.

A user may set `interface.custom_accent` as `#RRGGBB`. The stored value is exact; rendering
derives hover, pressed and soft variants and lightens the colour until it reaches 4.5:1 on both
surfaces. Invalid hex is ignored with a warning; unknown theme and frame-rate values fall back to
`cerium`/`auto` instead of rejecting the settings file. The brand mark keeps its off-white arc and
amber tick on every palette.

Out of scope in 1.0: light themes, a skin engine, per-token user overrides, importing palettes,
and a marketplace. Those need their own design review, not a toggle.

**Consequences:**

- Positive: real choice without letting users build an unreadable UI; one registry keeps UI,
  settings and docs aligned; every palette has automated contrast evidence.
- Negative: six palettes multiply visual QA; third-party palette values carry attribution and
  licence obligations (data only, no code); a custom accent can still look wrong on a themed
  surface, so the 4.5:1 correction is mandatory, not advisory.
- Constraint: adding a palette costs data + contrast tests + a settings enum value; adding a
  token costs all six palettes.

**Alternatives:** keep Cerium only (rejected: the request is explicit and the token layer already
exists); arbitrary user palettes via CSS (rejected: unvalidated contrast and geometry drift);
light theme included (rejected: the dark token set is not an inversion and needs its own review).

**Revisit after:** 1.0 is stable; then consider a light theme as a designed palette, not an
inversion, and palette import only if it can be validated.
