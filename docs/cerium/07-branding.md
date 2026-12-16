# Cerium — brand and visual identity

**Status:** proposed, for approval.
**Assets:** [`assets/`](assets/) — mark, app icon, lockups, PNG renders.

## 1. Name

**Cerium** (element 58, symbol Ce) is a soft, silvery rare-earth metal. In daily life it is the
spark in a lighter flint and the polishing powder that makes glass clear. The name carries the
three ideas the product needs: a spark of playback, precision, and clarity.

- Pronunciation: **SEER-ee-um**.
- Always capitalised: “Cerium”. The binary, config directory and package name are lowercase
  `cerium`.
- The package, binary, window title and identifiers are `cerium`.
- The name is not a claim about the chemical element or a chemical company; it is a product name.
  Clearance is an open legal task (see §10).

What the name avoids: “mpv-something”, “play-something”, “-player”, and the generic
adjective-plus-noun pattern. It is short, pronounceable in English, and has no obvious negative.

## 2. The mark

A single open **C** ring with one amber tick in the opening. The C is the name, a cycle, an
aperture, and a progress arc. The tick is the flint spark and a playhead at the end of the arc.

Construction, in a 256 × 256 box:

| Part | Geometry |
| --- | --- |
| Arc centre | (128, 128) |
| Arc radius | 88 |
| Stroke | 22, round caps |
| Opening | ±28° around the right side (56° gap) |
| Tick | 16 × 48, radius 8, centred at x = 206, y = 128 |
| Tick colour | Amber `#D9A441` |

The stroke is heavy enough to survive 16 px and open enough to read as a C rather than an O. The
mark is not a play triangle, not a rounded square, not a waveform, and not a letter in a box.

### Clear space and minimum size

- Clear space on all sides: at least the width of the tick (16/256 of the mark), or 4 px at the
  smallest UI size.
- Minimum mark size: 16 px for the app icon, 20 px in the interface, 24 px in a lockup.
- Below 16 px the tick disappears; do not use it smaller.
- The mark may be rendered without the rounded-square background (UI, docs) or inside the app
  icon (desktop, launcher).

## 3. Variants

| Variant | File | Use |
| --- | --- | --- |
| Dark, full colour | `cerium-mark.svg` | Default on dark surfaces; app title bar, About |
| Monochrome | `cerium-mark-mono.svg` | Single-colour printing, embossing, favicons where the tick would blur |
| On light | `cerium-mark-on-light.svg` | Light backgrounds; charcoal arc + dark amber tick `#8A5A00` |
| App icon | `cerium-app-icon.svg` + PNG 16–512 | Desktop, launcher, package metadata, store listing |
| Lockup dark | `cerium-lockup-dark.svg` | Docs and About on dark |
| Lockup light | `cerium-lockup-light.svg` | Light documents |
| Lockup with background | `cerium-lockup-dark-800.svg`, `cerium-lockup-light-800.svg` | Social cards, README header |

Rules:

- On dark, the arc is `#F2F0EA`; the tick is `#D9A441`. Do not invert the tick to off-white on
  dark; the tick is the one constant accent.
- On light, the arc is `#141517`; the tick is `#8A5A00`, not `#D9A441`. Amber at `#D9A441` on
  `#F5F2EA` is 1.97:1 and fails non-text contrast; the darker amber is 5.3:1.
- Monochrome is all one colour, including the tick. It is for reproduction, not for the main UI.
- The app icon keeps the rounded square: 56/256 radius (21.9%), background `#0A0B0C`, 1 px
  hairline `#26282D` inside the edge.
- Do not place the mark on a busy photo or video frame. If a background is unavoidable, use a
  solid scrim first.

## 4. Palette

| Token | Hex | Role | Contrast |
| --- | --- | --- | --- |
| Cerium Black | `#0A0B0C` | Primary background, app icon | — |
| Charcoal | `#141517` | Surfaces, title bar, panels | — |
| Charcoal Raised | `#1B1C1E` | Menus, hover rows | — |
| Hairline | `#2A2B2E` | Borders, dividers | Decorative |
| Off-white | `#F2F0EA` | Primary text, arc | 17.3:1 on black |
| Warm Grey | `#A8A6A0` | Secondary text, timecode total | 8.1:1 on black; 7.5:1 on charcoal |
| Muted Grey | `#8A8983` | Hints, tertiary labels | 5.6:1 on black; 5.2:1 on charcoal |
| Amber | `#D9A441` | Active state, tick, playhead | 8.8:1 on black; 8.1:1 on charcoal |
| Amber Hover | `#E4B45C` | Hover on amber controls | > 8:1 |
| Amber Pressed | `#C49132` | Pressed amber | > 7:1 |
| Amber Soft | `#2A2113` | Selected row | 7.0:1 with amber text |
| Ember | `#E06C5A` | Errors, destructive actions | 6.1:1 on black; 5.6:1 on charcoal |
| Ember Soft | `#2B1714` | Destructive hover | — |
| Light Paper | `#F5F2EA` | Light documents, light lockup | — |
| Dark Amber | `#8A5A00` | Tick/text on light | 5.3:1 on paper |

