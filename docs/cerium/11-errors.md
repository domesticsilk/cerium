# Cerium — error handling

**Status:** proposed.
**Related:** [04-architecture.md](04-architecture.md) §11, [02-requirements.md](02-requirements.md).

## 1. Principles

1. **A bad file is not a crash.** Every failure reachable from a path, a dropped file, a setting
   or a device must produce a state with a next action.
2. **Say what happened, then what to do.** The primary message is human; the engine string is a
   detail, available on request.
3. **Do not lie.** If the requested decoder/device/option is not active, the UI shows the actual
   state, not the request.
4. **One error, one place.** A failure is reported once; no toast plus modal plus log plus stderr
   for the same event.
5. **Recover where possible, stop where necessary.** A decode error stops the file; a renderer
   error stops video but keeps the app; a settings error falls back to defaults.
6. **No silent failure.** `let _ =` is allowed only for best-effort cleanup, marked as such.
7. **No unwinding across FFI.** Release builds abort on panic; the panic hook writes a local
   report. A panic is a bug, not an error path.

## 2. Error taxonomy

`CeriumError` is a typed enum at the boundary. Each variant carries the context needed for the
message and the diagnostic snapshot.

| Kind | Detection | Primary message | Detail | Actions | Log |
| --- | --- | --- | --- | --- | --- |
| `EngineInit` | `Mpv::with_initializer` fails | “Cerium could not start its playback engine.” | mpv error, version | Copy details, Quit | error |
| `RenderInit` | GL/render context creation fails | “Cerium could not create the video renderer.” | GL vendor/renderer/version, display server | Copy details, Quit | error |
| `DisplayHandle` | No X11/Wayland handle | “Hardware decoding is unavailable on this display.” | session type | Continue with software; details | warn |
| `FileNotFound` | `exists()` false or open error | “That file is no longer there.” | path (debug) | Open another | info |
| `Permission` | EACCES/EPERM | “Cerium can't read this file.” | path, errno | Open another, details | info |
| `Unsupported` | `EndFile` error / `LoadingFailed` with codec context | “This file uses a format Cerium can't decode.” | container/codec from track list if known, mpv log | Open another, details | warn |
| `Decode` | `EndFile` error after playback started | “Playback stopped because the file could not be decoded.” | mpv error, position | Replay, open another | warn |
| `LoadTimeout` | no terminal event in 10 s | “This file took too long to open.” | path, elapsed | Try again, open another | warn |
| `AudioDevice` | `audio-device` set fails / device disappears | “The audio device is unavailable.” | device name, mpv error | Use automatic, settings | warn |
| `RenderRuntime` | `mpv_render_context_render` fails | “Video rendering stopped.” | error, frame size, GL state | Reload file, copy details | error, rate-limited |
| `SettingsRead` | TOML/IO error | “Settings could not be loaded. Defaults are in use.” | file, line/reason | Open settings, reset, copy details | warn |
| `SettingsWrite` | IO error on save | “Cerium could not save your settings.” | path, errno | Retry, open config folder | error |
| `SessionWrite` | IO error on session | no modal; a toast “Progress could not be saved.” | path, errno | none | warn |
| `Clipboard` | copy fails | “Could not copy to the clipboard.” | error | none | info |
| `FilePicker` | portal missing/fails | “The file picker is unavailable.” | portal error | Use drag-and-drop, details | warn |

A single error kind may have several causes; the detail carries the specific engine line. Do not
create a variant per codec.

## 3. Startup

```
main
 ├─ parse CLI ── bad flag ──► usage to stderr, exit 2
 ├─ init logger
 ├─ load settings ── corrupt ──► defaults + warning (not fatal)
 ├─ init mpv ── fail ──► EngineInit window (if a window can be created) or stderr, exit 1
 ├─ create window/GL ── fail ──► stderr with GL info, exit 1
 ├─ create render session ── fail ──► RenderInit window with details
 └─ run app
```

- If the window cannot be created, there is no UI to show; print a single readable block to
  stderr and exit non-zero. Do not print a raw backtrace by default.
- If mpv fails but the window works, show the error screen with “Copy details” and “Quit”. The
  settings/reset action is available if the cause is likely configuration.
- A corrupt settings file does not prevent startup. It is preserved as
  `settings.toml.corrupt-<timestamp>`; defaults are used; a warning banner appears for the
  session.
- A failure to create the render context after a working window is a renderer error, not an
  engine error; the user can still see the details and quit.

## 4. Opening a file

The load transaction is asynchronous. Errors can arrive at three points:

1. **Before the command** — path does not exist, is a directory, is unreadable. Reject
   immediately, keep the current playback intact, show an inline error/toast. Do not clear the
   playlist.
2. **At `loadfile`** — mpv rejects the command (rare). Same handling.
3. **During load** — `EndFile(error)` or a load timeout. The previous file is gone if `replace`
   was used, so the error screen takes over with the failed path. The playlist and recents remain;
   the failed item is marked, not removed silently.

Rules:

- A superseded load (user opened B while A was loading) is ignored by load id; its late error does
  not overwrite B’s state.
- A failed item does not auto-advance the playlist in a loop. If autoplay is on and the next item
  is known-good, advancing is allowed once, with a toast naming the skipped file; never advance
  through an entire broken playlist in a tight loop. Stop after one failure and show the error.
- `Esc` during loading cancels and returns to the previous state if the previous file is still
  valid; otherwise to the empty state.
