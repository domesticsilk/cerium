# M3 interface — 2026-12-01

Status: M3 evidence. Source `c60e126`, debug build (`./target/debug/cerium`), Xvfb with
llvmpipe. This is an interface and behaviour record, not a performance claim.

## Machine and harness

Same reference machine as the [M1 gate](2026-11-30-m1-session.md): ASUS TUF Gaming F15
FX507VU, i7-13620H, 15 GiB, CachyOS kernel 7.3.6-3, Mesa 26.3.1. Display: `Xvfb :99` at
1920×1080, `LIBGL_ALWAYS_SOFTWARE=1`, no window manager. The app window was 1280×720 at
(0, 0). Every session used fresh `XDG_CONFIG_HOME` and `XDG_STATE_HOME` directories.

Screenshots were captured with `ffmpeg -f x11grab -video_size 1280x720 -i :99` and inspected
at full size. They stay in the harness directory; this document is the record.

Test counts at this source: `cargo test --offline` → 124 lib, 2 mpv, 11 playback, 1 thumbnail;
`cargo fmt --check` and `cargo clippy --offline --all-targets -- -D warnings` clean.

## 3.1 Design tokens and components

- Palette: background `#0A0B0C`, surface, accent `#D9A441`, danger, text/secondary/tertiary.
  Spacing, radius and motion tokens live in `src/ui/theme.rs`; no widget picks a raw colour.
- Type: Instrument Sans Regular/SemiBold and IBM Plex Mono Regular are bundled under
  `assets/fonts/` with their OFL files. No SF Pro loader remains and no SF Pro file is bundled.
- Contrast is a test, not a judgment: `palette_has_one_accent`,
  `text_meets_contrast_on_background`, `text_meets_contrast_on_surface`,
  `foreground_on_accent_is_not_used_for_text`.
- `cerium --gallery` is a development-only page (`src/ui/gallery.rs`) rendering button states
  (default, hover, pressed, focus, selected, disabled, busy, error), toggles, fields, menu rows
  and measured contrast. It is not reachable from the player.
- Measured in the gallery: text/background 17.3:1, secondary 8.1:1, tertiary 5.6:1, accent
  8.8:1, danger 6.1:1, text/surface 16.0:1, focus ring 17.3:1. All pass their thresholds.
- Reduced motion is live (`interface.reduced_motion`): chrome fades are skipped in `root_ui`.
  `reduced_motion_skips_the_chrome_fade` asserts the opacity is 0 immediately instead of
  animating; a session toggle persisted to `settings.toml` on clean exit.

## 3.2 Settings page

Full-window page, not a modal; the host draws the title bar, window buttons and resize edges.
Sections: Playback, Video, Audio, Subtitles, Interface, Window, Playlist, History, Shortcuts.

- Levels: Standard / Expert / Advanced. Search filters by label, help text and level name, and
  searches across all sections. Per-row Reset appears only when the value differs from the
  default; "Reset all settings" requires a second click.
- Values are typed and clamped in `settings/schema.rs`; the page writes those fields directly.
- Live apply: volume, mute, volume limit, interface scale and reduced motion take effect
  immediately; hardware decode, keep-open, subtitle auto/languages/style, audio device and
  history limit use their existing player callbacks. `playlist.restore` changes show the
  restart banner with "Restart now" and "Later".
- Row layout: label column and a fixed 280 px control column, right-aligned, separated by the
  item spacing. A first build collapsed the label column to its text width and pushed controls
  left; `settings-fixed-2.png` records the corrected layout.
- Audit: all 24 setting rows bind to a field in `Settings` (24 distinct fields), and the
  Shortcuts section opens the existing editor. No row is a placeholder and no control is
  unbound. Method: row-to-field mapping read from `src/ui/settings.rs`, plus interaction with
  toggles, steppers, sliders, level filter, search, reset, restart banner and the shortcuts
  entry. The audit is static coverage plus a sample of interactions, not 24 manual clicks.
- Screenshots: settings at 1.0 with search "reduce" (`m3-reduce.png`), at 1.5
  (`scale-settings.png`), and the corrected row grid (`settings-fixed-2.png`).

## 3.3 Error states

`src/ui/mod.rs` renders the kind-specific title and human message from `11-errors.md`. The
error screen never shows a raw engine string as the primary copy.

- Mid-file decode: danger icon, "Can't play this file", the last video frame behind a scrim,
  Open another file (primary), Replay, Details, Copy details.
