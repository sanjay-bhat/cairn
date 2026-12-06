# 0052: Ten research proposals validated, four adopted

- Status: accepted (v0)
- Date: 2026-12-06

## Context

Decision 0045 kept both feature researches whole in `docs/research/` and owed every proposal a verdict before Phase 4 ends: its sources opened and read, the proposal weighed, and the verdict written in a record. This is the first batch: the ten proposals milestone 3 and the second round of design touch. The sources were read on 6 December 2026.

## Verdicts

| Row | Proposal | What the sources say | Verdict |
|---|---|---|---|
| B-S1 | Power asserts: a failed `Assert.True(a <= b)` prints each sub-expression's value | Holds. Kotlin's Power-assert is an official compiler plugin; its page calls it Experimental | **Adopted** by the maintainer, for milestone 4: the test runner prints the values, which already print as the code that makes them (decision 0015) |
| B-S2 | `dbg(expr)`, which `cairn publish` refuses | Partly. Gleam's `echo` (1.9, March 2025) prints the value with its file and line and returns it; at publishing, the build tool warns about one left in. The report said it refuses | **Adopted** by the maintainer, for Phase 8 with `cairn publish`. Whether publishing warns or refuses is settled then |
| B-S3 | C#'s `is not` binding after an early exit | Holds in part. `not` patterns are C# 9. The scoping after an early `return` wasn't on the page read | **Adopted** by the maintainer: a decision record before milestone 5, built with milestone 4 |
| B-S4 | List patterns, `[first, ..rest]` | Holds. List patterns are C# 11, with `..` for the rest | **Adopted** with B-S3, in the same record |
| B-S5 | Other languages' library names as certain fixes | The evidence cited doesn't hold up as given: neither paper's abstract states the figures quoted (41% of non-compiling Rust samples; missing symbols leading), and the papers' text couldn't be read here. Cairn's own benchmark is the better evidence: its failed answers reached for other languages' names (decision 0033) | **Adopted in part**, already: milestone 3 added `Insert`, `TryGetValue` and `ElementAt` to the fixes for other languages' names. Marking each fix certain is milestone 4's `cairn fix` (decision 0045's list) |
| B-M12 | A `decimal` type | No source; the report's own judgement | **Adopted** by the maintainer: decided before the typed payments client that follows Phase 4, not built now |
| B-M13 | JSON decoding with paths in its errors | No source needed | **Adopted, by decision 0049**: a value crossing from JavaScript is checked as it is copied, and a wrong one names its path. `Std.Json` (Phase 6) uses the same checking |
| B-M16 | Cairn records as real JavaScript objects (custom descriptors) | Holds in part. The proposal does give Wasm GC structs JavaScript prototypes, and is at phase 3. No origin trial was found | **Declined for v0.1**: decision 0049 chose plain objects copied. Revisited when browsers ship it |
| B-L4 | Component Model and WASI 0.3 output | Holds. WASI 0.3.0 was released on 11 June 2026, and Wasmtime 46 runs it by default; MoonBit documents component support | **Adopted, by decision 0046**, for after v0.1 |
| B-N5 | Not: JSPI or shared threads without fallbacks | Half out of date. JSPI is now at phase 5 of the WebAssembly proposals, standardised, and Firefox and WebKit have turned it on (decision 0046). Shared-everything threads are at phase 1 | **Declined for JSPI**: decision 0047 chose it with no fallback, and CI per host is the guard. **Kept for threads**: workers copy, as chapter 4 says |

## Why

- **Read, then weigh.** Two of the ten cited evidence that couldn't be confirmed (B-S5's papers) or was out of date (B-N5's JSPI). Both still had a sound core, which is why the verdicts say what holds rather than declining whole.
- **The maintainer chose the work**; the verdicts that change nothing were findings.

## Consequences

- `docs/research/README.md` gives each of the ten its verdict and this record.
- Milestone 4 gains power asserts, and a record for `is not` binding and list patterns comes before milestone 5.
- Phase 8 gains `dbg`; the work after Phase 4 gains a decision on `decimal` before the payments client.
