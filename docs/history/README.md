# The history of Cairn

How Cairn got to where it is, told three ways, and published on the website at <https://cairnlang.ing/history/> with a search over everything about the language.

| File | What it is | For |
|---|---|---|
| [expert.md](expert.md) | Every decision in order: what was chosen, what was rejected, what it cost, with links to each record, spec chapter and phase note | Experienced developers and coding agents |
| [newbie.md](newbie.md) | The same history in plain words, every term explained the first time it appears, with small examples | New developers |
| [story.json](story.json) | The same history as a storybook: chapters of panels, drawn by the site's build | Anyone |
| `journal.md` | A running journal of the work as it happens: what was tried, what failed, what changed the plan. Published as it stands at `/history/journal/`. The histories are written from it and from the records | Whoever writes the next entry |

## The rule

**Nothing here is invented.** Every claim comes from a decision record, the spec, a phase note, `docs/errors.md`, a commit or a merged pull request. Where the record says little, the history says so (the expert history has a section for it: "What the record doesn't say"). The words in the story's speech boxes are the records' own, shortened; nobody wrote down what was said aloud, so nothing is put in anyone's mouth.

The build holds the pages to this where it can:

- a link in `expert.md` or `newbie.md` to a file or a heading that doesn't exist stops the build;
- a story panel has to name its sources, and a decision, file, heading or commit that doesn't exist stops the build.

## Always current

The pages are made from these files, the decision records, the spec and the rest of the repository every time the site is built, and the site is built on every merge into `main`. Nothing on them is copied by hand, and the History page says which change and release it was built from. Three checks, in `scripts/check.sh` and in CI, keep the sources themselves from falling behind:

| Check | Fails when |
|---|---|
| `python3 scripts/history_site.py --check` | a decision record isn't in all three histories (a `### NNNN: ...` section in `expert.md`, "decision N" in `newbie.md`, a panel in `story.json` whose sources name it), a link or a panel's source doesn't exist, or a journal heading has no date |
| `python3 scripts/check-journal.py` | commits since `main` touch `crates/`, `spec/` or `docs/decisions/` and `journal.md` has no new lines |
| `node scripts/test-history.mjs target/site` | the built search index is missing a decision record or the journal's newest entry, or the page doesn't say what it was built from |

## The journal

Written as the work happens, newest last, one entry for each piece of work:

```markdown
## 2026-12-03: what happened, in a few words

- **Attempt.** What was being tried.
- **What happened.** What worked and what didn't, with numbers where there are any.
- **Decided.** What was chosen, and what was set aside.
```

The heading starts with the date (`## 2026-12-02 and 03: ...` is fine for work across two days). The build puts every entry on `/history/journal/`, in the search, and in the History page's "Latest" list; no one has to copy it anywhere.

A commit with nothing worth an entry (a typo, a rename, a dependency bump) says so with a line in its message, and the check doesn't count it:

```
no-journal: only renames a private function
```

## Adding a decision

When a decision record is accepted or a milestone lands (the build fails until a new record is in all three):

1. **`expert.md`**: add the decision under its phase (Chosen, Rejected, Why, what it cost or left open, links), a row in the timeline if a date matters, and a row in the index of decisions at the end. Update "Where it stands".
2. **`newbie.md`**: add it to the day it belongs to in plain words. A term that hasn't appeared before is explained where it first appears and added to the list of words at the end.
3. **`story.json`**: add a panel to the chapter it belongs to, or a chapter. The three have to agree with each other and with the records.

A panel is:

```json
{
  "id": "d0035-short-name",
  "title": "A few words",
  "scene": "fork",
  "caption": "One or two sentences of narration. `code` and links work.",
  "options": [{"label": "Rejected option"}, {"label": "What was chosen", "chosen": true}],
  "says": [{"who": "record", "text": "The record's own words, shortened."}],
  "sources": ["decision:0035", "commit:abc1234", "pr:30", "release:v0.0.34", "doc:docs/phase-4.md#status"]
}
```

`id` is the panel's address on the page (`/history/story/#d0035-short-name`), so it never changes once published. `scene` picks the drawing, and each scene reads its own fields:

| Scene | Shows | Fields |
|---|---|---|
| `fork` | A fork in the trail with a signpost for each option weighed | `options`: `label`, and `chosen` on the one taken |
| `code` | Code on a sheet, with a stamp | `lines` (at most 9, 48 characters each), `file`, `stamp`, `kind` (`ok`, `bad` or `warn`) |
| `ledger` | A written list of pairs | `rows`: `[name, value]`, at most 7; `file` |
| `review` | The independent reviewer and what was found | `found`: at most 5 short findings |
| `swarm` | The fuzzer's crowd of programs | `left`, `right` (two short labels), `breaks` |
| `pipeline` | Steps joined by arrows | `stages`, `lit` (how many exist so far), `note` |
| `gate` | A locked gate and what opens it | `label`, `rules` (at most 3) |
| `screens` | Editor windows, run or not | `screens`: `label`, `ok` |
| `bars` | Measurements side by side | `bars`: `label`, `value`, `says`, `strong`; `file` |
| `banner` | Words held up between two poles | `lines` (at most 3) |
| `map` | The trail of phases | `phases`: `n`, `state` (`done`, `now`, `later`), `label` |
| `stone` | A cairn with one more stone | `count`, `label`, `sub` |

A new kind of drawing is a function in `scripts/history_site.py` (`scene_...`, added to `SCENES`), with its description for readers who can't see it in `describe`. Drawings use classes only: the pages' Content-Security-Policy refuses `style` attributes.

## Seeing it

```bash
python3 scripts/history_site.py target/history-only
```

writes the History pages alone (a few seconds, no compiler needed). `scripts/build-site.py` builds them with the rest of the site, and `node scripts/test-history.mjs target/site` tests the search and the pages.

## The search

The search index (`history/search-index.json` on the site) is made by `scripts/history_site.py` from the decision records, the spec, `docs/errors.md`, the examples, the test corpus, the phase notes, the roadmap, the journal when there is one, these histories and the guides. Nothing has to be done to keep it current: a new record, error code or corpus program is in the index the next time the site is built. An error code's example is the program in `tests/corpus/errors/` named after it.

The search itself is `site/history/search.mjs`. It runs in the visitor's browser, sends nothing anywhere, and never reads the query or the index as HTML or as a pattern; `scripts/test-history.mjs` holds it to that.
