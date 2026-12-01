# Filenames, cover art, and playback UI rate — 2026-12-01

Status: follow-up to [M3.5](2026-12-01-m3.5-polish.md). Working tree on top of `8dcc8b5`, debug
build, Xvfb with llvmpipe. Three user reports were investigated and fixed: the UI drops to the
video frame rate during playback, embedded cover art is not shown for audio files, and non-Latin
file names are empty or in the wrong order. No performance claim on real hardware is made here.

## Machine and harness

Same reference machine and harness as the M3.5 run: `Xvfb :99` at 1920×1080,
`LIBGL_ALWAYS_SOFTWARE=1`, no window manager, 1280×720 window at (0, 0), isolated
`XDG_CONFIG_HOME`/`XDG_STATE_HOME` under `/tmp/opencode/cerium`. Fixtures: `chaptered.mp4`
(30 s, 24 fps), `cover3.flac` (30 s FLAC with an attached cover, generated with
`assets/icons/cerium-256.png` so the cover is unmistakable), `کاور آزمایشی.flac` (the same file
under a Persian name), `فیلم-آزمایشی.mp4`, and `日本語のファイル.mp4`.

Test counts at this source: `cargo test --offline` → 130 lib, 2 mpv, 11 playback, 1 thumbnail;
all pass. `cargo clippy --offline --all-targets -- -D warnings` and `cargo fmt --check` are clean.

## 1. UI rate during playback

Symptom: the interface felt locked to the video rate while playing and returned to normal when
paused. The `ui-fps` line in the log matched `vf-fps` exactly (24.0), which pointed at the render
call rather than the repaint timer.

Cause: `mpv_render_context_render` blocks until the next video frame's due time. libmpv defaults
`video-timing-offset` to `0.05`; libmpv2 exposes no `BlockForTargetTime` render parameter here, so
the option is the supported knob.

Fix in `Player::new`:

```rust
init.set_option("video-timing-offset", "0")?;
```

`FrameRate::Auto` now returns `Duration::ZERO`, and the app's repaint branch calls
`ctx.request_repaint()` instead of `request_repaint_after`, so Auto follows vsync. `30`–`144` keep
their minimum-interval behaviour.

Measured on `chaptered.mp4`, one run, same window and environment:

| Build | vf-fps | ui-fps (10 s) | ui-fps (20 s) |
|---|---|---|---|
| before `video-timing-offset=0` | 24.00 | 24.0 | — |
| after | 24.00 | 69.9 | 76.0 |

The 30 and 60 settings measured 42.8 and 55.6 ui-fps respectively under llvmpipe; the software
renderer, not the app, is the ceiling there. The earlier 24.0 sample is the bug; the fix is
confirmed by the rate rising above the 24 fps source with the same file and build profile.

## 2. Embedded cover art

`has_album_art()` reports a video track with `albumart=yes`, independent of `has_real_video()`.
`PlaybackState.has_cover` carries it, and `view_for_state` selects the video canvas when
`has_video || has_cover`, so mpv's default `audio-display=embedded-first` paints the cover with
the normal transport, seek bar and centre play button. Log at load:
`tracks: video=false cover=true audio=1 subtitles=0`.

Verified with `cover3.flac` / `کاور آزمایشی.flac`: the cover fills the canvas letterboxed at
720×720, duration 00:30, pause/play and seek work, and the media information panel still classifies
the file as audio-only (`fa-cover5.png`). The transparent corners of the PNG test cover composite
white; that is the fixture, not the app.

## 3. Non-Latin file names

Two separate failures:

- **Missing glyphs.** The bundled Instrument Sans/IBM Plex Mono do not cover CJK or Arabic. eframe
  now enables `system_fonts`, so egui resolves missing glyphs through fontconfig per glyph. A
  Japanese name (`日本語のファイル.mp4`) renders in the recents list (`fa4.png`).
- **Bidi order.** epaint 0.37 has no bidi pass. It splits text at font changes and shapes each
  piece on its own: an RTL piece is reversed but still advanced left to right. Passing raw Persian
  shows each word reversed in logical order; reordering bidi *runs* alone is not enough because
  epaint splits each run again at spaces and punctuation.

`display_text()` now emits each RTL run with its word/punctuation groups reversed while every
group keeps logical characters. HarfBuzz reverses each group at paint time, so the words land in
reading order. LTR text is returned untouched (the function borrows and allocates only when RTL
is present). It is applied to the window's file-name label, the recents list, the loading screen,
playlist rows and the missing-file notice. The OS window title and copied diagnostics keep the
logical string.

Unit test `rtl_names_are_reordered_without_reversing_the_glyph_run` pins the three shapes:

```text
فیلم.mp4             → mp4.فیلم
فیلم-آزمایشی.mp4     → mp4.آزمایشی-فیلم
کاور آزمایشی         → آزمایشی کاور
```

Rendered evidence was compared against Pango, which implements the full algorithm:
`pango-view --rtl --text="فیلم-آزمایشی.mp4"` and the same for the Persian title. The recents row and
the player's title label match the reference word order (`fa4.png`, `fa-cover5.png`). Reading the
name in the app previously produced swapped words, the same string pango places differently.

## Limitations

- No real GPU, Wayland session or compositor pacing was measured; Xvfb/llvmpipe cannot represent
  display pacing. The claim is the UI rate no longer tracks the 24 fps source, not a hardware
  frame-rate number.
- The bidi reordering is applied to the surfaces listed above. The media-information block and
  copied diagnostics stay logical text because they are monospaced, copyable, and row-aligned.
- Scripts with no fontconfig-covered font still render as tofu; no additional font is bundled.
- The strict M3 human gate, the screen-reader session and the icon/theme licence decisions remain
  open from the M3.5 record.