Usage ratio: roughly 70% near-black, 20% warm neutrals, 8% off-white, 2% amber. Amber is a
signal, not a surface. Never set off-white text on amber: 1.97:1.

The table above is the Cerium theme and the default identity. Alternate palettes (Gruvbox, Nord,
Catppuccin Mocha, Tokyo Night, Dracula) replace the surface, text, accent and danger tokens, and a
user accent may replace the accent family. The mark is not themed: the arc stays off-white and
the tick stays amber `#D9A441` on every palette, because it is the recognition element. Do not use
the active theme accent inside the mark, the app icon or the lockups.

The palette is warm neutral, not blue-grey and not pure black. Pure `#000` is allowed only for
letterbox if the user selects it (P2); the default letterbox is Cerium Black.

## 5. Typography

| Role | Face | Licence | Notes |
| --- | --- | --- | --- |
| Interface, wordmark | Instrument Sans | SIL OFL 1.1 | Variable, weights 400–700; bundled |
| Persian | Vazirmatn | SIL OFL 1.1 | Regular and SemiBold; bundled |
| Timecode, technical values | IBM Plex Mono | SIL OFL 1.1 | Regular; bundled; tabular by nature |

Wordmark: Instrument Sans SemiBold (600), 96 px reference size, tracking −2.5%, converted to
outlines in the lockup assets so it renders identically without the font installed.

Type rules:

- UI sizes: 11, 12, 13, 15, 20, 28 px with the line heights in [06-ui-ux.md](06-ui-ux.md).
- Weights: 400 body, 500 titles, 600 headings and wordmark. Do not use 700 except for the
  wordmark at very small sizes, where 600 is not available.
- No synthetic bold or italic. If a weight is missing, use the nearest real weight.
- No letter-spacing on body text. Badges and micro labels: +0.02 em.
- Fallback: Persian glyphs resolve to Vazirmatn per glyph after the Latin face; remaining
  scripts Instrument Sans and Vazirmatn lack resolve through the system font provider
  (fontconfig on Linux). The brand face never changes; only the missing glyphs do.
- Do not use SF Pro, Inter, Roboto, or a generic “system-ui” as the brand face. Those are
  fallbacks, not identity.

## 6. Iconography

- 24 × 24 grid, 20 × 20 live area, 1.5 px stroke, round caps and joins, no fills except play and
  pause, which are solid for legibility at 16 px.
- Icons are drawn for Cerium, not taken from a mixed set. A consistent stroke weight matters more
  than a large catalogue.
- Core set: play, pause, previous, next, volume (three levels), mute, subtitles (CC), audio track,
  speed, playlist, fullscreen, exit fullscreen, minimize, maximize, restore, close, chevron,
  check, plus, minus, search, folder, info, warning, trash, drag handle.
- State is carried by colour and shape: selected track gets a check plus `accent`; playing gets a
  2 px amber bar, not only amber text.
- No icon is the only label for a destructive action. “Remove” and “Clear” have text.
- Window controls are line icons, not macOS traffic lights and not Windows glyphs.
- The mark is not an icon in the toolbar; it is identity. Do not use it as the play button.

## 7. Voice and language

**Precise, calm, warm, technical.** The voice of a good instrument: it states what happened and
what to do, without congratulating or apologising.

Principles:

1. Say the thing. “Can't play this file.” not “Oops! Something went wrong.”
2. One sentence of cause, one action. Details are available, not forced.
3. No exclamation marks, no emoji in UI, no “awesome”, “magic”, “effortless”.
4. Use the user's nouns: file, subtitle, audio track, playlist, chapter.
5. Do not anthropomorphise the app. It does not “want” or “think”.
6. Technical terms are allowed when they are the honest term: codec, hardware decoding, frame
   rate. Explain consequence, not implementation.

