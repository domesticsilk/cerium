# Cerium: audio mode

**Status:** implemented; Linux verification complete, visual sign-off pending.
**Related:** [06-ui-ux.md](06-ui-ux.md), [07-branding.md](07-branding.md),
[08-engineering.md](08-engineering.md), [12-testing.md](12-testing.md).

## 1. What changes

`View::AudioOnly` stops being a placeholder. It becomes the presentation for anything mpv
reports as audio with no real video track, including files that carry embedded cover art. A
video track with the `albumart` flag is artwork, not video; `view_for_state` ignores it.

One libmpv instance, one `PlaybackState`, one `Playlist`, one `UiCallbacks`/`Command` path.
Nothing is recreated when the view switches.

## 2. Visual direction: "sleeve and liner notes"

The window is a matte sleeve. Cover art is the object; the metadata is set like liner notes; the
transport is a quiet hardware deck. The references below were collected with the Pinterest MCP
and inspected, not copied.

| Reference | Property observed | Translation |
| --- | --- | --- |
| Glass "Now Playing" phone player | Art > title > artist > seek > transport; times anchored to the seek ends; transport grouped shuffle / previous / play / next / repeat | Same reading order and grouping. Glass, blur, gradient and the coloured backdrop are rejected. |
| Blue "Up Next" queue | Dense rows; bold title, secondary artist · duration; current row unmistakable; reorder handle | Dense queue rows, one-line metadata, accent current marker, duration right-aligned in mono. The heavy filled row and thumbnails are rejected. |
| Nirvana album page | Album art as one square object; thin rules; a right-hand track index | Square artwork with a hairline; the queue is an edge panel with rules, not a floating card. |
| "Midnight" now-playing card | Art left, small eyebrow, very large title, small line beneath, controls below | Two-column wide layout with a large display title. The serif, warm gradient and vinyl silhouette are rejected. |
| White turntable mock-up | Paper labels, fine mechanics, physical controls | Matte surfaces, 1 px hairlines, no glow, no fake skeuomorphism. |

Cerium identity stays: Cerium Black, warm neutrals, Instrument Sans, IBM Plex Mono, amber as
signal. No waveform, no visualiser, no spinning record, no glass. The optional cover backdrop is
a veiled surface, not a glow behind the sleeve.

Dials: **ENERGY 1 / RHYTHM 1 / MOTION 2**. One object (the sleeve), one reading column, one
quiet deck. The screen is deliberately calm; motion is short, purposeful and ease-out: the queue
column slides and fades in (compact sheet rises opaque), a new track settles its sleeve and liner
notes, artwork fades onto its frame, and play/pause crossfades. Nothing loops, nothing decorates
the music.

Motion is part of the screen, not a layer on top of it. Durations stay between 120 ms for a
hover and 340 ms for a track change. The compact queue is a full sheet, so it rises with an
opaque surface instead of fading through the sleeve. Every transition snaps to its end state
when reduced motion is on.

## 3. Layout

Two breakpoints, driven by the space left after the 40 px title bar.

**Wide** (`content.width >= 620 && content.height >= 300`)

```
┌ album art (up to 380 px) ┐   ALBUM (eyebrow, mono, tertiary)
│                          │   Track title (display, fitted)
│                          │   Artist
│                          │   ───────────────────────────
│                          │   FLAC · 2 CH
│                          │   NEXT  <title> · <artist>
└──────────────────────────┘
────────────────────────────────────────────────────────────
00:42 ──────────────●────────────────────────── 03:58
[shuffle] [repeat] [backdrop]      [prev] [play] [next]      [queue] [mute] [volume]
```

**Compact** (`< 620` wide or `< 300` high): 64–128 px art left, title/artist/album right,
technical line dropped, next line hidden, transport in three anchored groups.

The transport is always visible in audio mode. The video-style 2.2 s fade does not apply. The
seek bar keeps the existing hover time preview; audio has no thumbnail bubble.

