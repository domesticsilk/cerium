# Cerium — product vision

**Status:** draft for approval.

## One sentence

Cerium is a Linux desktop media player for people who care how playback feels: mpv's engine
and reliability, inside an interface built like a precision instrument.

## Why the name

Cerium is a soft, silvery rare-earth metal. In everyday use it is the spark in a lighter flint
and the polishing powder that makes glass clear. The name gives the product three useful ideas:
a spark of playback, precision, and clarity. It also avoids the two generic naming traps in this
category — “mpv-something” and “play-something”.

The mark turns the idea into a form: an open **C** ring (Cerium, a cycle, an aperture) with a
single amber tick in the opening (the flint spark, and a playhead at the end of a progress arc).
It is not a play triangle in a rounded square.

## Who it is for

**Primary:** Linux users who already understand media players and want mpv's playback quality
with a considered GUI. They use a keyboard, they notice frame pacing, and they are annoyed by
players that hide the controls they need or animate everything they do not.

**Secondary:** people on CachyOS/Arch and adjacent distributions who receive a video file and
want it to open, play, and behave predictably without learning a configuration language.

**Not for:** people looking for a streaming catalogue, a media centre for a TV, a video editor,
a skinning platform, or a cross-platform clone of a mobile app.

## Jobs to be done

1. **Open and play.** “I have a file; show it now, in this window, without a second window or a
   configuration detour.”
2. **Control precisely.** “Let me seek, step, change speed, pick a track, and fix subtitle
   timing without hunting.”
3. **Keep context.** “Remember where I was, what I watched, and what I queued.”
4. **Trust the state.** “If a setting says hardware decoding is on, it is on. If a file failed,
   tell me why and what I can do.”
5. **Stay out of the way.** “When the film is playing, I want the film, not a dashboard.”

## Product principles

### 1. Playback first

Every decision is judged against playback correctness and frame pacing. A feature that costs the
frame path is not added until it can be made free. mpv owns decode, sync, filters, subtitles and
colour conversion; Cerium owns the window, the state machine and the commands.

### 2. Minimum chrome, maximum control

The video is the interface. Controls appear when they are useful and recede when they are not.
Nothing is removed that a user needs; nothing is added to fill space. A control earns its place
by doing one job.

### 3. One window, one surface

Video and UI share one OpenGL surface. No second playback window, no `--wid`, no platform-specific
embedding trick. This is both a design decision and a Wayland correctness decision.

### 4. Honest controls

A setting exists only if it is typed, validated, applied, documented, and has a defined failure
path. There are no decorative toggles, no “advanced” switches that do nothing, and no state that
looks enabled while the engine ignores it. If a capability is unavailable, the UI says so and
explains the fallback.

### 5. Quiet by default, explicit on request

No autoplay surprises, no telemetry, no notifications, no library scan on first launch, no
network access. Destructive actions are confirmed; everything else is reversible or clearly
labelled. The default state is a dark, calm window that plays the file.

### 6. Keyboard-first, pointer-complete

Every action is reachable by keyboard. Every pointer interaction has a keyboard equivalent.
Focus is visible, shortcuts are discoverable, and the app never traps the pointer or steals a
system shortcut.

### 7. Native to Linux, not a port

XDG paths, desktop entry, MIME handling, portal file picker, PipeWire/PulseAudio/ALSA, Wayland
and X11 behaviour, HiDPI and multi-monitor handling are product features, not packaging
afterthoughts.

### 8. Recover, do not crash

A bad file, a missing codec, a failed GPU context or a broken setting must produce a readable
state and a way forward. A media player that panics on a malformed file is not finished.

## What Cerium refuses to be

- A media centre or library-first application.
- A streaming client, downloader, or browser.
- A skin engine or theme marketplace.
- A video editor, converter, or frame-accurate compositor.
- A plugin host in 1.0.
- A cross-platform UI that treats Linux as a build target.
- A dashboard with fake waveform visualisations, fake bitrate graphs, or decorative status.
- An “AI-powered” anything.
- A telemetry product.

## Personality

**Precise, calm, warm, technical.** The tone is the tone of a good instrument: it does not
congratulate you for pressing play, it does not use exclamation marks, and it does not hide
behind vagueness. It is warm because the palette and typography are warm, not because the copy
is cute.

Examples:

- Empty: “Open a file, or drop one here.”
- Loading: “Opening …”
- Error: “Can't play this file.” + one sentence of cause + “Open another file” / “Show details”.
- Setting: “Hardware decoding — Uses the GPU when the driver supports it. Falls back to
  software automatically.”
- Restart: “This change takes effect the next time Cerium starts.”

## Success measures for 1.0

These are product outcomes, not vanity metrics. They are measured locally; Cerium does not phone
home.

1. A new user can open a file, seek, change subtitles, queue a second file, and find the setting
   they need without reading documentation.
2. On the reference machine, 1080p60 H.264 plays with zero dropped frames for ten minutes with
   hardware decoding, and 4K30 does the same where the GPU supports it.
3. Idle CPU is below 1% and idle memory is below 250 MB after the window settles.
4. A failed open always produces an error state with a next action; no panic path is reachable
   by a malformed local file.
5. A complete keyboard-only session is possible: open, play, seek, volume, tracks, playlist,
   settings, close.
6. Every visible setting has a documented default, range, apply mode, and failure behaviour.
7. The app passes an 8-hour soak with file switches, seeks, fullscreen toggles and resizes,
   without a crash or unbounded memory growth.
8. The window looks like Cerium in a screenshot with the video removed: the mark, type, palette
   and controls are recognisable without a play triangle.

## 1.0 boundary

**In:** local video/audio playback; embedded rendering; hardware decode with fallback; play,
pause, seek, volume, mute, speed, frame step, loop, chapters; audio/subtitle track selection;
subtitle auto-load and basic styling; playlist with session persistence; recent files and
resume; file picker; drag-and-drop; frameless window with controls and edge resize; fullscreen;
always-on-top; Standard/Expert/Advanced settings; six dark themes with an optional custom accent;
shortcut editor; diagnostics; desktop entry,
icon and MIME; accessibility baseline.

**Out:** library scanning, global search, network/URLs, yt-dlp, plugins, a light theme, MPRIS, media
keys, single-instance, screenshots, A-B loop, HDR passthrough, Flatpak, Windows/macOS. Some of
these are P2/P3 in the roadmap; none are allowed to delay 1.0.

## The promise

When the user opens a film, Cerium should feel like a well-made tool was waiting for it: the
window is already the right shape, the controls are where the hand expects them, the state is
truthful, and the film starts. Everything else is secondary.