- The error state always offers “Open another file”; “Show details” expands; “Copy details”
  copies the diagnostic block.

## 5. Runtime failures

### Decode error mid-file

- Stop playback, keep the last frame, show an inline error panel over the video (not a modal) with
  “Playback stopped because the file could not be decoded.” and actions “Replay”, “Open another”,
  “Details”.
- The position at failure is preserved in the detail (useful for a bug report).
- Do not auto-retry the same file more than once.

### Render failure

- A failed `mpv_render_context_render` is logged once per state change, not per frame. The video
  area shows “Video rendering stopped.” with “Reload file”, “Use software rendering” only if a
  real software path exists (it does not in 1.0; do not offer a fake button), “Copy details”.
- If the failure is transient (a resize race), the next frame may succeed; clear the error after
  two consecutive successful frames.
- If the GL context is lost (driver reset), treat it as fatal for the renderer: show the error,
  offer “Quit”; do not attempt to recreate the window silently in 1.0.

### Audio device lost

- Fall back to `auto`, show a toast with the device name, keep the stored preference.
- If no device works, playback continues muted? No: show “No audio device is available.”, pause
  playback and offer settings/retry. Silent video with no explanation is not acceptable.

### Display/monitor change

- A removed monitor or scale change is not an error. Repaint and recreate the target.
- A zero-sized window (minimized) skips rendering; no error is logged.
- Suspend/resume: if the renderer or audio device is lost, show the relevant recoverable error.

## 6. Settings and session errors

| Situation | Behaviour |
| --- | --- |
| Settings file missing | Defaults, no warning (first run) |
| Corrupt TOML | Defaults + banner “Settings could not be loaded. Defaults are in use.”; preserve the file |
| Unknown key | Load the rest; diagnostics lists the key; drop on next save |
| Invalid value | Clamp/default that key; banner if it changed a user-visible value |
| Read-only config dir | Load succeeds; the first save shows “Cerium could not save your settings.” with the path |
| Disk full | Same; keep the in-memory value, retry on the next change; do not lose the old file |
| Migration failure | Keep the old file untouched, use defaults, show a warning with the migration error |
| Session file corrupt | Ignore session, start empty; no banner (state is not settings) |
| Session write fails | Toast once per session; do not nag |

The settings UI remains usable if the file is unwritable; the values apply to the session and the
save error is visible. Reset still works in memory.

## 7. UI surfaces for errors

| Surface | Use | Duration |
| --- | --- | --- |
| Error screen | No file can play, engine/renderer failure, fatal startup | Until dismissed |
| Inline panel | Decode/render failure over a video | Until action |
| Banner | Settings corruption, restart required, degraded mode | Session or until dismissed |
| Toast | Transient device/track/copy/save issues | 4 s, max 3 stacked |
| Field error | Invalid setting/shortcut input | Until corrected |
| Details expander | Technical detail for any of the above | User-controlled |

Rules:

- Do not use a modal for a recoverable error.
- Do not use red for a warning that is informational (e.g. software decoding).
- The error icon is `danger`; the title is `text`; the cause is `text-secondary`.
- Toasts never cover the transport controls; they sit above the chrome.
- A screen reader gets the error message as an alert once, not on every repaint.

## 8. Panic and crash handling

- Release profile uses `panic = "abort"`. Unwinding across libmpv/GL FFI is not allowed.
- A panic hook writes `$XDG_STATE_HOME/cerium/crash-<timestamp>.txt` with: version, build hash,
  OS/session, GPU/GL strings, mpv/FFmpeg versions, last state (file path redacted to `~`, position,
  phase), and the panic message/location if available.
- The hook does not allocate heavily or call libmpv/GL. It writes with `std::fs` best-effort.
- On the next start, if an unreadable crash file exists, About/diagnostics offers “Copy last crash
  details”; no upload and no blocking modal.
- Debug builds may unwind for tests; product code does not rely on catching panics.
- A panic is always a bug with an issue, not a user-facing error kind.

## 9. Logging rules

- `error`: a feature is broken and the user must act (engine init, render fatal, settings write).
- `warn`: degraded but playable (software fallback, device fallback, corrupt settings).
- `info`: lifecycle (open, loaded, ended, settings migration) without paths at info.
- `debug`: paths, option changes, state transitions, render target sizes.
- `trace`: per-frame or per-event detail; only for a bug report, never default.
- Rate-limit repeated render/audio errors: log on state change, then at most once per 5 s with a
  suppressed-count summary.
- Redact the home directory in logs and diagnostics (`~`), and never log subtitle text or file
  contents.

## 10. Error-path tests

Every row in the taxonomy gets a test or a documented manual check:

- Engine init failure (inject an invalid option or a null library path in a test build).
- Render context creation failure (force an invalid GL setup under a test flag; or unit-test the
  error mapping).
- Corrupt/truncated media, missing file, unreadable file, directory drop.
- Load timeout with a FIFO/slow source; superseded load.
- Audio device removal (switch to a nonexistent device in a test, or mock the player).
- Render call failure mapping (unit test the error -> state function).
- Settings corrupt/unknown/out-of-range/read-only/disk-full (use a temp dir and permissions).
- Shortcut conflict and reserved key.
- Panic hook writes a file (unit test the formatter, not the abort).
- Error copy review: no raw `mpv` string as the primary message; every error has an action.
