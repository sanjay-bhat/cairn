# Phase 1 plan: language core

Phase 1 turns the spec into a compiler that checks programs and runs simple ones. It's done in four milestones on the `phase-1` branch, merged to `main` as one pull request when the phase is done.

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Syntax** ✅ | Lexer, parser and syntax tree for the whole v0 grammar; diagnostics as text and JSON; `cairn check` reports syntax errors | All ten examples parse with no errors, and a syntax error comes back as JSON with a span |
| **M2. Checking** ✅ | Name resolution and type checking for numbers, functions, records, enums and `match`; exhaustiveness with a fix that inserts the missing cases | A missing `match` case gives a JSON error with a machine-applicable fix |
| M3. Code generation | Wasm output for numbers, booleans, functions, locals and control flow; `cairn build` and `cairn run` (through Node); Binaryen's `wasm-opt` when installed | Fibonacci and FizzBuzz-style numeric programs compile and run |
| M4. Incremental | A query database that caches each file's parse and check results by content hash; a test corpus | Re-checking an unchanged file reuses cached results |

## A scope correction

The roadmap said Phase 1 is done when "two-sum runs". Two-sum needs `List` and `Map`, which are heap data from Phase 2. So Phase 1 runs scalar programs, and the two-sum target moves to Phase 2 alongside BFS. The type checker still checks records, enums and `match` in Phase 1, because the exhaustiveness error is part of Phase 1's goal; generating Wasm GC code for them is Phase 2.

## Known gaps after M2

Found by the independent reviews and left for later on purpose:

- **Speed of nested literal matches.** Flat matches are fast (5,000 arms in under 0.3s), but arms like `Some(1) … Some(n)` or `(i, j)` tuples are still quadratic: 2,000 such arms take about 1s. M4's test corpus will include these.
- **Bounds on built-in types.** `where T : Show` is checked at call sites only for types declared in Cairn; what `int` or `string` implement (through `extend`) isn't recorded yet.
- **Type parameters of types** (`class Stack<T>`) can't have bounds yet, so they have no members.
- **Generic interfaces.** A type can't implement the same generic interface twice (`From<int>` and `From<string>`), and a method with its own type parameters isn't compared with the interface's.
- **Prelude names.** A function named `Some`, `None`, `Ok` or `Err` is silently hidden by the built-in constructor; it should be an error.

## Layout

```text
crates/
  cairn/             the CLI
  cairn-compiler/    the compiler library
    src/diag.rs      diagnostics: spans, text rendering, JSON
    src/syntax/      lexer, syntax tree, parser
```

The compiler has no dependencies in M1. M3 adds `wasm-encoder`.
