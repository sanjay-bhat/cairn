# A shorter website: research and a proposal

Asked for by the maintainer on 6 December 2026: the site reads like a chore, while its UI and animations are worth keeping. An independent agent studied twenty well-designed sites, technical and not, measured the live site (v0.0.48), and proposed what follows. Nothing here has been built yet; it is a proposal for the maintainer to choose from.

**Kept exactly, by the maintainer's word:** the landscape with its cairn of stones (`site/art.js`, `site/art/landscape.crn`), the trail (the yellow line down the left that fills as you scroll), the stone-stacking game, and the sky chosen by the time of day.

## Summary

- **The problem.** The home page shows about **1,370 words** of prose at once, plus about 250 lines of code: **10.9 screens** on a 1440×900 laptop, **18.7** on a phone. About 700 more words sit behind clicks. Section intros run 43 to 96 words; the best sites studied use 5 to 25.
- **The worst side effect.** The hero's text pushes the art off the first screen. At 1440×900 the hero is 1,527 px tall; the cairn sits at about 1,460 px and the stone buttons at about 1,540 px. A first-time visitor sees none of the four protected pieces without scrolling. On a phone the landscape starts 2.3 screens down.
- **The fix.** Make the landscape the hero: headline, one line, a status sign, two buttons. Move the "run a program" panel down to the first section. Cut each section to one heading, one line and its demo: about **280 visible words in about 6 screens**, with the four protected pieces unchanged and on the first screen.

## 1. Diagnosis

| Section | Visible prose words | Code lines shown | Height (screens at 1440×900) | Does a first-timer need it? |
|---|---|---|---|---|
| Hero (`#try`) | 252 | 28 | 1.7 | Yes: the line, what it is, run it, install |
| Two Sum | 182 | 110 (3 programs) | 1.6 | Partly: one comparison is enough |
| Errors (`#break-it`) | 133 | 28 | 1.2 | Yes: the best demo on the page |
| Why Cairn | 114 (+137 in tabs) | 59 | 1.1 | Yes: the AI pitch |
| Editors | 173 | recording | 1.9 | One line is enough |
| Agents | 116 | 21 + output | 1.2 | Partly: fits inside Why Cairn |
| Progress | 260 | 0 | 1.1 | One line of status |
| Compare ("Why not just use…") | 99 | 0 | 0.6 | Optional |
| Footer | 45 | — | 0.3 | Links |
| **Total** | **~1,370 visible, ~700 behind clicks** | **~250** | **10.9 (18.7 on a phone)** | |

The page also has 57 visible buttons and 9 links in the top navigation.

**The five worst offenders**

1. **The hero's text.** A 54-word paragraph under the headline, then a 79-word "Runs today… Still to come in Phase 4…" block: a comma list of about 20 items, with backticks showing as raw text. 133 words before the first button, and the reason the landscape, the game and the time-of-day button fall below the first screen. The block is also out of date: it lists modules across files as still to come.
2. **The milestone boxes in "Where it's at".** 188 words of internal status (decision numbers, file paths, raw backticks) squeezed into eight narrow boxes in a code font. The badge at the top reads "Phase 4 · 0 of 8", because it counts only statuses that start with "Done", and M1 and M2 start with "Built and reviewed".
3. **Editors.** Nearly two screens and 173 words to say "works in five editors, tested": nine cards with three lines of status each, plus two notes.
4. **The agents paragraph.** 96 words with ten tool names inline, explaining a demo that sits right below it.
5. **Two Sum.** 1.6 screens, three full programs side by side, and an "At a glance" table that repeats the buttons above it. The page then ends with a second comparison table.

**Patterns behind it.** The same fact is said several times ("Compiled when this page was built" three times; "Runs from Phase N" in four places). Jokes are added to the end of paragraphs already long, rather than replacing anything. The standard to aim for is already on the site, in the stone game: "Thirteen stones. The mountain takes it back." Seven words, a joke and a fact.

## 2. What the best sites do

