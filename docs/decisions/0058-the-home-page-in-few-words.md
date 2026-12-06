# 0058: The home page in few words, with a budget CI checks

- Status: accepted (v0)
- Date: 2026-12-06

## Context

The maintainer: the website is "waaay too verbose, like it's a task trying to go through it"; the interface and its animations are to be kept, the text cut. An independent agent measured the live home page (v0.0.48) and studied twenty well-designed sites, technical and not (`docs/site-redesign.md`).

- **The page** showed about 1,370 words at once, over 10.9 screens on a 1440×900 laptop and 18.7 on a phone, with about 700 more behind clicks. Section introductions ran 43 to 96 words; the sites studied use 5 to 25.
- **The landscape was below the fold.** The hero's text was so long that a first-time visitor saw none of the stones, the stone game or the time-of-day sky without scrolling.
- **The sites studied** share six habits: few words, numbers in place of paragraphs, a demo beside every claim, headings that are the message, details behind a click, and play in place of prose.

## Decision

The maintainer chose the proposal, "Trailhead to summit", and its three bolder ideas, and left the habits to apply where they fit.

- **The landscape is the first screen**: the line, one subtitle, a status sign saying what runs today (decision 0032 wants it said beside the line), a button to run code, and the install command. The runner moves to the first section. At 1440×900 the cairn, its stone game and the time of day show without scrolling.
- **Seven sections, one idea each**: a heading, at most one line, and the demo. Detail goes behind a click: the long "what runs today" list, the Two Sum table, a phase's milestones, each "why not just use" answer. Why Cairn and the agents section become one, "Built for AI", with the agents' demo as a tab. The editors are one row of names.
- **The bolder ideas, built**: Camp 4 draws the roadmap as camps along a ridge of the visitor's own landscape, with a flag where it's at; the pebbles turn claims into stones a tap turns over to their proof; the summit register, at the foot of the trail, says what the visitor did on the way up (stones stacked, the compiler broken and fixed, programs run), read from this browser, nothing sent.
- **Kept exactly**, by the maintainer's word: the landscape and its cairn, the trail down the page, the stone game and the time of day. Camp 4 and the pebbles draw with the landscape program's own functions and change neither it nor `art.js`.
- **A budget, checked**: `scripts/check-words.py` counts the built page's visible words and fails `scripts/check.sh` and CI when the hero holds more than 45, a section more than 40, the register more than 40, the footer more than 30, or the page more than 350. Code, drawings, tabs, buttons, tables, closed panels and a demo's own chrome aren't counted. The first build after the redesign counts 312.

The badge at the top counted only milestones marked "Done", so it said "Phase 4 · 0 of 8" while three were built and reviewed; it now counts both.

## Why

- **The visitor's time.** The page is read by people deciding whether to look further; every paragraph made the landscape, the best argument the page has for the care behind the language, harder to reach.
- **A budget, as for sizes.** Decision 0007 holds the compiler's output to a size CI checks, because sizes creep one reasonable addition at a time. Words creep the same way.
- **Nothing is lost.** What was cut is behind a click, on the roadmap, in the History or in the guide.

## Consequences

- `site/index.html`, `scripts/build-site.py` (the status sign, the number strip, the pebbles, the milestone count) and `scripts/check-words.py`, run by `scripts/check.sh` and CI.
- A section added to the page takes an old one's place, or its words: the trail draws a cairn for each.
- The other pages (the benchmarks, the History hub, the roadmap) have the agent's recommendations in `docs/site-redesign.md`, not yet applied.

## Open

- Budgets for the other pages.
- The primer and `llms.txt` (decision 0057) give agents the detail the page now leaves out.
