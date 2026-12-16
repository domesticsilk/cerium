# Cerium — settings schema

**Status:** proposed, for approval.
**Principle:** a setting exists only if it is typed, validated, persisted, applied through a known
path, documented, and has a defined behaviour when the engine or platform cannot honour it.

Three levels:

- **Standard** — what a person changes without reading documentation. Short, stable, no engine
  jargon.
- **Expert** — playback, audio, subtitles and window behaviour for users who know what they want.
- **Advanced** — curated engine and diagnostic controls. Not a raw mpv option editor. Every row
  still has a type, a range and a validation path.

Advanced is deliberately not “every mpv option”. A curated list plus a read-only effective-value
inspector is more honest and less dangerous than a text box that can set `vo=null`.

## 1. Storage

| Item | Decision |
| --- | --- |
| Preferences | `$XDG_CONFIG_HOME/cerium/settings.toml` (default `~/.config/cerium/settings.toml`) |
| Session state | `$XDG_STATE_HOME/cerium/session.toml` (recents, resume, playlist, window) |
| Cache | `$XDG_CACHE_HOME/cerium/` (empty in 1.0; reserved) |
| Screenshots | `$XDG_PICTURES_DIR/Cerium/` |
| Format | TOML, `schema_version = 1`, typed tables, no free-form values |
| Permissions | `0600` file, `0700` directory |
| Writes | Debounced 300 ms, atomic: temp file in the same directory, fsync, rename; previous file kept as `.bak` |
| Load failure | Defaults + a visible warning + the bad file preserved; never a crash |
| Unknown keys | Ignored with a warning in diagnostics; dropped on the next save |
| Out of range | Clamped to the nearest valid value with a warning; the effective value is shown |
| Invalid enum | Default for that key, not the whole file |
| Size limit | 1 MiB; larger files are rejected as corrupt |

The settings file contains preferences only. Playback position, recent files and the playlist are
state and live in `session.toml`. Losing state is annoying; losing settings is not acceptable, so
they have different write paths and different corruption handling.

### Example

```toml
schema_version = 1

[playback]
resume = true
resume_min_seconds = 60
autoplay_next = true
seek_step_seconds = 5
seek_step_fine_seconds = 1

[video]
hwdec = "auto-safe"
deinterlace = "auto"

[audio]
device = "auto"
volume_limit = 100
replaygain = "no"

[subtitles]
auto = "exact"
fallback = "default"
fallback_forced = "yes"
matching_audio = "yes"
match_os_language = true
filter_sdh = false
file_paths = ""
codepage = "auto"
fix_timing = false
scale = 1.0
position = 95
background_opacity = 70
font = "sans-serif"
font_size = 38.0
bold = false
italic = false
line_spacing = 0.0
letter_spacing = 0.0
text_color = "#FFFFFF"
text_opacity = 100
border_size = 1.65
outline_color = "#000000"
background_color = "#000000"
border_style = "background-box"
shadow_offset = 0.0
margin_x = 19
margin_y = 34
align_x = "center"
ass_override = "scale"
ass_force_margins = false
ass_justify = false
embedded_fonts = true
ass_scale_with_window = false
ass_style_overrides = ""
shaper = "complex"
hinting = "none"
use_margins = true
scale_with_window = true
scale_by_window = true

# Optional: a style-only profile, independent of playback profiles.
[[subtitle_profiles]]
name = "Cinema"
position = 80
font_size = 44.0
text_color = "#FFE9A8"
border_style = "background-box"

[interface]
scale = 1.0
reduced_motion = false
chrome_timeout_ms = 2200
frame_rate = "auto"
theme = "cerium"
# custom_accent = "#D9A441"

[advanced]
log_level = "warn"
decoder_threads = 0

[shortcuts]
play_pause = ["Space"]
fullscreen = ["F"]

[updates]
auto_check = true
```

## 2. Type system

Every entry in the registry has:

