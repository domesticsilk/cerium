# Cerium — interface and interaction design

**Status:** proposed, for approval. This document is the design contract for Cerium 1.0.
**Visual reference:** [07-branding.md](07-branding.md) and the assets in `assets/`.

## 1. The idea in one paragraph

A dark room with a film in it. The video is full-bleed and the interface is a thin instrument
panel that appears when needed. Warm off-white text, one amber accent that means “this is where
you are” or “this is active”, and no decoration that does not carry information. The window is
frameless but behaves like a window: it moves, resizes, minimizes, maximizes and closes. Nothing
is hidden that a person needs; nothing is shown that the engine cannot do.

## 2. Layout model

### Window

| Property | Value |
| --- | --- |
| Default size | 1280 × 720 logical px |
| Minimum size | 360 × 260 (settings temporarily raises it to 640 × 400) |
| Aspect | Free; video letterboxes inside |
| Frame | Frameless, 12 px corner radius when floating; square when maximized or fullscreen |
| Border | 1 px `hairline` inside the window edge; removed in fullscreen |
| Title bar | 40 px, part of the app, draggable; double-click maximizes |
| Chrome | Bottom overlay over the video; auto-hides |
| Resize | 6 px edge/corner hit zones, all eight directions |
| Background | `bg` when no video; video otherwise |

On Linux frameless windows have no native shadow (Wayland and X11 compositors decide). Cerium
does not fake one with a large translucent margin. The hairline and the rounded mask are the
window’s edge.

### Video area

- Fills the window from the top-left to the bottom-right. The title bar and controls overlay it;
  they do not shrink it.
- When chrome is hidden, the callback covers the full window and the video is the only thing
  visible.
- Letterbox/pillarbox bars are `bg`, not pure black, so the video edge is perceptible on OLED and
  the interface does not look like a hole.
- Cursor hides with the chrome after the timeout; it returns on any pointer movement.
- Chrome wakes on pointer movement, clicks, keys, scroll and touch; focus changes and modifier
  keys do not wake it. A pointer parked over the video or the controls does not hold the chrome
  open.

### Chrome

Two layers:

1. **Scrub layer** — full-width, 24 px hit area, 4 px track, chapter ticks, hover thumbnail and time bubble.
2. **Control row** — 64 px high, `surface` gradient behind it, containing transport, timecode,
   title/chapter, and the right-side tools.

The bottom gradient is `rgba(10,11,12,0.92)` at the bottom to transparent at the top, 96 px tall.
No blur, no glass, no rounded floating bar. The controls sit on the film, not in a card.

### Breakpoints

| Width | Behaviour |
| --- | --- |
| ≥ 1100 | Full control row: all tools with labels where useful |
| 900–1099 | Timecode total hides first; tool labels hide; icons remain |
| 720–899 | Chapter title truncates; volume becomes icon + popover slider |
| < 720 | Playlist becomes a full-height overlay; settings navigation becomes a top tab row; timecode shows current time only |
| < 520 height | Chrome compresses to 48 px; progress bar remains |

Nothing essential is removed at any width. Secondary text truncates; controls do not.

## 3. Colour

All values are sRGB. Contrast is measured against the surface the text actually sits on.

| Token | Hex | Use | Contrast |
| --- | --- | --- | --- |
| `bg` | `#0A0B0C` | Window background, letterbox | — |
| `surface` | `#141517` | Title bar, panels, popups | — |
| `surface-raised` | `#1B1C1E` | Menus, hover rows, modal | — |
| `surface-sunken` | `#070809` | Video area when idle, wells | — |
| `hairline` | `#2A2B2E` | 1 px borders, dividers, track | Decorative |
| `hairline-strong` | `#3A3B3F` | Focused input border, slider hover | Decorative |
| `text` | `#F2F0EA` | Primary text, icons | 17.3:1 on `bg`; 16.0:1 on `surface` |
| `text-secondary` | `#A8A6A0` | Timecode, metadata, descriptions | 8.1:1 on `bg`; 7.5:1 on `surface` |
| `text-tertiary` | `#8A8983` | Hints, disabled-adjacent labels | 5.6:1 on `bg`; 5.2:1 on `surface` |
| `accent` | `#D9A441` | Active state, playhead, focus accent, selected track | 8.8:1 on `bg`; 8.1:1 on `surface` |
| `accent-hover` | `#E4B45C` | Hover on accent controls | > 8:1 |
| `accent-pressed` | `#C49132` | Pressed accent | > 7:1 |
| `accent-soft` | `#2A2113` | Selected row background | Accent text 7.0:1 |
| `danger` | `#E06C5A` | Error icon, destructive action text | 6.1:1 on `bg`; 5.6:1 on `surface` |
| `danger-soft` | `#2B1714` | Destructive hover background | — |
| `scrim` | `rgba(0,0,0,0.62)` | Modal/backdrop, drop overlay | — |

