# 0007: Size budget, enforced in CI

- Status: accepted
- Date: 2026-11-28

## Decision

| Artifact | Budget (Brotli-compressed) | Uncompressed ceiling |
|---|---|---|
| Hello world: `.wasm` plus JS glue | 20 KB | 50 KB |
| A typical AI example (`examples/08-ai-triage.crn`) | 60 KB | 150 KB |
| The compiler as Wasm (`compiler.wasm`) | 3 MB | 10 MB |

From Phase 3, CI builds these and fails if any is over budget. Raising a budget needs a new decision record that says why.

## Why

"No runtime to ship" is only half true: the standard library, JS glue and the compiler still ship. Without a number, size grows quietly until Cairn has the same download problem as Blazor, which is one of the reasons it exists.

## How it's met

- Whole-program builds and dead-code elimination (0004)
- No runtime reflection
- Standard library features that pull in large tables (Unicode data, number formatting for many locales) are opt-in imports