| # | Site and page | Technique to borrow |
|---|---|---|
| 1 | Bun, https://bun.sh/ | Benchmarks as bar charts with a one-line note on method. Long lists behind "Show every built-in (18)". Counts as headings: "Six tools, one binary." |
| 2 | Deno, https://deno.com/ | Permissions drawn as chips with an allowed/denied key. Speed as four big multipliers. The model for showing `uses`. |
| 3 | Gleam, https://gleam.run/ | Each feature: a short heading, one claim, code. "Here to help" just shows a compiler error. Ends with a joke about its own shortness. |
| 4 | Rust, https://www.rust-lang.org/ | "Why Rust?" is three pillars of 21 to 33 words each; everything else links out. |
| 5 | Linear, https://linear.app/ | Headings of 1 to 6 words, supporting lines of 12 to 21. Visuals labelled "Fig 0.1 / 0.2 / 0.3": a scannable spine. |
| 6 | Raycast, https://www.raycast.com/ | 3-to-5-word headings ending in a full stop, each with one line of 5 to 13 words. A recurring visual theme. |
| 7 | Tailwind CSS, https://tailwindcss.com/ | Code next to its result in the hero. Each feature a 10-to-25-word caption under a demo. |
| 8 | Stripe, https://stripe.com/ | A section with no prose: four big numbers with small labels. |
| 9 | Zed, https://zed.dev/ | A 5-word headline and "The world's fastest IDE. Open source." About 150 words of copy; screenshots carry the page. |
| 10 | Resend, https://resend.com/ | Full detail in an agent-readable file (`/llms.txt`), so the page for people can stay short. |
| 11 | Apple AirPods Pro, https://www.apple.com/airpods-pro/ | Big numbers with small labels; caveats in numbered footnotes; "Tech Specs" takes the detail off the page. |
| 12 | Rijksmuseum, https://www.rijksmuseum.nl/en | A 7-word headline and a 13-word line over one big image; about 60 to 70 words on the whole home page. |
| 13 | Teenage Engineering, https://teenage.engineering/ | 120 to 150 words in total; one-word menu labels; play tied to the calendar, a cousin of the time-of-day sky. |
| 14 | Headspace, https://www.headspace.com/ | A question with six buttons to choose from, in place of a paragraph of guidance. |
| 15 | Duolingo, https://www.duolingo.com/ | A 10-word hero, two buttons, 2-to-3-word section headings with one sentence each; the mascot carries the personality. |
| 16 | Stripe Press, https://stripe.press/ | Titles only, "[+]" expanders for more, keyboard hints. |
| 17 | Pentagram, https://www.pentagram.com/ | Image-led grids: picture, bold title, one-sentence caption. |
| 18 | The Pudding, https://pudding.cool/ | Story cards: a number, a 1-to-4-word title, one line, a picture. |
| 19 | Things, https://culturedcode.com/things/ | The home page is a trailer; "See features" sends the detail elsewhere. |
| 20 | Bruno Simon, https://bruno-simon.com/ | No words at all: one scene you explore. The scenery is the message. |

## 3. The new home page: "Trailhead to summit"

The page becomes a short walk up the trail. The landscape is the trailhead, and every section is one cairn on the trail: one idea, one heading, one line, one demo. Detail goes into closed panels, the roadmap or the history pages.

**The first screen**

```
cairn   Play  Bench  History  Roadmap  Spec                      ☾  GitHub
(Phase 4 of 8 · v0.0.48 →)
The language your model writes and your product can safely run.
C#-style syntax. Rust-style types. Permissions on every function. Compiled to WebAssembly.
RUNS TODAY  ✓ core language  ✓ modules  ○ permissions · Phase 5  ○ AI library · Phase 6   [what exactly? ▸]
[ Run it ↓ ]   [ $ curl -L …  Copy ]  (macOS · Linux · Windows · Source)
~~~~~~~~ mountains, sky by your clock ~~~~~~~~                 the cairn of stones
[+ Stack a stone] [New landscape] [#30345] [Night] [Clear] · A cairn of 5 stones · Drawn by landscape.crn
```

**Why the runner has to move.** The hero is 64 px of padding, 1,083 px of text column and a 380 px strip kept clear for the scene; the runner column alone is 554 px, so shortening the text isn't enough. A one-column hero with the headline across the full width is roughly 400 px of text: a hero of about 850 px, with the ridges, the cairn and the stone buttons inside a 900 px window. On a phone the landscape would start about 0.8 screens down instead of 2.3.

| # | Section (one trail cairn) | Heading | Words now → budget | What replaces the long text |
|---|---|---|---|---|
| 0 | Trailhead (hero) | The line, unchanged | 252 → **≤ 45** | A 12-word line; a one-line status sign with chips, the full list behind "what exactly?"; install as one command with OS tabs. The badge counts built milestones correctly. |
| 1 | Run it | "Real Cairn, running in this tab." | (was in the hero) → **≤ 20** | The runner as it is; demo blurbs ≤ 12 words; the output placeholder becomes "Press Run." |
| 2 | Break it | "Make a mistake. Go on. Get the fix." (kept) | 133 → **≤ 25** | One line: "The compiler runs in this page. Each fix is data an agent can apply." The demo unchanged. |
| 3 | Two Sum | "Two Sum: 41 lines of C#, 32 of Rust, 24 of Cairn." | 182 → **≤ 30** | The heading is the number, filled in by the build; the "At a glance" table in a closed panel. |
| 4 | Built for AI (Why Cairn and Agents merged) | "The AI parts are code, and checked." | 230 → **≤ 45** | Four tabs: model calls · tools and `uses` · evals · holes for agents. Each ≤ 25 words, with the "checks today / runs from Phase N" badges. The tool names become one chip. |
| 5 | Editors | "Works where you write." | 173 → **≤ 20** | The recording stays, with captions ≤ 12 words; the nine cards become one row of names marked ✓ ◐ ○. |
| 6 | Where it's at | "Phase 4 of 8." | 260 → **≤ 35** | A number strip (1.1 KB two-sum.wasm · start-up time · 98% right first time · error codes · decisions). Milestones show names and a status dot; full statuses in a panel or the roadmap. |
| 7 | Why not just use… | Kept | 99 → **≤ 60, one answer at a time** | Five chips; pick one and its two lines show. |
| — | Footer | — | 45 → **≤ 30** | "The Cairn compiler made every example, error message and landscape on this page." Six links. |