| Field | Meaning |
| --- | --- |
| `key` | Stable identifier, `section.name`; never renamed without a migration |
| `type` | `bool`, `int {min,max,step}`, `float {min,max,step,unit}`, `enum [values]`, `string {max}`, `path`, `keymap`, `list` |
| `default` | The value used on first run and after reset |
| `level` | Standard, Expert, Advanced |
| `apply` | `live`, `next-file`, `restart` |
| `map` | `app` (UI-only) or `mpv:<property or option>` or `command:<name>` |
| `support` | How to decide whether the row is usable (mpv option present, platform, device present) |
| `label`, `help` | UI strings; the help text states the consequence, not marketing |
| `restart_note` | Shown when apply is restart |
| `validate` | Pure function from raw value to typed value or a typed error |

The registry is the single source for the settings UI, the docs table below, reset behaviour and
tests. A row cannot be drawn unless it has an entry; a test asserts that every UI row has a
registry key and every registry key round-trips through TOML.

## 3. Apply modes

| Mode | Behaviour | UI |
| --- | --- | --- |
| `live` | Set the property/command now. On failure, read back the effective value, revert the control, show a toast with detail. | Saves immediately; no Apply button. |
| `next-file` | Store the value; apply when the next file is loaded (or when the current file is reloaded for options that require a video reinit). | Badge “Next file”; the row shows the stored value with a note. |
| `restart` | Store the value; the engine reads it at startup. | Banner “Takes effect when Cerium restarts”; never a silent no-op. |

No setting uses an “Apply” button. Live values autosave. Restart-only values are rare and
explicitly labelled. A setting whose apply path is unknown is not shipped.

## 4. Standard settings

| Key | Type | Default | Apply | Mapping | Notes |
| --- | --- | --- | --- | --- | --- |
| `playback.resume` | bool | `true` | live | app + `start` position | Resume files longer than the minimum; a changed file is ignored. |
| `playback.resume_min_seconds` | int 0–3600 | `60` | live | app | 0 resumes everything, including very short clips. |
| `playback.autoplay_next` | bool | `true` | live | app | At end, advance the playlist. Off: keep the last frame, offer replay. |
| `playback.seek_step_seconds` | int 1–60 | `5` | live | app | Left/Right arrow. |
| `playback.custom_speed` | float 0.25–4.0 | `1.5` | live | app + `speed` | Target of the speed toggle; the popup field edits it precisely. The current speed is still session state. |
| `video.hwdec` | enum `auto-safe`, `off`, `auto`, `vaapi`, `nvdec`, `vulkan` | `auto-safe` | next-file | `hwdec` | Curated list filtered by what mpv reports for this machine; `auto-safe` never enables unsafe decoders. |
| `audio.device` | enum from `audio-device-list` + `auto` | `auto` | live | `audio-device` | The list is live; a removed device falls back to `auto` with a message. |
| `audio.volume_limit` | enum `100`, `130` | `100` | live | `volume-max` + app clamp | 130 unlocks the UI above 100%; mpv’s own default is 130. |
| `subtitles.scale` | float 0.5–2.0 | `1.0` | live | `sub-scale` | 100% is mpv’s subtitle scale. |
| `subtitles.position` | int 0–100 | `95` | live | `sub-pos` | 0 is the top of the frame and 100 the bottom. |
| `subtitles.background_opacity` | int 0–100 | `70` | live | alpha of `sub-back-color` | 0 removes the background box. |
| `interface.scale` | float 0.75–2.0 | `1.0` | live | `egui::Context::set_zoom_factor` | Interface zoom, not video zoom. |
| `interface.reduced_motion` | bool | `false` | live | app | Disables chrome fades and non-essential motion. |
| `interface.frame_rate` | enum `auto`, `30`, `60`, `90`, `120`, `144` | `auto` | live | app repaint timer | UI redraw timer while the playback chrome is visible. `auto` repaints every frame, paced by vsync; `30`–`144` set a minimum redraw interval, with the display and vsync as the ceiling. Once the chrome fades out the timer stops and video frames drive repaints, so the setting has no effect while watching without controls. Audio-only playback updates at the 10 Hz position poll rate, not the display rate. An unknown value falls back to `auto`. |
| `interface.theme` | enum `cerium`, `gruvbox`, `nord`, `catppuccin-mocha`, `tokyo-night`, `dracula` | `cerium` | live | palette registry | Six dark palettes; only colour tokens change, never layout. An unknown value falls back to `cerium`. |
| `interface.custom_accent` | `#RRGGBB` | unset | live | palette override | Optional accent over the selected theme. Dark values are lightened until they reach 4.5:1 against `bg` and `surface`; the stored value is unchanged. Invalid hex is ignored with a warning. |
| `playlist.restore` | bool | `true` | live | app | Restore queue and index on launch. |
| `history.recent_limit` | int 0–50 | `15` | live | app | 0 disables the recent list; clearing history is a separate action. |
| `screenshots.directory` | path | `""` | live | app | Empty uses `$XDG_PICTURES_DIR/Cerium`; the folder is created on demand. |
| `screenshots.format` | enum `png`, `jpeg`, `webp` | `png` | live | `screenshot-format` | The file extension follows the choice; an existing shot is never overwritten. |
| `updates.auto_check` | bool | `true` | live | app | Checks GitHub releases for a newer version on startup. Manual Check now and Download and install live under Settings → Updates; no telemetry is sent. |

