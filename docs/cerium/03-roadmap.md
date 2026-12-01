# Cerium — roadmap

**Status:** draft for approval.
**Basis:** the P0–P3 split in [02-requirements.md](02-requirements.md).

## Sequence

The roadmap is deliberately front-loaded with foundation work. A milestone is a gate, not a date:
each one ends with a verification that can fail, and the next milestone does not start until the
gate passes or the scope is formally reduced.

```
M0  Foundation        render ownership, hwdec, async load, events, error boundary, CI
M1  Window & state    window controls, resize, settings/session store, picker, recents, resume
M2  1.0 playback      tracks, subtitles, speed, frame step, loop, chapters, playlist, shortcuts
M3  1.0 interface     design system, settings UI, about, diagnostics, accessibility, errors
M4  1.0 release       packaging, desktop/MIME/AppStream, performance and soak evidence
M5  1.1              MPRIS, screenshots, A-B loop, delays, reorder/search, Flatpak
```

## M0 — Foundation

**Goal:** make the existing prototype safe, fast, and testable. No new user-facing features.

| Step | Work | Done when |
| --- | --- | --- |
| 0.1 | Render owner: context and player share one lifetime; `on_exit` shutdown; live flag; no raw pointer; GL objects freed on the GL thread. | A resize/exit stress test runs 500 cycles and 500 window closes with no crash; Miri/ASAN where feasible; code review of every `unsafe` block. |
| 0.2 | Hardware decode: pass X11/Wayland display, request `hwdec=auto-safe`, read `hwdec-current`, fall back cleanly, expose the state. | `hwdec-current` is a hardware decoder on the reference machine; video still plays when hwdec is forced off or broken. |
| 0.3 | Async load: `loadfile`, loading state, `file-loaded`/`end-file`, no UI block, timeout and cancel. | Opening a slow/failing file never blocks the UI thread more than 50 ms; event log shows the correct terminal state. |
| 0.4 | Event-driven state: one mpv event thread, property observation or debounced polling, track-based classification. | Audio-only `.mp4` and video `.mkv` classify correctly; no per-frame property storm in a trace. |
| 0.5 | Error boundary and diagnostics skeleton: typed errors, no `expect` on init, error screen with details/copy. | The error matrix in 02-requirements passes; a failed libmpv init produces a screen, not a panic. |
| 0.6 | Window interaction: controls, edge resize, click-through. | Mouse-only user can move, resize from all edges, minimize, maximize, restore, close; clicking a control never toggles playback. |
| 0.7 | Settings/session foundation: schema registry, typed store, atomic save, migration, validation. | Corrupt/half-written config loads defaults with a warning; round-trip and migration tests pass. |
| 0.8 | Build hygiene and CI: remove `libc`, disable unused eframe features, release profile, metadata, LICENSE/notices, fmt/clippy/test/build/validate. | CI is green from a clean checkout; `cargo clippy -- -D warnings`; release binary size recorded. |
| 0.9 | Baseline measurement: startup, idle, 1080p60/4K, seek, resize, memory. | Numbers recorded in `docs/cerium/evidence/` with hardware and method. |

**Gate:** every P0 requirement has a test or a documented manual check. No P1 feature work starts
before this gate. If 0.1 or 0.2 cannot be made stable, stop and re-evaluate the architecture
(ADR-001), do not paper over it.

## M1 — Window and state

**Goal:** the product shell. A user can open a file through the app, the window behaves like a
desktop window, and the app remembers the session.

| Step | Work | Done when |
| --- | --- | --- |
| 1.1 | File picker through the XDG portal, `rfd` fallback; Open action in empty state and menu. | Open works on Wayland and X11; cancel is a no-op; last folder is remembered. |
| 1.2 | CLI: multiple paths, `--help`, `--version`, `--fullscreen`, `--no-resume`, `--x11`; unknown flags fail. | CLI tests cover each flag and the unknown-flag exit code. `--x11` unsets `WAYLAND_DISPLAY` only when `DISPLAY` exists. |
| 1.3 | Recents and resume: canonical path + size + mtime key, debounced atomic writes, clear history. | Resume respects a changed file; clear-history deletes the record; the recent list survives a crash. |
| 1.4 | Window geometry: size, maximized, X11 position only, fullscreen state not persisted across launches. | 100 open/close cycles restore the geometry without drift or off-screen positions. |
| 1.5 | Playlist persistence and current index; removal semantics; autoplay off at end. | Restart restores queue and index; removing the current item selects the next item or stops cleanly. |
| 1.6 | Volume/mute persistence and the 100/130 volume decision. | No surprise unmute; the persisted value is clamped and validated. |

**Gate:** a complete open → play → quit → relaunch → resume session works with the mouse and
with the keyboard. Settings store has no untyped values.

## M2 — 1.0 playback

**Goal:** the playback feature set in the requirements, using mpv capabilities that were verified
against the installed option list.

| Step | Work | Done when |
| --- | --- | --- |
| 2.1 | Transport completion: speed, frame step, stop, replay, loop file/playlist. | Each maps to a verified mpv command/property; the UI state matches the engine. |
| 2.2 | Chapters: list, markers, prev/next, title. | Works on a chaptered file; no layout shift on a file without chapters. |
| 2.3 | Tracks: audio/subtitle selection, preferred languages, external subtitle auto-load, “no audio”. | Track labels come from mpv metadata; selection survives a file with the same language preference. |
| 2.4 | Subtitle basics: visibility, size, vertical position, background opacity. | Changes apply live through verified options; reset works. |
| 2.5 | Audio device selection, live list, fallback. | Device switch during playback behaves per the defined apply mode; a removed device falls back with a message. |
| 2.6 | Media information panel. | Read-only, copyable; shows current hwdec and renderer truthfully. |
| 2.7 | Shortcut registry, defaults, editor, conflict detection, persistence. | Every core action is reachable; conflicts are rejected; typing in a field never triggers an action. |

