# Cairn brand — v1 (final)

Locked 28 Nov 2026. Change the mark only by bumping to v2 and keeping v1 in history.

## The mark

A trail cairn of flat slate slabs. The top stone wears a haircut: a long swept fringe in front, short feathered spikes at the back, in sand with quartz highlights. Only the outline of the hair is used, never a face.

A cairn marks the path; Cairn the language helps developers and agents find theirs.

## Files

| File | Use |
|---|---|
| `cairn-mark.svg` | Default colour mark, light backgrounds |
| `cairn-mark-dark.svg` | Colour mark with lighter stones, dark backgrounds |
| `cairn-mark-mono.svg` | One-colour silhouette in `currentColor`: terminal banners, stickers, print |
| `cairn-lockup.svg` | Mark + outlined wordmark, light backgrounds (README header, site nav) |
| `cairn-lockup-dark.svg` | Mark + outlined wordmark, dark backgrounds |
| `cairn-wordmark.svg` | Outlined wordmark alone in `currentColor` |
| `cairn-icon.svg` | Square crop of the colour mark for app icons and avatars |
| `png/cairn-icon-{16,32,48,64,180,192,512,1024}.png` | Transparent PNGs (180 = Apple touch icon, 192/512 = web app manifest) |
| `png/cairn-icon-dark-512.png`, `png/cairn-icon-mono-512.png` | Dark and one-colour PNGs |
| `favicon.ico` | 16, 32 and 48 px |
| `logo-sheet.html` | Visual reference for every variant |

## Colours

| Name | Hex | Role |
|---|---|---|
| Base slab | `#2f3946` | Bottom stone, wordmark on light |
| Slab 2 | `#3b4656` | |
| Middle slab | `#465263` | |
| Slab 4 | `#525f71` | |
| Top stone | `#5d6b7e` | The head |
| Sand | `#d8b46a` | Hair, the one accent |
| Quartz | `#f3e2b8` | Hair highlights |

## Wordmark

Lowercase `cairn`, Bricolage Grotesque ExtraBold (800), letter-spacing −0.035em, slate `#2f3946` on light or `#e9e6e0` on dark. The font is under the SIL Open Font License, so it can be used in a logo. The wordmark is converted to outlines (instance: wght 800, opsz 96, wdth 100), so the files below need no font installed.

## Rules

- Use `cairn-mark.svg` on light backgrounds and `cairn-mark-dark.svg` on dark ones. The colour mark's base slab disappears on dark grounds.
- Keep clear space around the mark of at least the height of the top stone.
- Don't recolour the hair anything but sand (or the single colour in mono), rotate the mark, add a face, or separate the hair from the stack.
- At 16 px, use the PNG or `favicon.ico`, not a scaled-down lockup.
