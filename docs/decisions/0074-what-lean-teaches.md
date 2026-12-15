# 0074: What Lean teaches Cairn: its workbench, not its logic

- Status: accepted (v0)
- Date: 2026-12-08

## Context

The maintainer asked how much of Lean is useful to Cairn. An independent research agent studied it, and its report is kept as handed back, as research report [J](../research/2026-12-08-lean.md).

Lean is a proof assistant and a functional language in one, with dependent types, tactics, reference counting with in-place updates, and the tooling AI provers are built on. The report's evidence is that a checker in the loop helps models a great deal, property tests and run-time specifications help moderately, and full proofs of ordinary code are out of reach: on VERINA the best models wrote correct code 61 to 73% of the time and proofs under 5%. One of its findings was checked against the compiler the day it came back, and held: `[Range(1, 5)]` on a record field let `Review(9, "too many stars")` build and print.

## Decision

Chosen by the project's owner: everything, as recommended. Cairn takes very little of Lean the language and a good deal of Lean the workbench.

### Phase 4

1. **A hole shows its whole goal** (J-1, milestone 6, with B-S6): the hole and `type_at` give every local in scope with its type, the declarations of the types involved one level deep, the enclosing declaration's signature, `uses` and first doc paragraph, and the language's own properties (`Count`, `Length`) in `nearby`, as decision 0031 already said, within decision 0054's budget. `type_at` gains the type expected at any position.
2. **Every `cairn` code block in the spec, the guide, the primer and `llms.txt` is checked** (J-9): a fragment gets a prelude in an HTML comment above it, `...` becomes `todo()`, and a block meant as text is tagged `text`.
3. **A ledger of what code rests on** (J-3, milestone 7): `cairn why` answers for `todo`, `panic`, `Unwrap` and `Ffi` as for capabilities; `--emit reach` gains `restsOn` for each public or `[Tool]` declaration; hover and the `interface` tool mark a declaration that reaches a hole. A release build refusing a reachable hole comes with Phase 8's lints.
4. **A weakened spec is reported, never silent** (J-4): the pull-request report lists tests and doc examples removed or changed and schema limits widened or removed (contracts from Phase 7), and `check` notes an edit that changes a failing test's own expected value.
5. **Candidate fills checked in place** (J-6, milestone 7 or Phase 5): a `fill` tool in `cairn mcp` takes a hole and up to ten candidate expressions, or tries the hole's own suggestions, and says for each whether the file checks and which named tests pass, without changing the file; a candidate with `todo`, `panic` or `Unwrap` is labelled.
6. **Outline then fill, measured** (J-7): the model benchmark gains a `holes` condition on its harder tasks, filling each hole from the hole's answer alone, once with the same model and once with the smallest open-weight model it runs.

### Later

7. **`fuzz` blocks, moved from Phase 7 to Phase 5** (J-2): values made from types, the smallest failing input printed as code, the seed kept, the counterexample returned as data by `cairn mcp`'s `test`, and a differential form documented. Contracts become one more oracle when they come.
8. **Record invariants** (J-5, Phase 6): a record can state a rule, checked whenever a value is built, through `with`, in decoding and in a model's reply, with `[Range]`, `[MaxLength]` and `[Pattern]` as sugar for it; building is a promise with a question beside it; a constant that breaks the rule is a compile error. This adopts A-M7.
9. **Contracts: checked when they run, decided when constant, never an SMT solver** (J-8), written into Phase 7's design now: no SMT solver in the compiler or the toolchain; a condition whose values are all constants is decided at compile time; contracts are part of a hole's goal, hover, `context`, `interface` and a tool's description, and oracles for `fuzz` blocks.
10. **Compile-time evaluation the way Lean learned to do it** (J-10, Phase 8 or after v0.1): a step budget with an error naming the call that ran out, one answer for a constant and the built program, nothing with `uses` and nothing from a package run at build, and doc examples made only of pure calls on constants checked by `cairn check`.

Not adopted, as the report advised: dependent types, tactics or any proof language, an SMT-backed checker, termination checking and `partial`, macros and syntax extensions, implicit coercions, Unicode notation, inheritance, reference counting with in-place reuse, Hoare-style verification of imperative code, configuration as code, and releases that break monthly. Decision 0064 is unchanged: on Wasm GC a count would cost on every copy and free nothing.

## Why

- **A checker helps models in proportion to what it tells them.** The strongest measured effect is a hole's full context in a small new language, and Cairn's holes give less than decision 0031 promised.
- **Proofs are where models fail**, and an SMT solver would break the size budget (decision 0007) and give answers that move with solver versions, which replay and the fuzzer can't have.
- **A model will change the question to pass.** Lean's comparator and the model benchmark's hidden tests guard against that; a pull request should too.

## Consequences

- The roadmap moves `fuzz` blocks to Phase 5 and gains these items. Research rows J-1 to J-10 and A-M7 are adopted.

## Open

- The syntax of a record's invariant, and the name of its question, settled with decision 0041's rule in Phase 6.
