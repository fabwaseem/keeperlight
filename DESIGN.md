# Keeperlight design

A light table in a dark room. The photographer sits in dim light with 3,000 frames to get through.
The picture is the only thing allowed to be bright, colourful or large.

The direction was pinned by the product brief, so no alternatives were explored. This file is the authority for every screen.

## Rules that matter most

1. **No tint near a photo.** Every grey has zero chroma. A warm or cool interface changes how skin looks.
2. **Amber means "yours".** The safelight accent marks a pick, the primary action and an active tool. Nothing else.
3. **The interface leaves.** After two culling keys, bars and panels fade out. Moving the mouse brings them back. Layout never shifts.
4. **Marks are drawn, not badged.** Pick is a grease-pencil ring, reject a grease-pencil cross, so they differ by shape as well as colour.
5. **Nothing lies on a photo.** Name, marks and tools sit in a 32 px tray below it, compared frames have a 24 px caption line each.
   The only things drawn over pixels are peaking and clipping, on request.

## Colour

| Token | Dark room | Light table | Use |
|---|---|---|---|
| `--stage` | `#161616` | `#cacaca` | Behind photos |
| `--chrome` | `#1f1f1f` | `#ececec` | Bars and panels |
| `--raised` | `#2b2b2b` | `#fafafa` | Menus, inputs, dialogs |
| `--line` | `#383838` | `#c2c2c2` | Dividers |
| `--text` | `#e8e8e8` | `#1a1a1a` | Text |
| `--dim` | `#a6a6a6` | `#535353` | Secondary text, 4.5:1 or better |
| `--amber` | `#ff9b2f` | `#f08a18` | Fills, always with dark text |
| `--amber-text` | `#ffab52` | `#8a4a00` | Amber as text |
| `--red` | `#ff7566` | `#b3261a` | Reject, errors |

Film stays black in both themes: `#0b0b0b` base with amber edge print. The five label colours are fixed in both themes and always carry a name in text or tooltip.

## Type

One family, **Archivo** (variable, SIL OFL 1.1), used across its width axis.

- Interface: 13 px, width 100, weight 450. Headings 15 px, the start screen 28 px, weight 600.
- Edge print, frame numbers and camera data: width 75, tabular figures, weight 500. It echoes the lettering along the edge of film.
- No all-caps labels, no monospace.

## Space, shape, motion

- Radii, control heights and type sizes are tokens in `src/styles/tokens.css`.
- 4 px grid. Bars 36 and 34 px, controls 28 px, dialogs 20 px padding.
- Radius 3 px on controls, 6 px on menus and dialogs, 0 on photos and film.
- One shadow, used only by things that float.
- 140 ms for menus, 200 ms for the interface fade. Culling keys never animate anything. `prefers-reduced-motion` removes all of it.

## Signature

The filmstrip: black film with sprocket holes and amber frame numbers, lying on the table in both themes, with wax marks drawn over the frames.

## Shortlist

The day lies on the table as cut strips of negatives, one strip per moment, time above it, reason and "1 of 8" in the edge print below the
picture. Three rules keep it honest:

- A proposal carries no mark. Only the photographer's own pick gets the amber ring, so nobody mistakes one for the other.
- The reason is a word that can be checked by eye. No scores. Doubt gets a question mark: "Eyes closed?".
- Breaks are part of the picture: a pause is a dashed line with its length, missing file numbers a red line that asks about the card.

The film below shows every frame of the current moment, what was left out dimmed. The bar above holds one number and one amber button.

## Components

- Selection is a 2 px `--text` frame around the photo; the current frame is solid, others are thinner.
- Stars, colours and small buttons are at least 24 px wide, so a mouse or pen hits them.
- Primary button: amber fill, one per view. Everything else is a quiet button.
- Sharpness is a hint. It is a small tick with "Sharpest of the burst", never a score that looks like a verdict.
- Filters are hollow until they are on. Solid stars and swatches always mean "mark this photo".
- Buttons that mark a photo show their key. The mouse is how people start, the keys are how they stay.
- States: hover lightens, pressed darkens, disabled fades to 45%, waiting runs an amber line along the bottom edge, focus is a 2 px
  amber ring. A mouse click never leaves a ring behind.
- Errors stand next to the button they block.
- Messages show one at a time in the tray, or in the title row of an open dialog. Never on a photo, the film or its marks.
- Long file names lose their middle, never their end.
- Empty screens say what to do next and offer the action.