The Standard set stays small on purpose. If a proposed Standard row needs an explanation longer
than its help text, it belongs in Expert.

Themes change background, surface, text, hairline, accent and danger tokens together; the accent
is tested at 4.5:1 against both `bg` and `surface`. The brand mark is not themed: it keeps the
off-white arc and amber tick on every palette. A light theme is deliberately absent and remains
a full token review, not an inverted palette.

## 5. Expert settings

### Playback

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `playback.seek_step_fine_seconds` | int 1–10 | `1` | live | app (Shift+arrow) |
| `playback.volume_step` | int 1–20 | `5` | live | app |
| `playback.chapter_skip` | bool | `true` | live | app (Ctrl+Left/Right) |
| `playback.audio_language` | string (max 64, comma list) | `""` | next-file | `alang` |
| `playback.subtitle_language` | string (max 64, comma list) | `""` | next-file | `slang` |
| `playback.pause_on_open` | bool | `false` | live | `pause` after load |
| `playback.keep_open` | bool | `true` | live | `keep-open` (`yes`/`no`) | Last frame stays at end; autoplay still decides whether to advance. |

### Video

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `video.deinterlace` | enum `auto`, `yes`, `no` | `auto` | live | `deinterlace` |
| `video.sync` | enum `audio`, `display-resample`, `display-tempo`, `desync` | `audio` | next-file | `video-sync` |
| `video.interpolation` | bool | `false` | next-file | `interpolation` |
| `video.scaler` | enum `auto`, `lanczos`, `spline36`, `bicubic`, `bilinear` | `auto` | live | `scale`; `auto` leaves mpv’s 0.42 default (lanczos) in place |
| `video.deband` | bool | `false` | live | `deband` |
| `video.dither` | enum `fruit`, `ordered`, `error-diffusion`, `no` | `fruit` | live | `dither` |
| `video.dither_depth` | enum `auto`, `8`, `10` | `auto` | live | `dither-depth` |
| `video.shader_preset` | enum `off`, `anime4k-fast`, `anime4k-hq`, `anime4k-ultra`, `fsrcnnx` | `off` | live | `glsl-shaders`; files are bundled and written to the state directory. FSRCNNX picks SD, 720p, 1080p or 4K from the video height. |

`auto` in `video.scaler` means “do not set a scaler”; it is not a fake preset. A real quality
preset would silently change several options, which is exactly the kind of hidden behaviour this
product avoids.

