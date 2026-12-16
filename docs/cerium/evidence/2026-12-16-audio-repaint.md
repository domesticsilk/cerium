# Audio-only repaint rate — 2026-12-16

Status: follow-up to [the 0.3.2 repaint work](2026-12-15-playback-gpu.md). Removes the
display-rate repaint from audio-only playback.

## Cause

The `App::ui` repaint timer is skipped once the playback chrome fades out, but the audio deck
never fades out: `chrome_opacity` pins `View::AudioOnly` to opacity 1.0. The timer therefore
kept calling `ctx.request_repaint()` at the display refresh rate for the whole track, even
though the position only changes on the 100 ms poll and no UI animation is running. On the
144 Hz reference display that meant ~144 full-window paints per second while listening to music.

## Fix

`playback_repaint_interval` returns 100 ms for `View::AudioOnly`, matching `POSITION_POLL`.
Video keeps the existing rules: display-rate timer while chrome is visible, no timer when
chrome is hidden and mpv frames drive repaints. Clicks, pointer input, seek updates and egui
animations still request their own repaints, so the audio entrance, cover fade and queue
slide remain full-rate while they run.

## Measurement

Reference machine (`i7-13620H` / RTX 4050, 1920×1080 @ 143.88 Hz X11, release build, isolated
config/state, pointer parked off the window). Steady 10 s window after 12 s settle; CPU from
`/proc/<pid>/stat` as a percentage of one core, UI rate from the `stats:` log line.

| Media | Build | CPU (% of one core) | UI fps | RSS |
| --- | --- | --- | --- | --- |
| `tone.flac` (60 s, audio only) | before (0.3.3 `da09f9f`) | 16.7% | 143.9 | 213 MB |
| `tone.flac` | after | 3.1% | 9.9 | 213 MB |
| `v1080.mp4` (30 s, 1080p30 H.264) | before | 19.9% | 30.0 | 445 MB |
| `v1080.mp4` | after | 19.6% | 30.0 | 445 MB |

The video path is unchanged: its repaint rate matches `vf-fps` once the chrome is hidden.

## Ruled out

- Waking the UI from mpv's frame callback with a 33 ms or 100 ms `request_repaint_after`
  instead of 1 ms made no measurable difference to 1080p30 playback (19.6% vs 19.1–19.6%,
  UI fps 30.0 either way); mpv's frame timing already aligns the wake with the display.
- Selecting `nvdec` on the Linux reference machine fell back to software decode
  (`hwdec no`, 33.9% CPU) instead of enabling zero-copy, so leaving the default
  `auto-safe` (`nvdec-copy`, 19.3%) is correct there.

## Limits

- Linux/X11 on the reference machine only; the same `App::ui` branch applies on Windows, but
  real Windows 10/11 numbers were not measured here.
- The fix is a repaint-rate change, not a reduction in audio decode or memory use.
