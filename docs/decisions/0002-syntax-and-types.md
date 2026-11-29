# 0002: C#-style syntax with Rust-style types

- Status: accepted
- Date: 2026-11-28

## Decision

**Syntax follows C#** wherever C# has a good answer, so C#, Java, TypeScript and Kotlin developers can read Cairn on day one:

- braces and semicolons; `PascalCase` types and functions, `camelCase` locals
- return type before the name: `int Add(int a, int b)`
- `record`, `interface`, `async`/`await`, `$"..."` interpolation, `=>` lambdas and expression bodies
- `foreach`, `for`, `while`, collection literals `[1, 2, 3]`
- attributes in square brackets: `[Tool("...")]`

**Types follow Rust** where C# is weaker:

- `enum` cases carry data, and `match` is an expression that must be exhaustive
- no `null`. Absence is `Option<T>`, written `T?`. Failure is `Result<T, E>`, propagated with `?`
- no exceptions. A bug (index out of range, integer overflow, `panic`) traps the program; expected failures are `Result`
- `let` bindings are immutable, `var` bindings are mutable
- `interface` has Rust trait semantics: no inheritance, implementations can be declared on the type or in an `extend` block, and generic bounds use `where T : Interface`

**Deliberately left out of v0:** class inheritance, operator overloading beyond what interfaces provide, implicit conversions, reflection, `goto`, `unsafe`.

## Integer types

`int` is 32-bit and `long` is 64-bit, as in C#. JavaScript hosts pass `int` as a number and `long` as a BigInt. Arithmetic overflow traps; wrapping arithmetic is opt-in through `Math.Wrapping*` functions.

## Why

- C# syntax is familiar to the largest group of typed-language developers, and coding agents produce it reliably.
- Rust's enums, `match`, `Option` and `Result` remove whole classes of bugs, and they map directly onto JSON schemas for model output (see 0001).
- Taking one model per concept (one way to declare data, one way to fail) keeps the language small enough for one person to build and for agents to write consistently.

## Rejected

- **Rust syntax:** less familiar to the target audience, and lifetimes would be pointless with a GC.
- **TypeScript syntax:** structural typing and union types don't map cleanly to Wasm GC's nominal types.
- **Exceptions alongside `Result`:** two error models means every API has to pick one, and agents mix them up.