- Load timeout: Try again instead of Replay.
- Unsupported/load: Open another file, Details, Copy details; no frame retained.
- Engine/render init at startup: Quit plus Details/Copy details, no fake playback controls.
- Details expand to the kind and `file: <path>`; the collapsed screen shows no path.

`error_details_include_the_engine_string`, `error_titles_follow_the_error_kind` and
`only_a_mid_file_decode_error_keeps_the_last_frame` cover the logic. Screenshots:
`error-01.png`, `error-02.png`, `decode-error.png` … `decode-error-4.png`. A live reproduction
of the retained last frame with corrupted media was attempted and did not trigger a decode
error in this build; the retention rule is covered by the unit test, not by a captured frame.

## 3.4 About and diagnostics

`☰ → About Cerium` opens a modal. It shows the 48 px mark, "Cerium", version (currently
`0.1.0`), the description, then mpv 0.42.0, FFmpeg n9.1, libplacebo v7.387.0, GL
renderer/vendor, video and audio codec lines, drop counters and `hwdec-current`. Buttons:
Copy diagnostics and Open config folder (`xdg-open`).

No file path appears at info level; the panel is safe to paste into a bug report. Verified in
`about-01.png`, `about-menu.png` and `scale-about.png` (scale 1.5); the diagnostics text was
read from the rendered frame and contains no `/home/` path. Copy itself was clicked, but the
harness has no clipboard tool (`xclip`/`xsel` absent), so the clipboard contents were not read
back. The text source is the same string the panel renders.

## 3.5 Accessibility

- AccessKit labels, roles and values are set on the custom controls: transport, seek and volume
  sliders, mute, fullscreen, playlist, speed, loop, audio/subtitle/menu rows, playlist rows,
  window buttons and settings toggles.
- `core_controls_have_accesskit_labels` asserts Play/Seek/Volume/Mute/Fullscreen/Playlist/
  Playback speed/Minimize/Maximize/Close labels, button roles, slider roles and the seek/volume
  numeric values.
- `settings_controls_have_accesskit_labels` asserts the settings page exposes the toggle labels
  and that "Resume where you left off" is a checked check box.
- Focus order follows widget order and the focused field draws a 2 px focus ring. The Esc
  handling closes About before Settings before fullscreen.
- Scale 1.5 was exercised on the player, settings and About; text and hit targets scale with
  the window.

Limitation: no screen reader was run. `orca` and `accerciser` are not installed, and `sudo`
requires an interactive password on this machine. The AccessKit tree tests are the substitute
evidence; a full screen-reader session (step 3.5) remains open for M4.

## 3.6 Branding

- The C-arc mark with the amber tick is drawn from the specification geometry in
  `src/brand.rs`; no bitmap is scaled in the UI. `assets/cerium-app-icon-256.png` is the window
  icon only, with no text.
- `assets/icons/` has 16, 32, 48 and 256 px renders generated from the same geometry. The
  contact sheet (`icon-sheet.png`) was inspected: the tick reads at 16 px and the C stays open
  at every size.
- Window title and app id remain lowercase `cerium`; the in-app page says "Settings", not
  "Cerium — Settings".
- Empty state: mark, "Open a file, or drop one here", Open button, recents. Screenshots:
  `m3-empty.png`, `m3-video.png`, `m3-amber.png`.

## M3 gate

The gate is: a person who has not read the docs can open, play, change a subtitle and find a
setting, and the settings audit finds no fake or unbound controls.

Settings audit: passed as described in 3.2 (24/24 rows bound, no placeholders).

Operator session: a harness proxy ran the four actions with no documentation at hand —
opened `tracks-multi.mkv` from the command line, playback started automatically, opened the CC
menu and selected the embedded English track (the external `srt` entry is still listed),
opened Settings with `Ctrl+,`, searched "reduce", found and toggled Reduce motion, quit cleanly
and confirmed `reduced_motion = true` in the saved file. This is not the gate: the operator
wrote the docs and knows the UI.

Outstanding: one person who has not read `docs/cerium/` must repeat the four actions and their
result must be recorded here before M3 closes. Steps: open a file from the empty screen, press
Space, open the CC menu and pick a track, open Settings and find one value. No coaching beyond
those four verbs.

## Limits

- Xvfb/llvmpipe, no compositor. Fullscreen hides the app chrome but does not resize the window.
- Audible output was not monitored; volume/mute evidence is UI state and the saved settings.
- The About copy action and the Open config folder action were clicked but not read back
  (no clipboard or file-manager tool in the harness).
- Screen reader and the uninvolved-person gate are open, as stated above.
