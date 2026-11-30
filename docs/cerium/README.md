# Cerium — product and engineering specification

**Status:** draft for approval. This is a specification set, not an implementation plan.
**Baseline:** Pakhsh `core-player` branch, commit `c8112f9`, working tree clean at the start of the audit.
**Date:** 2026-11-30.

Cerium is the product name for the next phase of the player currently called Pakhsh. The code
name, crate, window title and documentation stay `pakhsh` until the rename is approved and the
implementation phase begins.

## The decision in one page

1. **Keep the rendering approach.** `eframe` + `egui_glow` + `libmpv2` + the system libmpv,
   with video drawn into the application's own OpenGL surface through the libmpv render API.
   The audit found concrete reasons to keep it and concrete defects to fix, not a reason to
   replace the stack.
2. **Fix the foundation before adding features.** The current render context outlives its
   borrowed player through a `transmute` and a raw pointer; hardware decoding is disabled; file
   loading can block the UI for one second. These are P0 defects.
3. **Cerium 1.0 is a local player, not a media centre.** Playback, subtitles, audio tracks,
   playlist, recent files, resume, chapters, speed, settings, shortcuts, and a coherent window.
   No library, network, plugins, themes, MPRIS, or single-instance behaviour in 1.0.
4. **One identity.** The Cerium mark, warm off-white on near-black, a single amber accent, and
   Instrument Sans with IBM Plex Mono for timecode. Amber is reserved for state, not decoration.
5. **Every control is real.** A setting ships only when it maps to a verified application or
   libmpv behaviour, has a typed range, a default, an apply mode, and a defined failure path.

## Reading order

| File | What it answers |
| --- | --- |
| [00-audit.md](00-audit.md) | What exists today, what is fragile, and what is stale |
| [01-vision.md](01-vision.md) | What Cerium is for, and what it refuses to be |
| [02-requirements.md](02-requirements.md) | Functional and non-functional requirements, P0–P3 |
| [03-roadmap.md](03-roadmap.md) | Sequence, release gates, risks |
| [04-architecture.md](04-architecture.md) | System, rendering, threading, lifecycle, errors |
| [05-settings.md](05-settings.md) | The typed settings schema and three-level model |
| [06-ui-ux.md](06-ui-ux.md) | Design system, screens, states, interaction, accessibility |
| [07-branding.md](07-branding.md) | Mark, palette, typography, iconography, voice, assets |
| [08-engineering.md](08-engineering.md) | Standards, unsafe policy, dependencies, performance, release |
| [09-linux.md](09-linux.md) | Desktop integration, compatibility, packaging |
| [10-adr.md](10-adr.md) | Architecture decision records with alternatives |
| [11-errors.md](11-errors.md) | Error taxonomy, recovery, panic policy, messages |
| [12-testing.md](12-testing.md) | Test levels, media fixtures, stress, soak, evidence |
| [evidence/](evidence/) | Dated runtime and performance evidence |
| [assets/](assets/) | Mark, app icon, light/dark/mono variants, lockups |

## What needs approval

- The architecture verdict and the P0 fix list in [00-audit.md](00-audit.md).
- The Cerium 1.0 scope and P0–P3 split in [02-requirements.md](02-requirements.md).
- The settings schema in [05-settings.md](05-settings.md), including what is deliberately not exposed.
- The identity in [07-branding.md](07-branding.md) and the assets.
- Two open legal decisions: the project license (recommended GPL-3.0-or-later) and name clearance.

No product code, `Cargo.toml` change, or repository rename is part of this phase. The only
changes in this pass are documentation and brand assets.

## Evidence standard

The audit distinguishes three things throughout:

- **Verified:** read from the source at `c8112f9`, the installed libmpv headers, the crate
  sources, or measured on this machine.
- **Proposed:** a decision in this specification that still needs approval.
- **Assumption:** an expectation that must be tested, explicitly labelled.

Where the current documentation disagrees with the code, the code and the headers win.
