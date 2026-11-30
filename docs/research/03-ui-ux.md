# Research 3  -  UI/UX direction

## Principle

The player must not look like mpv's default OSC. During playback the UI stays out of the way: video is the subject, controls fade out. Mouse movement or keyboard input brings them back.

## Proposed layout

```
┌────────────────────────────────────────────┐
│  ≡   film.mkv              CC  1.0×   ⋮   │  header (30 px)
│                                            │
│             [ video / mpv ]                │  video region (expands)
│                                            │
│                                            │
│  [play] ────●─────────  01:23 / 02:10      │  progress
│  [vol] ───●───   [full]  playlist  ⋯      │  control bar
└────────────────────────────────────────────┘
```

- **Header:** file name, subtitles/audio track menus, playback speed, overflow menu.
- **Video region:** fills the available space, preserves aspect ratio; clicking toggles play/pause.
- **Bottom bar:** draggable progress with time preview, volume, fullscreen, playlist.

## Behaviour

| Action | Result |
| --- | --- |
| Space / click on video | play / pause |
| Left / right arrow | seek by mpv's configured step |
| Up / down arrow | change volume |
| F | toggle fullscreen |
| M | mute |
| Q / Esc | close or exit fullscreen |
| Mouse move over video | show controls again, fade after ~2 s |
| Drag and drop a file | load and play |

## Direction (verified via ui-ux-pro-max)

The first search with "media player" misrouted to a marketing Hero/Testimonials pattern with Neumorphism; it was discarded. A retry with "video player dark cinematic" returned a verified match:

- **Style:** Minimalism & Swiss Style  -  clean, functional, white space, high contrast, grid-based, no decoration.
- **Mode:** dark supported; suited to professional tools and cinematic players.
- **Colours (adapted to `egui::Color32`):** background `#000000`, card `#0C0C0D`, foreground `#F8FAFC`, muted `#94A3B8`, border `#312E81`, single accent `#E11D48`, focus ring `#FFFFFF`.
- **Typography:** Inter (or equivalent system sans) weights 300–700; tabular figures for the time readout.
- **Motion:** 200–250 ms hover, smooth transitions, sharp shadows only if needed, clear hierarchy.
- **Anti-patterns:** static layout, slow player, decorative shadows/gradients, Neumorphism.

The Hero/Testimonials pattern belongs to marketing pages and is irrelevant to a player; only style, colour and typography are adapted.

## Design tokens

- **Colour:** as above; accent only for position, hover and active states.
- **Spacing:** fixed scale 4/8/12/16 px.
- **Shape:** gentle corner radius, no heavy shadows.
- **Motion:** short fade/slide under 250 ms, cancellable by input, honour reduced-motion.

## Accessibility

- Every button reachable by keyboard with a clear label; no icon-only control without a label.
- Keep a visible white focus ring.
- Minimum touch target 44×44 px and 8 px+ spacing.
- Colour is not the only carrier of meaning (e.g. mute also has an icon).
- WCAG 2.2: dragging must not be the only way to seek; arrow keys and simple click also work.
- Reduced motion: remove non-essential animation.

## Icons

Use SVG/vector icons (e.g. Lucide-style paths), not emoji. No decorative glyphs.

## Language

English, LTR. No RTL shaping or Persian font dependency in the product.