Rules:

- Amber is used for state: playing indicator, active tool, selected row, playhead, focus accent.
  It is never a decorative fill for large areas.
- Off-white on amber is not allowed (1.97:1). Text on amber is `bg`, and only for a primary
  button if one is ever added.
- Danger is only for errors and destructive actions. Errors are not red banners across the app.
- No gradients except the chrome scrim and the loading shimmer. No pure black `#000` for UI
  surfaces; it is reserved for letterbox if the user chooses it (P2).
- Colour is never the only carrier of meaning. The playing row has a bar and a label, not just
  amber text. An error has an icon and copy, not just red.

### Themes

Six dark palettes ship: Cerium (default), Gruvbox, Nord, Catppuccin Mocha, Tokyo Night and
Dracula. A theme swaps the full token set above — background, surfaces, text, hairlines, accent,
danger, and the soft variants — but never layout, spacing, type or motion. Every accent is
checked at 4.5:1 against both `bg` and `surface`, and body text at 7:1.

A custom accent overrides only `accent`, `accent-hover`, `accent-pressed` and `accent-soft` over
the selected theme. The picker stores `#RRGGBB` exactly; rendering lightens the colour until it
reaches 4.5:1 on both surfaces, so a near-black accent stays readable instead of disappearing.
“Theme default” clears the override. The brand mark is exempt: it keeps the off-white arc and
amber tick on every theme, so identity survives a palette change.

## 4. Typography

| Role | Face | Size / line | Weight | Use |
| --- | --- | --- | --- | --- |
| Display | Instrument Sans | 28 / 34 | 500 | Empty state, About name |
| Heading | Instrument Sans | 20 / 26 | 600 | Settings section, error title |
| Title | Instrument Sans | 15 / 20 | 500 | File name, panel title |
| Body | Instrument Sans | 13 / 18 | 400 | Labels, descriptions, menus |
| Body strong | Instrument Sans | 13 / 18 | 600 | Active label, values |
| Caption | Instrument Sans | 12 / 16 | 400 | Metadata, hints |
| Timecode | IBM Plex Mono | 12 / 16 | 400 tabular | Position, duration, frame counters |
| Badge | Instrument Sans | 11 / 14 | 600, 0.02 em | Level badges, “Next file”, “Restart” |

- Instrument Sans is bundled under the SIL Open Font License; IBM Plex Mono under the OFL.
- Instrument Sans covers Latin. Other scripts (CJK, Arabic, Hebrew, …) come from the system
  font provider on demand (fontconfig on Linux); no font is guessed for the UI chrome itself.
- File names shown inside the app are reordered with the Unicode bidi algorithm so RTL names
  read correctly; the window title is passed to the OS in logical order.
- Numerals in timecode are tabular and do not jitter.
- Letter spacing is 0 by default; badges and all-caps micro labels get +0.02 em. No all-caps
  sentences.
- Text scaling follows `interface.scale`; the layout reflows rather than clipping.
- Maximum line length for descriptions: 72 characters; settings help text wraps at the content
  column, not the window edge.

## 5. Spacing, radii, borders

- Spacing scale: 4, 8, 12, 16, 24, 32, 48. No arbitrary values in widgets.
- Radii: 4 (inputs, small buttons), 8 (popups, panels), 12 (window mask), full (only the play
  button and the volume thumb). Not every surface is a pill.
- Borders: 1 px `hairline`. Focus: 2 px `text` ring with 2 px offset; on an amber control the ring
  is `text`, never amber-on-amber.
- Elevation: none. Popups are distinguished by `surface-raised` and a hairline, not by a blurry
  shadow. A soft `0 8px 24px rgba(0,0,0,0.45)` is allowed only for transient menus on X11 where
  the compositor provides no shadow; it is not a design motif.
- Hit targets: minimum 32 × 32 for icon buttons, 24 px height for the seek hit area, 44 px for
  list rows. Visual size may be smaller than the hit area.

## 6. Motion

