# Constitution  -  Pakhsh

Principles that implementation decisions must follow. Anything that contradicts them needs a fresh discussion.

## 1. mpv is the engine, not a competitor

All decoding, filtering, subtitles, sync and GPU rendering belong to libmpv. Do not write a decoder, demuxer or video pipeline in Rust. Rust code owns the UI, application state and commands sent to mpv.

## 2. Performance before features

No feature is added if it costs the frame path. Rendering must not allocate in the hot loop. Target: 4K / 144 Hz playback without dropped frames.

## 3. UX is the reason this project exists

The UI must not resemble mpv's default OSC. Spacing, typography and motion are intentional. Every element has one job; no decorative buttons.

## 4. One window, one OpenGL context

Video and controls render into the same surface. A separate mpv window and reliance on `--wid` are forbidden  -  CachyOS may run native Wayland.

## 5. Stay small and readable

Use the fewest crates and the least abstraction that finish the job. No logging framework, complex settings, plugins or library management until there is a real need.

## 6. Documentation precedes code

Every architectural decision is recorded in `docs/research/` and the design document before implementation.

## 7. Spec Kit layout

Keep the documentation structure compatible with Spec Kit (`.specify/memory/`, `specs/<feature>/`) so the `/speckit-*` workflow can be adopted directly later.

## 8. English UI

The application interface is English and LTR. Chat with the user may be Persian; product strings are not.
