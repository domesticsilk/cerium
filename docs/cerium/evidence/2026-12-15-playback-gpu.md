# Playback GPU load — 2026-12-15

Status: fixes the high 3D/GPU load reported on the Windows 0.3.0 build during video playback.

## Symptom and cause

With `interface.frame_rate = "auto"` (the default), `App::update` calls `ctx.request_repaint()`
on every pass while playing, so egui presents at the display refresh rate. Before 0.3.1, the
video paint callback called `mpv_render_context_render` on every one of those paints. libmpv
redraws the previous frame when no new frame is ready, so a 30 fps video still drove the full
mpv OpenGL video draw at 144 Hz (and the UI blit still ran at display rate).

Logs from 0.3.0 on the generated 640×360 30 fps H.264 MP4 (`long.mp4`):

| Build / host | Window | vf-fps | ui-fps | render-frames | paint-ms |
| --- | --- | --- | --- | --- | --- |
| 0.3.0, Wine 11.23 (Windows binary) | ~19 s | 30.00 | 143.9 | 2677 | 1921 |
| 0.3.1, Wine 11.23 (Windows binary) | ~19 s | 30.00 | 143.9 | 579 | 725 |
| 0.3.0, Linux, Intel GL | ~9.3 s | 30.00 | 137.3–140.8 | 1363–1401 | 602–700 |
| 0.3.1, Linux, Intel GL | ~9.3 s | 30.00 | 137.5–137.8 | 281–282 | 260–281 |

On Linux the same isolated-config runs (two each, alternating builds, `long.mp4`, process CPU
ticks over a 10 s window) moved total CPU from 26.4–30.4% of one core to 23.2–24.6%. GPU load
was not sampled on real Windows hardware; the render-frame count is the direct measure of the
removed work. With the fix `render-frames` tracks `vf-fps` (about 30/s) instead of the UI rate.

## Fix

`RenderSession` keeps an `AtomicBool` frame-pending flag. mpv's update callback sets it before
requesting a repaint, and both constructors start it true so the first paint renders. In
`paint_inner`, the flag is swapped to false (or forced true when the FBO target was recreated).
Only a pending frame or a recreated target clears and calls `mpv_render_context_render`; all
other paints blit the cached FBO to the window and change no settings. A render failure sets the
flag again for retry. Explicit `FrameRate` values and the UI's vsync-paced `Auto` behavior are
unchanged, and user settings files are untouched.

## 0.3.2: the UI still redrew at display rate

After 0.3.1 the video draw tracked the video, but the UI pass still ran at the display refresh
rate for as long as the app was playing. With the chrome faded out nothing on screen changes
between video frames, so those passes only re-presented the same picture. egui makes this worse:
a zero-delay `request_repaint()` is documented to run **two** passes ("just to give some things
time to settle"), so a 30 fps video drove about 60 full-window paints per second.

Changes:

- The display-rate timer runs only while the playback chrome is visible. Once the chrome has
  faded out, mpv's update callback is the only repaint source. `interface.frame_rate` still paces
  the visible chrome and still caps at the display; it has no effect on the hidden steady state.
- Focus changes and modifier-key events no longer wake the chrome, and a parked pointer no longer
  holds it open. Only pointer movement, clicks, keys, scroll and touch do.
- The video surface skips its background rect when the paint callback already covers the area.
- The render update callback and the mpv wakeup callback request the repaint after 1 ms instead of
  immediately, avoiding egui's double pass. One pass presents each new video frame.

Same `long.mp4` (640×360, 30 fps, H.264), isolated configs, Intel GL, pointer parked outside the
window, 10 s measurement window after 14 s of settling:

| Build | vf-fps | ui-fps | render-frames (20 s) | paint-ms (20 s) | CPU (of one core) |
| --- | --- | --- | --- | --- | --- |
| 0.3.1 | 30.00 | 143.8 | 525–589 | 422–439 | 16.4% |
| 0.3.2 | 30.00 | 30.0–36.2 | 582–583 | 445–447 | 9.8–10.3% |

The video work is unchanged (`render-frames`, `paint-ms` and drop counters match); the removed
work is the extra full-window present. While the chrome is visible, `Auto` still follows the
display (first 10 s window: `ui-fps` 124–135), so menus and control animation are as smooth as
before.

The Windows binary under Wine 11.23 (X11, `hwdec no`), same file, over 30 s after the chrome
faded out:

| Build | ui-fps | render-frames | paint-ms |
| --- | --- | --- | --- |
| 0.3.1 | 143.6–143.7 | 835 | 940 |
| 0.3.2 | 30.0 | 885 | 492 |

## Limits

- The cached-FBO blit and egui's own UI mesh still draw once per video frame; a hidden chrome
  cannot repaint less often than the video itself without hiding frames.
- Real Windows 10/11 hardware (including Intel iGPU and WGL/D3D11VA copy-back) still needs a
  visual and GPU-utilisation pass; Wine uses its own GL stack and reports `hwdec no` here.
- Unit coverage: `cached_frame_is_reused_until_a_new_one_arrives` checks pending consumption,
  callback-like re-arming and target recreation.