| Event | Duration | Easing |
| --- | --- | --- |
| Hover/press colour | 100 ms | ease-out |
| Control hover/press (transport, volume, seek thumb) | 90–120 ms | ease-out |
| Chrome show/hide | 180 ms | cubic-bezier(0.2, 0, 0, 1) |
| Popup open | 160 ms, 4 px rise + fade | cubic-bezier(0.2, 0, 0, 1) |
| Popup close | 100 ms, fade | ease-in |
| Play button fade (paused) | 140 ms | ease-out |
| Seek thumbnail swap | 120 ms crossfade | ease-out |
| Toast in/out | 180/140 ms | ease-out/ease-in |
| Loading shimmer | 1200 ms loop | linear |

The previous seek thumbnail stays visible, blurred at its last frame, while the next second
decodes; the bubble never blanks between positions.

- No bounce, no spring overshoot, no parallax, no scale-up on hover larger than 1.0.
- With `reduced_motion`, all durations become 0 except the loading indicator, which becomes a
  static “Opening…” label plus a non-animated progress line.
- Motion never delays input. A popup is interactive while it animates.
- No animation runs when the window is occluded or the app is suspended.

## 7. Window chrome

```
┌──────────────────────────────────────────────────────────────────────┐
│  ◐ Cerium            file-name.mkv                         –  □  ×   │ 40 px
├──────────────────────────────────────────────────────────────────────┤
│                                                                      │
│                              VIDEO                                   │
│                                                                      │
│                                                                      │
│  ────────────────────────────────────────────────────────────────    │ 4 px
│  ▶   00:12 / 01:48   Chapter · Title        🔊 ──  CC  A  1×  ☰  ⛶  │ 64 px
└──────────────────────────────────────────────────────────────────────┘
```

- Left: 16 px mark, 8 px gap, “Cerium” in 13 px/600 only when no file is open; otherwise the file
  name in 13 px/500, ellipsized in the middle if needed, with the full name in a tooltip.
- Right: pin (X11 only), minimize, maximize/restore, close. Each 40 × 40 hit area, 16 px icons,
  1.5 px stroke. Hover: `surface-raised`; close hover: `danger-soft` with `danger` icon. The pin
  sits left of minimize and keeps the accent on while active. No macOS traffic lights, no fake
  window dots.
- Drag anywhere on the title bar except the buttons. Double-click toggles maximize.
- The title bar is hidden in fullscreen; it returns with the chrome.
- A 1 px `hairline` separates the title bar from the video only when chrome is visible; when
  hidden, the video is uninterrupted.

### Window controls

- Pin: toggle `WindowLevel::AlwaysOnTop`; X11 only, absent on Wayland. Pressing it again restores
  the normal level; the state lasts for the session and is not persisted.
- Minimize: `ViewportCommand::Minimized(true)`.
- Maximize/restore: toggle `Maximized`; the icon changes between square and overlapping squares.
- Close: requests close; if a file is playing, it saves the resume position first (no dialog).
- Keyboard: `Ctrl+W` closes the window, `Ctrl+Q` quits. `Q` quits only when no text field has
  focus and no modifier is held. `Esc` never quits.

## 8. Transport and seek

### Control row

Left to right:

1. Play/pause — 32 px icon button; icon morphs, no circle around it in the row.
2. Timecode — `00:12 / 01:48` in Plex Mono; current time `text`, separator and total
   `text-secondary`; hours appear only when the duration is ≥ 1 h (`1:02:03`).
3. Title/chapter — optional; title in `text`, chapter in `text-secondary` after a middot. Truncates
   before the tools.
4. Spacer.
5. Volume — icon button; slider appears on hover/focus and in a popover at narrow widths.
6. Subtitles — `CC` icon with a dot when a subtitle track is selected and visible; opens a menu
   with track choice, Size, Position, Background and Reset.
7. Audio — speaker-waveform icon; opens track menu.
8. Loop — circular two-arrow repeat icon; small `1` for file loop, a dot for playlist; opens
   Off/File/Playlist.
9. Speed — text button `1×`, `1.25×`; opens a presets menu.
10. Playlist — list icon; toggles the panel; a count badge when > 1.
11. Fullscreen — expand icon; `Esc` exits.

The center play button is separate: a 64 px circular button at the centre of the video, shown
only when paused or ended, with a 0.35 scrim behind the icon and a gentle fade. It is not shown
during playback, while scrubbing, or when a menu is open. Clicking the video toggles playback; the
centre button is the same action with a larger target.

### Seek bar