About **280 visible words** (from ~1,370) in about **6 screens** (from 10.9), still seven sections, so the trail still draws seven cairns.

**Where the four protected pieces sit.** The landscape and the game are in the hero, now on the first screen, with `art.js` and `landscape.crn` untouched. The time of day is untouched. The trail is untouched, and to keep it working every section stays a `section.block` directly inside `main`, `.hero` stays first, and opening a panel already redraws the trail. The "Drawn by landscape.crn" panel stays, cut from 48 words to about 18.

## 4. Three bolder ideas

1. **"Camp 4": the roadmap as a climb.** Phases 0 to 8 as camps along a ridge drawn by `landscape.crn`'s own noise: camps 0 to 3 with a small cairn, camp 4 with a flag ("you are here"), 5 to 8 hollow, phases 9 to 13 distant peaks in mist. Hover for one line. It replaces the phase cards and milestone boxes (about 260 words down to 20).
2. **Pebbles.** The AI section as a pile of small stones drawn with `art.js`'s `stonePath`, each carrying two or three words ("no null", "uses: net", "fixes as JSON", "1.1 KB"); tap one and it flips to a one-line proof and a three-line snippet.
3. **The summit register.** At the foot of the trail, what this visitor did: "You stacked 9 stones (tallest 7). You broke the compiler twice and fixed it twice. You ran 3 programs." Read from what the game already keeps in the browser; nothing is sent anywhere. One button: "Sign the register" (star on GitHub) or "Open the playground".

## 5. Rules to keep it short

1. **Word budgets, checked in CI:** hero ≤ 45 visible words; each section outside its demo ≤ 40; captions ≤ 12; the whole page ≤ 350. A step in `scripts/check.sh` counts the built page's words per `section.block`, skipping code and closed panels, as decision 0007 checks sizes.
2. **One idea per screen.** A heading that needs "and" is two sections, or half a panel.
3. **Proof beside every claim:** a demo, a number or code.
4. **Numbers over adjectives.**
5. **What changes each release goes behind a click**, filled by the build so it never goes stale.
6. **Say each fact once.**
7. **One joke per section, and it replaces a sentence.**
8. **No raw markup in prose:** no backticks, decision numbers or file paths outside code and panels.
9. **The trail has seven cairns.** A new section takes an old one's place.
10. **More than five items become chips, or "Show all (n)".**
11. **The first-screen test:** at 1440×900 the cairn, "Stack a stone" and the time-of-day button show without scrolling; check 375×812 too.
12. **The read-aloud test:** any section's text reads aloud in under ten seconds.
13. **Decision 0032 still holds:** the line never appears without what runs today, said once, in the hero's status sign.

## 6. Other pages

- **Playground** (about 60 words): already lean. Show the keyboard help as a hint when the editor has focus; add the "Break it" mistakes to its examples.
- **Security copy** (decision 0065): the home page's security section says what memory safety leaves, that most vulnerabilities aren't memory errors and `uses` is aimed at code reaching for what it shouldn't, with one figure read at its primary source and linked, inside the word budget.
- **Bench** (709 words): cut the 63-word intro to ≤ 15; a scoreboard row of the four ratios against TypeScript at the top; each benchmark keeps one line and its bars, with "Why the gap? ▸" behind a click.
- **Models bench** (1,071 words): lead with its number strip (the best thing on the site); cut "The short version" to one line; column definitions as tooltips, the method in a panel.
- **History hub** (706 words): lead with the search box; a 15-word intro; the index numbers as chips; the three ways to read as three cards.
- **Story** (about 6,300 words): long by design; add chapter thumbnails and a reading time per chapter.
- **Journal** (about 21,600 words): an archive; add a "Latest ↓" jump and fold each entry under its title.
- **Roadmap** (about 9,000 words): a reference; add a one-screen summary at the top (the "Camp 4" picture) and fold older "What changed" notes.
- **404** (20 words): "Off the trail." / "No page here. The cairns lead home." / "Back to the trailhead", with a fallen cairn or one stone to stack (check the Content-Security-Policy before loading `art.js` there).