### Audio

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `audio.replaygain` | enum `no`, `track`, `album` | `no` | next-file | `replaygain` |
| `audio.replaygain_preamp` | float −15–15 dB | `0` | live | `replaygain-preamp` |
| `audio.replaygain_clip` | bool | `false` | live | `replaygain-clip` |
| `audio.pitch_correction` | bool | `true` | live | `audio-pitch-correction` |
| `audio.normalize_downmix` | bool | `false` | next-file | `audio-normalize-downmix` |

### Subtitles

Appearance:

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `subtitles.font` | string (max 80) | `sans-serif` | live | `sub-font` | Fontconfig family name; a blank value falls back to `sans-serif`. |
| `subtitles.font_size` | float 8–200 px | `38.0` | live | `sub-font-size` | Base size before `subtitles.scale` is applied. |
| `subtitles.bold` | bool | `false` | live | `sub-bold` |
| `subtitles.italic` | bool | `false` | live | `sub-italic` |
| `subtitles.line_spacing` | float −20–20 px | `0` | live | `sub-line-spacing` |
| `subtitles.letter_spacing` | float −5–5 px | `0` | live | `sub-spacing` |
| `subtitles.text_color` | `#RRGGBB` | `#FFFFFF` | live | `sub-color` | Combined with `text_opacity` as the alpha channel. |
| `subtitles.text_opacity` | int 0–100 | `100` | live | alpha of `sub-color` | 0 makes the text invisible. |
| `subtitles.border_size` | float 0–10 px | `1.65` | live | `sub-outline-size` | Outline thickness in scaled pixels; `0` disables it. |
| `subtitles.outline_color` | `#RRGGBB` | `#000000` | live | `sub-outline-color` |
| `subtitles.background_color` | `#RRGGBB` | `#000000` | live | `sub-back-color` | Box or shadow colour, depending on border style. |
| `subtitles.border_style` | enum `outline-and-shadow`, `opaque-box`, `background-box` | `background-box` | live | `sub-border-style` | Background box fills behind the text and uses the padding. |
| `subtitles.shadow_offset` | float 0–10 px | `0` | live | `sub-shadow-offset` | Padding for `background-box`; shadow offset otherwise. |
| `subtitles.margin_x` | int 0–500 px | `19` | live | `sub-margin-x` | Minimum side margin. |
| `subtitles.margin_y` | int 0–500 px | `34` | live | `sub-margin-y` | Distance from the anchored edge. |
| `subtitles.align_x` | enum `left`, `center`, `right` | `center` | live | `sub-align-x` | Plain subtitles only; ASS files keep their own alignment unless stripped. |

Behaviour:

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `subtitles.auto` | enum `no`, `exact`, `fuzzy`, `all` | `exact` | next-file | `sub-auto` | External subtitle discovery when a file loads. |
| `subtitles.fallback` | enum `no`, `default`, `yes` | `default` | next-file | `subs-fallback` | Track choice when no preferred language matches. |
| `subtitles.fallback_forced` | enum `no`, `yes`, `always` | `yes` | next-file | `subs-fallback-forced` | Whether forced tracks can stand in for full ones. |
| `subtitles.matching_audio` | enum `no`, `forced`, `yes` | `yes` | next-file | `subs-with-matching-audio` | Prefer subtitles in the selected audio language. |
| `subtitles.match_os_language` | bool | `true` | next-file | `subs-match-os-language` | Include the desktop language in the preference list. |
| `subtitles.filter_sdh` | bool | `false` | next-file | `sub-filter-sdh` | Remove sound descriptions and speaker labels. |
| `subtitles.fix_timing` | bool | `false` | next-file | `sub-fix-timing` | Repair overlapping or very short cues on load. |

