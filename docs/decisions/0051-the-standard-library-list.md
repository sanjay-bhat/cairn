# 0051: The v0.1 standard library's list is accepted

- Status: accepted (v0)
- Date: 2026-12-06

## Context

Decision 0041 said how the v0.1 standard library's list is set: an application built in Cairn first, then what it reaches for written down, with what the model benchmark's failed answers reached for and the members already accepted onto the roadmap, then the whole reviewed as one surface and accepted in a record of its own. Milestone 3 of Phase 4 did each step:

- **The application**: the plain film recommender, in `apps/films/`, gives the same five films as a run of the Rust version on every one of 601 films compared (every eighth of the 4,803). On two of them the Rust version's own answers change from run to run, as it walks hash sets, so its tests hold it to the other 599.
- **The list**: `docs/stdlib.md`, every member with its signature, whether it is a question or a promise, and its status; the namespaces under `Std`; and `Std.Crypto`'s names.
- **The tests**: `crates/cairn-compiler/tests/stdlib.rs` reads the code generator and the loader and fails on a panic the compiler's table doesn't list; calls every member at its edges and fails on a panic the table doesn't allow; and fails when the page and the checker's table disagree on a member or its kind, or when the recommender calls a member the page doesn't list.

## Decision

Accepted by the maintainer: **`docs/stdlib.md` is the v0.1 standard library's list.**

From here a member is added, removed or renamed by changing the page in a record, and the tests make the compiler follow.

### Shapes this list settles

Decision 0041 left four to the list:

- **`CopyFrom` given a longer buffer copies what fits and returns how many elements that was.** A harmless answer, so not a question after all.
- **`Chunk` with a size below 1 counts it as 1.** Every element is kept and nothing panics.
- **Arithmetic that asks (`Math.CheckedAdd`)** isn't on the list. Whole-number arithmetic stays a promise; a program that must not panic on overflow checks before.
- **`Math.Log` and `Math.Exp`** are on it: the recommender needs both (TF-IDF and its scoring by year).

### And three decisions 0041 and 0042 asked for, made while building

- `ElementAt(i)` gets a fix to `Get(i)`, not to `[i]`: a fix that turns a call into brackets would need the whole call, where the check sees only the name, and `Get` is the safe one of the two.
- There is no `Std.Collections`. A `using` of a name under `Std` isn't checked until milestone 6 brings the namespaces; from then, one not on the list is an error.
- Decision 0036's question, whether hashing may be called from a function that isn't `async`, is answered by decision 0047: hashing is a host call, and every host call that may wait is `async`.

## Why

- **The application kept the list honest.** It needed `Math.Log` and `Math.Exp`, which no list drawn up in advance had, and it needed none of a dozen members a list of nice things would have had.
- **Tests, not a promise.** A rule about what panics is only as good as the check that it is kept; two of the four changes decision 0041 asked for would have been easy to lose again without one.

## Consequences

- The model benchmark's primer gains decision 0041's rule in a paragraph (decision 0041's consequence), with the next benchmark run.
- A new member's pull request changes `docs/stdlib.md`, the checker's table and, if it can panic, `PANICS`, or the tests fail.

## Open

- Whether the film recommender stays the application (decision 0033): confirmed or replaced before Phase 4 ends.
- Lists in order element by element (decision 0050), `SortDescending`, and a `Take`: candidates for the list, each needing a record.