- 4 px track `hairline`; elapsed `accent`; thumb 12 px `text` appears on hover/drag.
- Hover: 16 px hit expansion; a 192 px thumbnail of that moment plus a time bubble with `00:12` and chapter title. Audio-only files keep the time-only bubble. The thumbnail comes from a separate headless mpv core, so playback never seeks or stalls.
- Click seeks; drag scrubs with live preview time; release seeks. Seeking while paused updates the
  frame (mpv handles it) and keeps pause.
- Chapter ticks: 2 px × 6 px `text-tertiary` at chapter boundaries; the current chapter is amber.
- Keyboard: Left/Right ±5 s; Shift ±1 s; Home/End start/end. Holding repeats at the OS key rate.
- No buffered-ahead bar: local files do not have a meaningful one, and a fake bar is not shipped.

### Volume

- Icon reflects mute/level (three states: muted, low, high).
- Click icon toggles mute; scroll over the icon or slider adjusts by `volume_step`.
- Slider 96 px on wide layouts, 72 px at medium; popover at narrow.
- Value tooltip `72%` appears while dragging.
- Above 100% is reachable only when `audio.volume_limit = 130`; the track shows a subtle notch at
  100%.

## 9. Menus and popups

- Anchored to the control that opened them; 8 px gap; width 190–320 px. A menu never exceeds the
  window: it is capped 24 px short of the edge and scrolls when the content does not fit, so a
  360 × 260 window still reaches every action.
- `surface-raised`, 1 px `hairline`, radius 8, padding 4. Items 36 px high, 12 px horizontal
  padding, 8 px icon gap.
- Item states: hover `surface`, selected `accent-soft` + amber check, disabled `text-tertiary`
  with the reason in a tooltip.
- Track menus: “No subtitles” / “No audio” first where applicable, then tracks grouped by
  language with a check on the active one. Labels come from mpv metadata; a missing title shows
  `Track 2 · eng · AAC 5.1`, not `2: `. The Audio track submenu and the bottom audio menu end
  with “Load external audio…”, which adds the chosen file as a real external track.
- Speed menu: 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4; current checked; “Reset” at the bottom.
- Playlist panel: 320 px wide, full height below the title bar, `surface`; header with count and
  clear; rows with index, title, duration, playing bar; hover reveals remove. Empty state explains
  how to add files. It is not a modal and does not pause the video.
- Context menu on the video: Play/Pause, Stop, Open file…, Audio track, Subtitles, Fullscreen,
  Always on top (X11 only), Settings, Shortcuts, About Cerium. Track lists are submenus that open
  beside the parent and shift to stay inside the window. No “Save frame” until P2.
- Popups close on `Esc`, on click outside, and when the window loses focus.

## 10. Screens

### 10.1 Empty

```
                    ◐
                 Cerium
        Open a file, or drop one here.

            [ Open file… ]   Recent

   film.mkv                 01:48:12
   concert.flac             04:12
   lecture.mp4              52:10
```

- Mark at 40 px, `text` at 90% opacity; wordmark 28 px.
- One primary action (`Open file…`) and a text list of up to five recent files.
- Recent rows show name and duration; missing files are removed with a toast when selected.
- “Open file…” uses the portal picker; `Ctrl+O` works.
- Opening one file queues the supported media files in the same directory, sorted naturally by
  name, with that file selected. Picking several files, opening a playlist or dropping files
  keeps the explicit list and order.
- No giant illustration, no feature grid, no tips carousel.
- If history is empty, the recent block is omitted, not filled with placeholder text.

### 10.2 Loading

- The previous frame stays visible if a file is already open; a 2 px indeterminate `accent` line
  replaces the seek track, and the title bar shows “Opening …”.
- If no file was open, the empty screen stays and the same line appears at the bottom of the
  content block.
- Cancel is `Esc` or opening another file; no modal spinner.
- After 5 s, a secondary line appears: “Still opening. The file may be slow or damaged.” After
  10 s the load fails with the error state.

### 10.3 Video

- Full-bleed video; chrome overlay; centre play button when paused.
- Title bar shows the file name; if the file has a media title, it appears in the control row, not
  as a replacement for the name.
- Chapter title appears next to the timecode, not as a separate banner.
- Track changes show a 1.5 s toast with the new track name, no permanent indicator.
- A dropped subtitle shows a toast: “Subtitles: English (external)”.

### 10.4 Audio-only

- An audio file with an embedded cover uses the video canvas: the engine decodes the cover as a
  regular video stream (album-art flag), letterboxed with the same transport and seek bar. The
  cover is never generated from audio.