File handling:

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `subtitles.file_paths` | string (max 512) | `""` | next-file | `sub-file-paths` | Colon-separated extra folders searched for sidecar subtitles. |
| `subtitles.codepage` | string (max 64) | `auto` | next-file | `sub-codepage` | Encoding for external subtitles; `auto` lets mpv detect it. |

ASS / SSA:

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `subtitles.ass_override` | enum `no`, `yes`, `scale`, `force`, `strip` | `scale` | live | `sub-ass-override` | `no` keeps the file; `yes` applies the `sub-ass-*` overrides; `scale` also applies `sub-scale`; `force` applies the full style above; `strip` removes tags and styles. |
| `subtitles.ass_force_margins` | bool | `false` | live | `sub-ass-force-margins` | Ignore the file's own margins. |
| `subtitles.ass_justify` | bool | `false` | live | `sub-ass-justify` | Stretch lines to the subtitle margins. |
| `subtitles.embedded_fonts` | bool | `true` | live | `embeddedfonts` | Use fonts attached to the container. |
| `subtitles.ass_scale_with_window` | bool | `false` | live | `sub-ass-scale-with-window` | Scale ASS rendering with the window. |
| `subtitles.ass_style_overrides` | string (max 512) | `""` | live | `sub-ass-style-overrides` | Comma-separated ASS `Name=Value` pairs, e.g. `FontName=Noto Sans,Outline=2`. |

Rendering:

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `subtitles.use_margins` | bool | `true` | live | `sub-use-margins` | Keep subtitles out of the letterbox area. |
| `subtitles.scale_with_window` | bool | `true` | live | `sub-scale-with-window` | Grow and shrink with the video window. |
| `subtitles.scale_by_window` | bool | `true` | live | `sub-scale-by-window` | Treat size as relative to the window. |
| `subtitles.hinting` | enum `none`, `light`, `normal`, `native` | `none` | live | `sub-hinting` | Font hinting for bitmap subtitle rendering. |
| `subtitles.shaper` | enum `simple`, `complex` | `complex` | live | `sub-shaper` | Complex shaping handles Arabic and Indic scripts better. |

The default background is 70% black, drawn with `sub-border-style=background-box` so the
opacity alpha actually fills the box; `0` leaves the text outline and removes the box. The
Subtitles section pins an approximate live preview of scale, position, alignment, colours,
outline, padding and margins; mpv owns font rendering and ASS layout, so the preview is not
pixel-identical. On wide windows the section uses two columns — appearance and position on the
left, behaviour, tracks, ASS, rendering and profiles on the right — and falls back to one column
on narrow windows. Track-selection and file-discovery options are marked next-file because mpv
uses them while loading; the appearance and ASS rows re-render the current subtitles.

ASS files carry their own alignment and margins. `force` applies the style above but libass
keeps the file's alignment; `strip` removes the file's styling as well. libass has no rounded
background corners, and mpv exposes one horizontal and one vertical margin, not four
independent sides. Plain subtitles cannot be placed at a free horizontal coordinate: alignment
plus margins is the supported model. Subtitle delay is stored per file in the session state,
not in `settings.toml`.

### Interface and window

| Key | Type | Default | Apply | Mapping |
| --- | --- | --- | --- | --- |
| `interface.chrome_timeout_ms` | int 500–10000 | `2200` | live | app |
| `interface.show_playlist_on_start` | bool | `false` | live | app; only if the playlist is non-empty |
| `window.remember_geometry` | bool | `true` | live | app |
| `window.center_on_open` | bool | `false` | live | X11 only where the compositor allows it |
| `playlist.autoplay_delay_ms` | int 0–5000 | `0` | live | app | Gap before the next item; 0 is immediate. |

## 6. Advanced settings