Examples:

| Context | Copy |
| --- | --- |
| Empty | “Open a file, or drop one here.” |
| Loading | “Opening …” |
| Slow load | “Still opening. The file may be slow or damaged.” |
| Decode error | “Playback stopped because the file could not be decoded.” |
| Missing file | “That file is no longer there.” |
| Unsupported | “This file uses a format Cerium can't decode.” |
| Hwdec fallback | “Hardware decoding is unavailable for this file. Using software decoding.” |
| Restart | “This change takes effect when Cerium restarts.” |
| Destructive | “Clear recent files? This can't be undone.” |
| Success | “Subtitles: English (external)” — a toast, not a modal |

Do not use: “Enjoy your movie!”, “Ready to play?”, “No media loaded”, “Error 0x…”, “Something
went wrong”, “Please wait…”, “Are you sure?” without naming the action.

## 8. Usage guidelines

### Do

- Use the mark at 20 px or larger in the UI; 16 px only for the app icon.
- Keep the amber tick; it is the recognition element at small sizes, on every theme.
- Give the lockup room: mark height as clear space around it.
- Use the dark lockup on Cerium Black or Charcoal; the light lockup on Light Paper.
- Let the video be the largest colour field. Brand elements are small and quiet.
- Use the wordmark in About, the empty state, and documentation headers only.

### Do not

- Recolour the mark, rotate it, add a gradient, bevel, glow, or drop shadow.
- Put the mark inside a play triangle, a circle with a triangle, or a film strip.
- Stretch or condense the wordmark; it is outlined for a reason.
- Set “Cerium” in another typeface, all caps, or with a different tracking.
- Use amber as a large background or as body text on light paper.
- Animate the mark on launch. The app opens; it does not perform.
- Use the mark as a loading spinner.
- Add a tagline lockup (“Cerium — Play everything”) in the product UI.

### Co-branding

If Cerium is packaged with a distribution or a desktop environment, the Cerium mark may sit next
to the host mark with equal height and a 24 px gap. The host mark may not be placed inside the
Cerium icon. No “powered by” lockup without approval.

## 9. Assets

| File | Purpose |
| --- | --- |
| `cerium-mark.svg` | Default mark, transparent |
| `cerium-mark-mono.svg` | One-colour mark |
| `cerium-mark-on-light.svg` | Mark for light surfaces |
| `cerium-app-icon.svg` | Scalable app icon |
| `cerium-app-icon-{16,24,32,48,64,128,256,512}.png` | Launcher, package, docs |
| `cerium-lockup-dark.svg` | Horizontal lockup, transparent |
| `cerium-lockup-light.svg` | Horizontal lockup for light |
| `cerium-lockup-dark-800.svg` | Lockup with dark background |
| `cerium-lockup-light-800.svg` | Lockup with light background |
| `cerium-lockup-400.png`, `cerium-lockup-800.png` | Rendered previews |

Every icon size was rendered and inspected at 16, 32 and 256 px. The 16 px icon keeps the C
readable; the tick becomes a small amber mark. If a future platform requires a different corner
radius or a monochrome status icon, derive it from the SVG, do not redraw it by hand.

## 10. Open legal and brand questions

- **Name clearance:** search trademarks in the software/player class in the relevant
  jurisdictions before public release. “Cerium” is a common word and an element name; a software
  trademark may still be available, but this needs a real search, not an assumption.
- **Domain and package names:** do not register or publish until clearance. The Arch package name
  `cerium` must be checked against the AUR and official repositories.
- **Licence of the brand assets:** propose CC BY-ND 4.0 for the mark and lockups. The application
  code is GPL-3.0-or-later; the fonts remain under the OFL, and their licence files must ship with
  the package.
- **Trademark notice:** “Cerium” as a product name is not a claim on the element or on other
  software with the same name. A short notice belongs in About and the README once clearance is
  done.

## 11. Why this identity is not generic

- The mark is a letterform with a functional opening and a state-coloured tick, not a play button
  in a rounded square.
- The palette is warm charcoal and paper, not the blue-grey/neon of media apps.
- The typography mixes a contemporary grotesque with a technical mono, matching the product's
  two sides: film and engine.
- Amber is used for state, not decoration, so the interface has a colour logic rather than an
  accent colour applied everywhere.
- The voice is quiet and precise, which is the opposite of the “enjoy your movie” player tone.
