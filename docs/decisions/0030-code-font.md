# 0030: The code font is JetBrains Mono

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Cairn's website, playground, benchmarks and roadmap all show code, and they used IBM Plex Mono for it. The maintainer asked for JetBrains Mono, the font of IntelliJ, as Cairn's default: it is made for people who read code all day. Before adopting it, its licence was checked, with the option of commissioning a look-alike if it turned out to be restricted.

## Decision

**Code on everything Cairn publishes is set in JetBrains Mono.** That is the home page, the playground's editor and output, the benchmarks page and the roadmap, with the system's monospace font as the fallback.

**No look-alike is needed.** JetBrains Mono is open source under the SIL Open Font License 1.1 (read from `OFL.txt` in <https://github.com/JetBrains/JetBrainsMono> on 2026-12-01). The licence allows using it, embedding it in a website, bundling it and modifying it, free of charge, commercially or not. What it forbids is selling the font on its own. It isn't patented.

**Ligatures are off.** JetBrains Mono can draw `=>`, `!=` and `>=` as single shapes. On Cairn's pages code shows the characters that were typed, so that what a reader copies, and what a learner types, is what they saw.

**Body text and headings are unchanged** (IBM Plex Sans and Bricolage Grotesque).

**Editors are left alone.** The editor packages don't set a font: which font someone codes in is theirs to choose.

## Why

- A font drawn for long hours of reading code (a tall x-height, letters that can't be mistaken for each other: `0` and `O`, `1`, `l` and `I`) suits pages that are mostly code.
- An open licence means the font can be served from Cairn's own site later, with no dependence on a font service.

## Consequences

- "JetBrains" is a trademark of JetBrains s.r.o. Cairn uses the font and credits it; it doesn't suggest JetBrains endorses Cairn.
- The pages load the font from Google Fonts, as they did the one before. Serving it from `cairnlang.ing` instead would mean shipping the font files and the licence text with the site.
- The social preview image (`site/og.png`) was drawn with the old font and stays so until it is drawn again.

## Open

- **Serving the font ourselves**, so the site makes no request to a third party.
- **Whether to offer ligatures** as a choice in the playground.