**Gate:** the keyboard-only session from the vision passes on video and audio files. No feature
in this milestone uses a guessed extension or a magic constant.

## M3 — 1.0 interface

**Goal:** the Cerium look and the honesty layer: settings UI, errors, diagnostics, about,
accessibility.

| Step | Work | Done when |
| --- | --- | --- |
| 3.1 | Design tokens and components: colour, type, spacing, radii, motion, focus/hover/active/disabled. | A component gallery renders every state; the layout stays usable at 360 × 260; contrast and focus checks pass. |
| 3.2 | Settings UI: Standard/Expert/Advanced, search, reset, apply-mode badges, restart banner. | Every row maps to a schema entry with a real apply path; no dead control. |
| 3.3 | Error states with details and next action; loading and empty states finalised. | Error matrix passes; copy is reviewed; no raw engine string as the primary message. |
| 3.4 | About and diagnostics: versions, renderer, display, scale, hwdec, codecs, drops, copy. | Snapshot contains the required fields and no file paths at info level. |
| 3.5 | AccessKit labels, roles, values, focus order; reduced motion. | Full keyboard session with a screen reader on at least one desktop; no unlabelled custom control. |
| 3.6 | Branding applied: mark, app icon, window identity, typography, empty state. | 16/32/48/256 icons legible; the app is recognisable without the play triangle; no SF Pro. |

**Gate:** a person who has not read the docs can open, play, change a subtitle and find a setting.
The settings audit finds zero fake or unbound controls.

## M4 — 1.0 release

**Goal:** distributable software.

| Step | Work | Done when |
| --- | --- | --- |
| 4.1 | Desktop entry, hicolor icons, MIME XML, AppStream metainfo. | `desktop-file-validate`, `appstreamcli validate`, icon theme lookup pass. |
| 4.2 | Packaging: PKGBUILD for Arch/CachyOS; document the source build; Flatpak deferred to 1.1. | A clean chroot build installs and launches; dependencies are declared, not bundled blindly. |
| 4.3 | License and notices: project license, libmpv/FFmpeg/egui attribution, font OFL files. | `LICENSE`, `NOTICE`, font licenses in the package; legal review of the GPL/LGPL implications. |
| 4.4 | Performance and soak evidence: the budgets in 02-requirements. | Results recorded with hardware, build hash and method; regressions have an owner. |
| 4.5 | Release candidate review: requirement traceability, open bugs, known limitations. | Every P1 requirement is verified or explicitly deferred with approval. |

**Gate:** the 1.0 acceptance criteria in 02-requirements are all true on the reference machine, and
the matrix in [09-linux.md](09-linux.md) has been exercised on at least two desktops (KDE Wayland
and one X11 or GNOME Wayland session).

## M5 — 1.1

Only after 1.0 has real use. Candidate order, by user value per risk:

1. MPRIS and media keys (desktop integration; low render risk).
2. Screenshots and A-B loop (small, self-contained).
3. Subtitle/audio delay persistence and advanced subtitle styling.
4. Playlist reorder/search and multi-select.
5. Screensaver inhibit and single instance.
6. Flatpak and a second distribution package.
7. HDR/ICC and display-sync investigation; only ship toggles for what is verified.

## Release gates (all milestones)

A milestone cannot be declared done unless:

- `cargo fmt --check` passes.
- `cargo clippy --all-targets -- -D warnings` passes (the current 8 warnings are cleared in M0).
- All tests pass from a clean checkout, including the render smoke test.
- No new `unsafe` block lacks a `SAFETY` comment and a test or stress scenario.
- No new dependency lacks a justification in the ADR/engineering doc.
- The changelog and relevant docs are updated in the same change.
- Performance-sensitive changes include before/after numbers on the reference machine.

## Risks and mitigations

| Risk | When it bites | Mitigation |
| --- | --- | --- |
| Render ownership fix reveals deeper eframe/GL constraints | M0 | Timebox a spike; if the GL callback cannot be made safe, evaluate a dedicated GL surface owner before building features. Do not proceed on a known-unsound base. |
| Hardware decode is unreliable across drivers | M0–M4 | `auto-safe`, fallback, truthful state, matrix testing; never present hwdec as guaranteed. |
| Wayland frameless limitations (no shadow, no positioning) | M1 | Accept and document; draw the hairline; no fake shadow; test on KDE and GNOME. |
| Settings scope creep | M3 | The schema is the contract; a new row needs schema + apply + test. Advanced is curated. |
| Subtitle styling expands into a full ASS editor | M2–M3 | Basic five controls in 1.0; the rest is P2. |
| Packaging and license block release | M4 | Licence decided: GPL-3.0-or-later. Notices and metadata must still ship and be validated in CI. |
| Performance regressions from the UI layer | Continuous | Budgets, drop counters, soak test in CI or a scheduled job. |
| Scope drift toward a library/media centre | Continuous | P3 boundary; any promotion needs an ADR and approval. |
| Name conflict | Before public release | Clearance check; identifiers are `cerium`. |

## What is explicitly not scheduled

Library scanning, network playback, plugins, a light theme, Windows/macOS, telemetry, accounts, cloud
sync, editing, casting. They are not “phase 2”; they are outside the product in this roadmap.
