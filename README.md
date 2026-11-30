# Pakhsh

A desktop media player for CachyOS built on **libmpv** with a **Rust** user interface.

> **Status: research and documentation phase.** No product code or `Cargo.toml` exists yet.

## Goal

mpv is an excellent playback engine but its UI/UX does not fit the author's taste. Pakhsh is a graphical shell that renders video **inside its own window** and owns the entire user experience, while leaving decoding, filtering and rendering to mpv. The interface language is **English**, LTR.

## Proposed architecture (pending approval)

`eframe` + `egui_glow` (OpenGL) ← paint callback ← `libmpv2-rs` ← system `libmpv`.

Rationale: maximum performance (all video work stays in mpv) plus full design freedom.

## Documentation layout

| Path | Purpose |
| --- | --- |
| `.specify/memory/constitution.md` | Project principles (Spec Kit style) |
| `specs/001-core-player/spec.md` | Draft spec for the first release |
| `docs/superpowers/specs/2026-11-30-pakhsh-design.md` | Full design doc with the considered approaches |
| `docs/research/01-mpv-core.md` | libmpv integration research |
| `docs/research/02-gui-and-performance.md` | GUI stack and performance research |
| `docs/research/03-ui-ux.md` | UI/UX direction and design tokens |
| `docs/research/04-spec-kit-workflow.md` | How GitHub Spec Kit is being used |

## Measured environment (this machine)

- CachyOS, kernel `7.3.6-3-cachyos`
- `mpv v0.42.0`, `libmpv.so.2` (ABI `2.6.0`), headers present in `/usr/include/mpv/`
- Rust `1.99.1` installed; the `rustup` proxies are broken in this execution environment (see `docs/research/01-mpv-core.md`)

## Next steps

1. User approves the design document.
2. Convert it into an implementation plan (equivalent to Spec Kit `/speckit-plan`).
3. Write code only after a separate approval.
