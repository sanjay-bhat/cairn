# Phase 1 plan: language core

Phase 1 turns the spec into a compiler that checks programs and runs simple ones. It's done in four milestones on the `phase-1` branch, merged to `main` as one pull request when the phase is done.

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Syntax** ✅ | Lexer, parser and syntax tree for the whole v0 grammar; diagnostics as text and JSON; `cairn check` reports syntax errors | All ten examples (then) parse with no errors, and a syntax error comes back as JSON with a span |
| **M2. Checking** ✅ | Name resolution and type checking for numbers, functions, records, enums and `match`; exhaustiveness with a fix that inserts the missing cases | A missing `match` case gives a JSON error with a machine-applicable fix |
| **M3. Code generation** ✅ | Wasm output for numbers, booleans, functions, locals and control flow; `cairn build` and `cairn run` (through Node); Binaryen's `wasm-opt` when installed | Fibonacci and FizzBuzz-style numeric programs compile and run |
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

## What M3 compiles

`cairn build` and `cairn run` compile `bool`, `byte`, `int`, `long`, `float` and `double`; functions with named and default arguments; `let`, `var` and tuple destructuring of `(a, b)` written out; `if`, blocks, `while`, `for`, `break`, `continue`, `return`; `foreach` over a range; `match` on numbers, booleans and strings, or a tuple of them, with guards; numeric conversions; and strings as far as literals, interpolation, `+`, comparison, `.Length` and `ToString()`. Anything else is C0301, naming the phase that brings it. See decision 0013 for how.

## Known gaps after M3

- **Globals read too early.** A function that reads a top-level `let` before the top-level code reaches it sees zero, `false` or `""`; with a name declared twice at the top level, functions always see the last one. The checker should reject both.
- **Number formatting** follows JavaScript (`1e+21`, `0` for negative zero), not C# (`1E+21`, `-0`). Phase 2's standard library decides.
- **`"n = " + 5`** is allowed by the checker and compiled, though chapter 2 says numbers never convert implicitly. It's an open question in `spec/README.md`.
- **`Main` next to top-level statements** is ignored without a warning (C# warns).
- **Declarations other than functions inside a block**, such as a `test` inside a loop, aren't checked.
- **Stack traces** name functions but not lines; source maps come with the editor work in Phase 3.

## Layout

```text
crates/
  cairn/             the CLI
  cairn-compiler/    the compiler library
    src/diag.rs      diagnostics: spans, text rendering, JSON
    src/syntax/      lexer, syntax tree, parser
    src/check/       names, types, exhaustiveness
    src/codegen/     WebAssembly output, the runtime helpers and the JS loader
```

The compiler had no dependencies until M3, which added `wasm-encoder` and `wasmparser` from the Bytecode Alliance.
