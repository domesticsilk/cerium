# Reference-machine baseline — 2026-11-30

Status: M0 evidence. This is a regression baseline, not a release performance claim: the
harness has no GPU-accelerated window system (see [The harness](#the-harness)), so CPU and
drop numbers are a software-rendering upper bound.

Source: `core-player` commit `853e6c4`. Release binary 12,161,936 bytes,
SHA-256 `f6a415b512ce13e73f35a910a158bee9b4a835a6ffb04efc78719d5372148847`.

## Machine

| Part | Value |
| --- | --- |
| Model | ASUS TUF Gaming F15 FX507VU |
| CPU | Intel Core i7-13620H, 10 cores / 16 threads, up to 4.9 GHz |
| GPU | Intel Raptor Lake-P UHD Graphics; NVIDIA GeForce RTX 4050 Max-Q (AD107M) |
| RAM | 15 GiB usable |
| OS | CachyOS, kernel 7.3.6-3-cachyos |
| Mesa | 26.3.1-arch3.5, LLVM 23.1.5 |
| mpv / FFmpeg | 0.42.0 / 9.1 |
| Rust | 1.100.1 |
| Build | release, opt-level 3, thin LTO, 1 codegen unit, strip, panic=abort |

## Method

- `Xvfb :99 -screen 0 1920x1080x24 +extension GLX`, `LIBGL_ALWAYS_SOFTWARE=1`, no window
  manager, scale 1.0, app window 1280 × 720.
- Release build, `RUST_LOG=pakhsh=info`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` in temporary
  directories. Defaults except the `hwdec = "off"` scenario.
- Three runs per scenario; median with the worst run in parentheses.
- CPU: `/proc/<pid>/stat` `utime + stime` delta over a 60 s sample, starting 10 s after the
  first frame. Normalized to one core (100% = one core).
- RSS: `VmRSS` at the end of the sample.
- Drops: `frame-drop-count` delta between the 10 s and 70 s stats lines, as a percentage of
  the frames the source should have produced (`position delta × estimated-vf-fps`).
- Startup: process `main()` to the second UI frame (the first one reached the screen).
- Open: process `main()` to first `time-pos > 0`.
- Seek storm: 100 alternating Right/Left presses over 55 s, one run.
- Resize: 200 `ConfigureWindow` calls between 640 × 400 and 1279 × 759 at 10 ms intervals,
  one run.

Test media was generated with FFmpeg (`testsrc2` + 440 Hz sine, H.264 yuv420p, AAC 128 kbit/s,
90 s):

| Name | Resolution | Rate | Encode | Size |
| --- | --- | --- | --- | --- |
| `clip1080p60.mp4` | 1920 × 1080 | 60 | CRF 28, ultrafast | 209 MiB |
| `clip4k30.mp4` | 3840 × 2160 | 30 | CRF 30, ultrafast | 423 MiB |

## Results

### Startup

| Metric | Median | Worst |
| --- | --- | --- |
| Empty window to first frame | 234 ms | 277 ms |
| 1080p60 open to first playback | 745 ms | 756 ms |

Startup includes logger, engine and render initialization, window creation and the first
presented frame. The OS page cache was warm, so this is not a cold-boot number.

### Playback

60 s sample after 10 s settle, three runs.

| Scenario | CPU (% of one core) | Cores | RSS (MiB) | Dropped | UI fps | Paint (ms/frame) |
| --- | --- | --- | --- | --- | --- | --- |
| Idle, empty window | 0.0 (0.0) | 0.0 | 235.6 (235.7) | — | — | — |
| 1080p60, `auto-safe` | 1389 (1391) | 13.9 | 557.9 (558.0) | 47% (47%) | 31.7 | 29.5 |
| 4K30, `auto-safe` | 1441 (1454) | 14.4 | 873.7 (885.8) | 68% (69%) | 9.5 | 101.6 |
| 1080p60, `hwdec off` | 1379 (1381) | 13.8 | 457.9 (460.4) | 49% (49%) | 30.8 | 30.5 |

`hwdec-current` was `nvdec-copy` for `auto-safe` and `no` for the disabled run. Decoder drops
were zero in every run. Absent values are not applicable.

### Interaction

| Test | Result |
| --- | --- |
| 100 seeks in 55 s | alive, no hang; 1103% CPU, 560.8 MiB RSS; last reported position 22.6 s |
| 200 resizes | alive; RSS 554.4 → 573.9 MiB (+19.5 MiB) |

The seek figure is one run. The final position is not expected to return to the start: seeks
use the last polled position, so alternating keys do not cancel exactly.

## The harness

The window system has no GPU: `glxinfo` reports `llvmpipe (LLVM 23.1.5, 256 bits)`, Mesa
26.3.1, OpenGL 4.6 core. Hardware decoding still engaged (`nvdec-copy`), but every decoded
frame was copied back and rasterized by llvmpipe.

To calibrate the harness, the same 1080p60 file was played with mpv 0.42.0 under the same
Xvfb (one 10 s sample after 5 s settle, not part of the table):

| Engine path | CPU (% of one core) |
| --- | --- |
| mpv `--vo=gpu` (OpenGL / llvmpipe) | 1130 |
| mpv `--vo=gpu-next` (Vulkan / lavapipe) | 102 |

Cerium's 1389% is therefore the cost of the software OpenGL path, not a busy loop. The paint
callback is 29.5 ms of each 31.7 fps frame; llvmpipe worker threads account for the rest.
Dropped frames track presentation exactly: 31.7/60 presented (47% dropped) at 1080p60 and
9.5/30 presented (68% dropped) at 4K30.

## Findings

1. `hwdec = "off"` was silently ignored before this measurement: mpv's disabled value is
   `no`, not `off`. Fixed in `853e6c4`; the disabled run above reports `hwdec no`.
2. Decoding is not the bottleneck in this harness. Disabling hardware decoding changed CPU by
   under 1% (1389 → 1379) and the drop rate from 47% to 49%, while RSS fell by 100 MiB.
3. Idle is genuinely idle: 0.0% CPU over 60 s with an empty window.
4. The player survived the seek storm and 200 resizes without a crash or stuck state. The
   +19.5 MiB after resizing is target reallocation at new sizes, not evidence of a slow leak;
   a soak is still required (M4).
5. One measurement round was discarded before publication because the harness had not exported
   `XDG_CONFIG_HOME`, so the `hwdec off` settings file was never read. The three runs above are
   the isolated re-run.

## Caveats

- llvmpipe is not the release environment. The M4 gate must repeat playback, drops and resize
  on the real Wayland session with the Intel/NVIDIA GPU before any performance claim.
- No window manager was running, so title-bar drag, maximize and interactive edge-drag resize
  were not exercised. The resize test changes the X11 window directly; it exercises the render
  target and swap path, not the WM interaction.
- Three runs give a range, not percentiles. Drop counts vary with llvmpipe scheduling.
- RSS includes libmpv buffers, decoded frames and llvmpipe allocations; the nvdec-copy runs
  hold about 100 MiB more than software decoding at 1080p.