| Key | Type | Default | Apply | Mapping | Warning |
| --- | --- | --- | --- | --- | --- |
| `advanced.log_level` | enum `error`, `warn`, `info`, `debug`, `trace` | `warn` | live | app logger + `msg-level` | Trace is for a bug report; it is not a performance mode. |
| `advanced.decoder_threads` | int 0–32 | `0` | next-file | `vd-lavc-threads` | 0 lets FFmpeg choose. |
| `advanced.audio_buffer` | float 0.05–2.0 s | `0.2` | next-file | `audio-buffer` | Larger buffers increase latency and memory; no effect on file sync. |
| `advanced.audio_exclusive` | bool | `false` | next-file | `audio-exclusive` | Bypasses the sound server; other apps may lose audio. |
| `advanced.audio_channels` | enum `auto-safe`, `stereo`, `5.1`, `7.1` | `auto-safe` | next-file | `audio-channels` | Only values mpv accepts on this build; invalid maps fall back with a message. |
| `advanced.reset_settings` | action | — | live | app | Confirmation required; does not delete media or history. |
| `advanced.open_config_folder` | action | — | live | app | Opens the directory in the system file manager. |

Read-only diagnostics on the same page:

- mpv version, FFmpeg version, libmpv API version, libplacebo version.
- Renderer, GL version/device, display server, scale factor, monitor.
- Current and requested hwdec, interop, video codec/format, fps, dropped frames.
- Effective values of every setting, copyable as text.
- “Copy diagnostics” and “Reset settings” are the only actions.

There is no raw key/value editor, no custom `mpv.conf` include, and no arbitrary command box in
1.0. Both would bypass validation and make every bug report ambiguous.

## 7. Playback profiles

A profile is a named snapshot of the session shape a person wants to reuse:

| Field | Range | Notes |
| --- | --- | --- |
| `name` | 1–40 characters | Case-insensitive unique; saving an existing name updates it. |
| `speed` | 0.25–4.0 | Session state, not the default speed. |
| `loop_mode` | `off`, `file`, `playlist` | Same values as `L`. |
| `shuffle` | bool | Session only; the queue order never changes. |
| `subtitle_scale` | 0.5–2.0 | Written back to `subtitles.scale`. |
| `subtitle_position` | 0–100 | Written back to `subtitles.position`. |
| `subtitle_background_opacity` | 0–100 | Written back to `subtitles.background_opacity`. |
| `subtitle_font` | string (max 80) | Written back to `subtitles.font`. |
| `subtitle_border_size` | 0–10 | Written back to `subtitles.border_size`. |
| `subtitle_shadow_offset` | 0–10 | Written back to `subtitles.shadow_offset`. |
| `subtitle_margin_x` | 0–500 | Written back to `subtitles.margin_x`. |
| `subtitle_margin_y` | 0–500 | Written back to `subtitles.margin_y`. |
| `subtitle_ass_override` | `no`, `yes`, `scale`, `force`, `strip` | Written back to `subtitles.ass_override`. |
| `picture` | zoom ±2, colour −100–100 | Same fields as the Picture panel. |

Stored as `[[profiles]]` in `settings.toml`, at most 20. Loading clamps every field and drops
empty or duplicate names with a warning. App menu → “Playback profiles…” saves the current shape,
applies a row live, or deletes it. Applying a profile does not change the queue order, volume,
per-file audio/subtitle delays, or track choices.

### Subtitle profiles

`[[subtitle_profiles]]` stores appearance and position only, so it can be applied to any file
without changing the queue, volume, speed, track choice or delay. Each entry has a `name`
(1–40 characters, case-insensitive unique, at most 20) plus the appearance keys from
`[subtitles]`: scale, position, background opacity, font, font size, bold, italic, spacing,
colours, outline, border style, padding, margins, alignment and ASS override.

Settings → Expert → Subtitles → Profiles saves the current style, applies, renames, duplicates,
deletes or resets it. Applying a profile writes the style back into `[subtitles]` and saves
immediately; Reset style returns only the style rows to defaults. Playback profiles keep their
older, smaller subtitle subset for compatibility; the two profile lists are independent.

