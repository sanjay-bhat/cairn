# Cairn

A language for building AI software: C#-style syntax, Rust-style types, `uses` permissions, compiled to WebAssembly GC. The compiler is written in Rust.

## Where things are

- `spec/`: the language specification. **The source of truth.**
- `docs/decisions/`: one record per design decision. Never rewrite an accepted record; supersede it with a new one.
- `examples/`: ten sample programs. They must agree with the spec; CI checks each is listed in `spec/README.md`.
- `docs/roadmap.html`: the roadmap page (phases 0–13). It is also published as a claude.ai artifact and on GitHub Pages.
- `crates/cairn/`: the `cairn` CLI. `cairn check` works (syntax); other commands name their phase.
- `crates/cairn-compiler/`: the compiler library: `diag.rs` (diagnostics, JSON), `syntax/` (lexer, parser, syntax tree, outline). `tests/examples.rs` parses every example.
- `brand/`: the locked v1 logo. Don't redesign it unless asked.

## Rules

- Current phase: **Phase 1** (language core), on the `phase-1` branch. Milestones are in `docs/phase-1.md`; M1 (syntax) and M2 (type checking) are done. Don't start work from a later phase without saying so.
- Cairn code uses C# conventions: `PascalCase` types and methods, `camelCase` locals, `Assert.Equal` in tests, no `new`, no `null`, no exceptions.
- Every function that does I/O declares `uses`. Pure functions have no clause.
- Commit subjects use `spec:`, `feat:`, `fix:`, `docs:`, `chore:` prefixes; they decide the release version (CONTRIBUTING.md).
- Skills: `.claude/skills/cairn-code` for writing Cairn, `.claude/skills/cairn-spec` for changing the language.