- Without cover art, a dedicated, honest view: a 160 px tile with the Cerium mark on
  `surface-raised` and the file extension in Plex Mono.
- Title (file name or metadata title), artist · album if present, codec · sample rate · bitrate.
- The same transport and seek bar; no waveform, no fake visualizer, no spinning record.
- The centre play button works as in video.

### 10.5 Error

```
                        ⚠
                Can't play this file.
        The file uses a codec this build can't decode.

             [ Open another file ]   [ Show details ]

   ── details ─────────────────────────────────────────────
   MKV · VP9 Profile 2 · E-AC-3
   mpv: Could not open codec.
   [ Copy details ]
```

- The warning icon is `danger`, 24 px; the title is 20 px; the cause is one sentence.
- Primary action first; details expand in place, monospace for engine lines.
- “Open another file” always present; “Try again” appears for transient errors (device lost,
  renderer restart).
- The empty-state chrome remains usable; the app does not become a dead end.
- For engine-init failure, the window shows the same shape with “Cerium could not start its
  playback engine.” and actions “Copy details”, “Quit”. Settings and reset are available from
  the menu if the settings file is the cause.

### 10.6 Drop target

- Dragging files over the window shows a `scrim` and a 1 px `text-secondary` inset rectangle at
  12 px, with the mark and “Drop to play” (one file) or “Drop 3 files to queue”.
- The rectangle is not dashed; dashes read as a placeholder.
- Dropping appends to the playlist and plays the first dropped item; if a file is playing, the
  first dropped item replaces playback and the rest queue.
- Unsupported files are rejected individually with a toast naming the file.

### 10.7 Settings

Full-window page, `bg`, with the title bar still available (drag/close). It replaces the video
while open; the video keeps playing (audio continues). A small “Back to player” action returns.

```
┌  Settings ─────────────────────────────── Search ────────────────┐
│  Playback        Playback                                       │
│  Video           ─────────────────────────────────────────────  │
│  Audio           Resume where you left off            [ on ]    │
│  Subtitles       Continue files longer than           [ 60 s ]  │
│  Interface       Autoplay the next item              [ on ]     │
│  Window          Seek step                            [ 5 s ]   │
│  Playlist        ...                                            │
│  Shortcuts                                                      │
│  Advanced        Show: [ Standard | Expert | Advanced ]         │
└──────────────────────────────────────────────────────────────────┘
```

- Left navigation 200 px, sections as above; active section `accent-soft` with an amber 2 px
  leading bar.
- Content max width 720 px; one column; section title 20 px; rows 48–64 px high.
- A row: label (13/500), help text (12/400 `text-secondary`), control right-aligned; reset arrow
  appears when the value differs from default.
- Level selector is a segmented control in the header; Standard is default. Changing the level is
  a view preference and is remembered per session, not written to settings.
- Search filters rows across all levels and shows a level badge on each result; selecting a result
  jumps to the section.
- Restart-only rows show a `Restart` badge and a global banner: “Some changes take effect when
  Cerium restarts.” with “Restart now” (quits and relaunches) and “Later”.
- Apply failures revert the control and show a toast; they never leave a value displayed that the
  engine rejected.
- No OK/Cancel/Apply footer. Autosave, with a quiet “Saved” indicator that appears for 1 s after a
  change (or “Could not save” if the write fails).

### 10.8 Shortcuts

- Table: action, binding(s), reset. Capture: click a binding, press a chord; `Esc` cancels
  capture, `Backspace` clears (if the action allows no binding).
- Conflict: “Already used by Fullscreen” inline, binding rejected.
- Reserved: `Esc` cannot be reassigned; a note explains why.
- Search by action name; “Reset all” requires confirmation.

### 10.9 Media information

- A modal panel 560 px wide, `surface-raised`, with sections: File, Video, Audio, Subtitles,
  Playback.
- Rows are label/value, values selectable; long values wrap.
- “Copy” copies the whole panel as text.
- No graphs, no bitrate sparkline, no fake “quality score”.

### 10.10 About

- Mark 48 px, “Cerium”, version, one-sentence description.
- Engine: mpv version, FFmpeg version, libplacebo, renderer, GL.
- License and credits link; font licenses.
- “Copy diagnostics” and “Open config folder”.
- No update checker, no social links, no donation banner.

## 11. Component states

Every interactive component defines:

| State | Visual |
| --- | --- |
| Default | Text/icon `text`; transparent background |
| Hover | Background `surface-raised` (or `surface` on a raised panel); 100 ms |
| Pressed | Background `surface-sunken`; icon/text unchanged; no scale |
| Focus (keyboard) | 2 px `text` ring, 2 px offset; always visible, never removed by mouse |
| Selected/active | `accent-soft` background; amber icon or 2 px leading bar; text remains `text` |
| Disabled | `text-tertiary` at 60%; no hover; tooltip gives the reason if one exists |
| Busy | A 12 px rotating arc only where an operation is pending; never on play/pause |
| Error | `danger` icon and text; inline message, not just a colour |

Toggles are switches, not checkboxes, for immediate settings; checkboxes are used in lists where
multiple selection is expected. Sliders show their value on hover/drag and support arrow keys
(±step) and Page Up/Down (±10 steps).

## 12. Keyboard and focus

- Tab order: title bar controls → video → seek → transport left to right → tools → playlist →
  settings. No focus traps; `Tab` from the last control returns to the first.
- `Esc` order: close popup/menu → exit fullscreen → clear search → return from settings → nothing.
  It never closes the window.
- Space toggles playback unless a control with a space action has focus (buttons activate with
  Space; sliders do not).
- All custom-painted controls expose an AccessKit role, name, value and enabled state. A slider
  exposes numeric value and min/max; a toggle exposes checked; a menu exposes expanded.
- Focus is restored to the control that opened a popup when it closes.
- The playing item in the playlist is announced; track changes are announced via a live region
  equivalent (AccessKit event) without moving focus.

## 13. Accessibility specifics

| Requirement | Decision |
| --- | --- |
| Text contrast | ≥ 4.5:1 for all body text; measured tokens above |
| Non-text contrast | ≥ 3:1 for focus rings, slider tracks against surfaces, icons that carry state |
| Colour-only meaning | Not used: playing state has a bar and text; errors have icons and copy |
| Text scaling | `interface.scale` 75–200%; layout reflows, controls do not clip |
| Reduced motion | Setting and respect for the platform preference where detectable |
| Screen reader | AccessKit names/roles/values; Orca tested on KDE/GNOME |
| Keyboard only | Full session possible: open, play, seek, volume, tracks, playlist, settings, close |
| Captions | Subtitle rendering is mpv's; UI copy is plain English; no icon-only destructive actions |
| Flashing | No flashing content; the loading shimmer is low-contrast and slow |
| Pointer | Every pointer action has a keyboard equivalent; drag-only actions (playlist reorder P2) get alternatives |

## 14. Copy rules

- Sentence case. No Title Case Everywhere.
- No exclamation marks. No “Oops”, “Whoops”, “Awesome”.
- Verbs first for actions: “Open file…”, “Show details”, “Copy diagnostics”.
- Errors say what happened and what to do; they do not blame the user or expose a stack trace as
  the primary message.
- Numbers and units have a space: `1.25×`, `5 s`, `1080p`, `4K`.
- “Cerium” is always capitalised; the binary and config names are lowercase `cerium`.
- Empty states never say “No data”; they explain the next action.
- Settings help text describes the consequence: “Uses the GPU when the driver supports it. Falls
  back to software automatically.”
- Do not call the user “user” in UI copy.

## 15. What the interface must never do

- Show a control that does nothing.
- Show a value the engine did not accept.
- Cover the video with a permanent toolbar.
- Use a fake waveform, fake spectrum, fake bitrate graph or fake buffering bar.
- Use a play triangle as the entire brand.
- Copy macOS traffic lights, Windows title bars, or a generic “media player” rounded-card grid.
- Animate a control after the user has already acted.
- Hide the close button in fullscreen with no keyboard exit (Esc and F always work).
- Require a mouse for any core action.
- Interrupt playback with a modal.

## 16. Open design questions

- Exact icon set: draw 20 icons on a 24 px grid, 1.5 px stroke; verify at 16 px in the title bar.
- Whether the playlist panel pushes the video or overlays it. Proposal: overlay, because the video
  target should not resize when a queue is opened (resizing the target is the most expensive UI
  action). Confirm in the prototype.
- Whether the title bar shows “Cerium” or the file name when a file is open. Proposal: file name;
  the mark stays at the left as identity.
- Whether the settings page keeps video visible in a corner. Proposal: no; audio continues, and a
  “Back to player” affordance is enough.
- Light theme is P2 and must be a full token review, not an inverted palette.