**Queue** is a right-edge panel, `min(360, width × 0.4)` wide, opened by the queue button and
closed by its close button. In a wide window it takes its own column, so the liner notes are
never covered; at compact sizes it becomes a sheet running to the bottom edge instead of a
useless single row above the transport. Rows are 50 px: title, artist · album, mono duration.
The current row gets a 2 px accent left rule and an accent title, not a filled card. Clicking a
row selects it through `Command::Select`; removal and reorder live in the existing video
playlist. There is one `Playlist`.

Wide windows also show a `NEXT` line under the technical line, so the next track is visible
without opening the queue.

## 4. Artwork

Sources, in order:

1. Sidecar image next to the file: same stem first, then `cover`, `folder`, `front`, `album`
   with `.jpg`, `.jpeg`, `.png` (case-insensitive).
2. Embedded attached picture, extracted from the file by a headless mpv core with
   `cover-art-auto=no`, `vo=null`, screenshot to an XDG cache JPEG. A track must have the
   `albumart` flag; mpv-decoded audio is never used as a picture.
3. Missing: a quiet raised tile with the Cerium mark and the extension in Plex Mono.
4. Failed decode/extraction: the same tile with "Artwork unavailable" in tertiary text.

Extraction and image decoding run on a worker thread. The UI receives RGBA and uploads a
texture; it never blocks on disk or JPEG work. Extracted files live in
`$XDG_CACHE_HOME/cerium/artwork/<key>.jpg`, keyed by absolute path + size + mtime, so the MPRIS
`mpris:artUrl` is a stable file URL. Cover art is fitted into a square, never cropped, never
stretched; the square is 1 px hairline on the background.

The probe core is also the queue metadata reader: title, artist, album and duration for one
visible queue row at a time (single request in flight, no scan backlog). Results are cached for
the session. A missing tag falls back to the file name; a failed read shows the file name only.

## 5. State and events

- `view_for_state`: `has_video` only. Audio with `has_cover` is `AudioOnly`.
- New `Command::Next` / `Command::Previous`, shared by the audio transport and MPRIS. Previous
  at the first entry restarts the track; next at the last entry does nothing.
- `Media` (probe) owns artwork state and the metadata cache. Polled once per frame.
- `Player::load` clears mpv's inherited `pause`; mpv pauses at EOF, and without this the
  next queue entry would load frozen. A regression test covers it.
- MPRIS `Snapshot` gains `art_url`; `same_except_position` includes it; metadata publishes
  `mpris:artUrl` when a file URL exists.
- No new dependencies. The probe uses `libmpv2` and the existing `image` crate.

## 6. Accessibility and limits

Buttons are 32 px hit targets (play 36 px compact, 44 px wide), drawn with the existing icon language, labelled
through `WidgetInfo`, with a focus ring and Enter activation. Queue rows are labelled buttons,
scroll in one vertical `ScrollArea`, and keep the current row in view. Text is clipped with the
existing `fit_text` helper; RTL uses `display_text`. Reduced motion turns the queue slide, the
track and artwork entrance, the backdrop fade, the play/pause crossfade and every hover spring
into instant cuts.
Audio mode keeps working at 360 × 260.

Known limits: the last row of a very long queue is metadata-scanned only when it is drawn; an
extracted cover is capped at 1024 px for display while the cache file keeps the full JPEG;
embedded artwork in a format the `image` crate cannot decode (for example JPEG XL) falls back to
the "Artwork unavailable" tile. These are honest boundaries, not placeholders.

## 7. Backdrops

Audio mode has three window backdrops, saved as `interface.audio_backdrop`:

- **Cover blur** (default): the sleeve downscaled once to 32 × 32 and stretched cover-wise under
  a 76 % theme veil. The blurred copy is a separate texture, so the sleeve stays sharp.
- **Cover colour**: a vertical gradient from the cover's dominant colour, mixed 82 % into the
  theme background.
- **Plain**: the theme background.

The backdrop covers the whole window, including the title bar, and is painted before the title
so chrome stays on top. It fades in over 340 ms with the track entrance and on a mode change;
reduced motion cuts it. A missing, loading or failed cover falls back to the plain theme. The
deck's 32 px backdrop button cycles the three modes; Settings → Interface exposes the same
choice.