## 8. Deliberately not exposed in 1.0

| Not exposed | Why | Revisit |
| --- | --- | --- |
| Light theme | The 1.0 palette set is dark by design; a light theme is a full design review, not an inverted toggle. | P2 |
| UI language | Only English ships; a language selector with one option is fake. | When a second translation exists |
| HDR / tone mapping / ICC | The render path does not yet handle HDR output or ICC profiles end to end. | P2 after investigation |
| `gpu-api`, `gpu-context` | The libmpv render API here is OpenGL; wrong values break video. Debug builds may log them. | Only as a diagnostic, never a normal setting |
| Advanced render control, frame timing, `report_swap` | Not needed without a dedicated render thread; risk of deadlock. | P2/ADR-006 |
| Cache size, demuxer buffers | Local files do not benefit enough; a memory footgun. | P2 if network playback appears |
| Raw mpv options / include files | Unvalidated state, unreproducible bugs. | Never as a normal UI; a debug env var may exist for developers |
| Playback speed persistence | The current speed is session state; only the toggle target (`playback.custom_speed`) is stored. | P2 as “keep speed” opt-in |
| Always-on-top at startup | It is a session toggle, not a preference. The window remembers it only while running. | P2 if requested |
| Window position | Wayland compositors own placement; saving it creates a lie. X11 position is saved only when `remember_geometry` is on. | Already covered |
| Screenshot format/directory | Current frame saves as PNG to `$XDG_PICTURES_DIR/Cerium/`; neither is a setting. | P2 for format choice |
| Rounded subtitle background corners | libass draws square boxes; padding and border style are the supported controls. | Never unless libass adds it |
| Independent four-side subtitle margins | mpv exposes `sub-margin-x` and `sub-margin-y` only. | P2 if mpv adds it |
| Free horizontal placement of plain subtitles | Plain text anchors by alignment plus margins; ASS files keep their own coordinates. | P2 |
| Structured per-style ASS override editor | A raw comma-separated `sub-ass-style-overrides` list is exposed; a form for every ASS style is not. | P2 |
| Telemetry, crash upload | Product refuses it. | Never |

## 9. Unsupported and degraded states

A setting row is never shown as enabled while the engine ignores it. The states:

| State | UI | Behaviour |
| --- | --- | --- |
| Option missing in this mpv build | Row hidden; diagnostics lists it as unavailable | App uses its default; no error at startup |
| Value not accepted by mpv | Control reverts to the effective value; toast with detail | Settings file is corrected on the next save |
| Device unavailable | Enum marks the stored device “not connected”; falls back to `auto` | A message explains the fallback; the stored choice is kept |
| Platform not supported | Row disabled with a one-line reason | E.g. X11-only positioning on Wayland |
| Restart required | Badge + banner | Value stored; old value stays active until restart |
| Engine initialisation failed | Settings UI unavailable except diagnostics and reset | Error screen explains; reset is offered |
| Config file unreadable | Defaults in memory; warning on first frame | The file is preserved as `.corrupt-<timestamp>` on the next successful save |

Examples of honest copy:

- “Hardware decoding is unavailable for this file. Cerium is using software decoding.”
- “The audio device “USB DAC” is unavailable. Using the system default.”
- “Subtitle scale takes effect on the next file in this build.” (Only if that is measured true;
  otherwise the row is live.)
- “This build of mpv does not support the selected decoder. Falling back to automatic.”
- “Force applies your font, colours and outline, but libass keeps the ASS file’s alignment and
  margins.” (Shown next to the ASS override control.)

## 10. Shortcut schema

Shortcuts live under `[shortcuts]` as `action = ["Chord", …]`. A chord is
`Modifier+…+Key`, with `Ctrl`, `Shift`, `Alt`, `Meta`; keys are egui key names. Defaults:

| Action | Default | Scope |
| --- | --- | --- |
| `play_pause` | `Space` | global |
| `stop` | `S` | global |
| `seek_back` / `seek_forward` | `Left` / `Right` | global |
| `seek_fine_back` / `seek_fine_forward` | `Shift+Left` / `Shift+Right` | global |
| `seek_start` / `seek_end` | `Home` / `End` | global |
| `volume_down` / `volume_up` | `Down` / `Up` | global |
| `mute` | `M` | global |
| `fullscreen` | `F` | global |
| `exit_fullscreen` | `Esc` | global, reserved |
| `quit` | `Q`, `Ctrl+Q` | global |
| `close_window` | `Ctrl+W` | global |
| `settings` | `Ctrl+,` | global; opens the shortcut editor in 1.0 |
| `open` | `Ctrl+O` | global |
| `chapter_prev` / `chapter_next` | `Ctrl+Left` / `Ctrl+Right` | global, `playback.chapter_skip` |
| `frame_step` / `frame_back` | `.` / `,` | global |
| `loop` | `L` | global |
| `shuffle` | `Shift+S` | global; session only, the queue keeps its order |
| `playlist_up` / `playlist_down` | `Alt+Up` / `Alt+Down` | global; moves the current item, saved with the session |
| `rotate` | `R` | global |
| `flip_horizontal` / `flip_vertical` | `Shift+H` / `Shift+V` | global |
| `subtitle_delay_earlier` / `subtitle_delay_later` | `Alt+Left` / `Alt+Right` | global |
| `audio_delay_earlier` / `audio_delay_later` | `Alt+Shift+Left` / `Alt+Shift+Right` | global |
| `loop_ab_start` / `loop_ab_end` | `Shift+[` / `Shift+]` | global |
| `speed_up` / `speed_down` | `]` / `[` | global |
| `speed_reset` | `Backspace` | global |
| `speed_toggle` | `Shift+Backspace` | global; `1×` ↔ `playback.custom_speed` |
| `subtitles_toggle` | `V` | global |
| `screenshot` | `Ctrl+S` | global |
| `media_info` | `I` | global |
| `picture` | `P` | global |

Only actions Cerium implements appear here; the registry and this table move together. The
shortcut editor offers Reset per action and Reset all.

Rules:

- `Esc` is reserved for dismissing the current layer (popup → fullscreen → nothing). It cannot be
  rebound to quit.
- Duplicate bindings are rejected at capture time with the conflicting action named.
- A shortcut is inactive while a text field has focus.
- The editor shows the physical chord as egui reports it; layout-specific display names are not
  invented.
- Reset one action, reset a section, reset all. Reset-all requires confirmation.
- Unknown actions in the file are ignored with a warning; missing actions take defaults.

## 11. Validation and tests

Each typed value gets a unit test for its boundaries and one round-trip through TOML. The settings
test matrix includes:

- Missing file → defaults.
- Empty file → defaults.
- Corrupt TOML → defaults + warning + preserved file.
- Unknown key → warning, other values intact.
- Out-of-range int/float → clamp + warning.
- Invalid enum → that key’s default.
- Schema version 0/999 → migration path or explicit refusal with defaults.
- Read-only file/directory → load succeeds from memory, save reports an error visibly.
- Duplicate shortcut, reserved shortcut → rejected.
- Every registry key has a default that passes its own validator.
- Every `live` mapping is exercised against a real player in an integration test where the
  environment allows it; otherwise the test is marked ignored with a reason, not deleted.

## 12. Migration policy

- `schema_version` is mandatory. A missing version means version 1 for hand-written files, with a
  warning.
- Migrations are pure `fn(old: Value) -> Result<Value, Error>` steps, one per version, tested with
  fixtures.
- Removed keys are dropped with a warning; renamed keys are migrated explicitly.
- A file from a newer version is loaded best-effort for known keys and never rewritten
  automatically; the UI warns that it was written by a newer Cerium.
- The config directory is never touched by uninstall logic; reset is explicit.
