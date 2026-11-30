# Cairn: notes for coding agents

A language for building AI software: C#-style syntax, Rust-style types, `uses` permissions, compiled to WebAssembly GC. The compiler is written in Rust.

## Where things are

- `spec/`: the language specification. **The source of truth.**
- `docs/decisions/`: one record per design decision. Never rewrite an accepted record; supersede it with a new one.
- `examples/`: eleven sample programs. They must agree with the spec; CI checks each is listed in `spec/README.md`.
- `docs/roadmap.html`: the roadmap page (phases 0–13). It is also published as a claude.ai artifact and on GitHub Pages.
- `crates/cairn/`: the `cairn` CLI. Commands that aren't built yet say which phase brings them.
- `crates/cairn-compiler/`: the compiler library: `diag.rs` (diagnostics, JSON), `syntax/` (lexer, parser, syntax tree, outline), `check/` (types, exhaustiveness), `codegen/` (WebAssembly output and the JS loader), `db.rs` (the query database every caller goes through). `tests/examples.rs` parses and checks every example; `tests/codegen.rs` builds programs and runs them with Node when it's installed; `tests/corpus.rs` runs `tests/corpus/`.
- `tests/corpus/`: programs next to their expected messages (`.stderr`), output (`.stdout`) and fixed source (`.fixed`); every error code has one. Add a program here for any new error code or behaviour, and accept new output with `CAIRN_BLESS=1 cargo test --test corpus` after reading the diff (`tests/corpus/README.md`).
- `brand/`: the locked v1 logo. Don't redesign it unless asked.
- `docs/references.md`: open-source languages to study for each part of the build (Gleam is the closest match). Check it before starting a phase or milestone.

## Rules

- Current phase: **Phase 1** (language core), on the `phase-1` branch; milestones and their status are in `docs/phase-1.md`. Error codes are in `docs/errors.md`. Don't start work from a later phase without saying so.
- Cairn code uses C# conventions: `PascalCase` types and methods, `camelCase` locals, `Assert.Equal` in tests, no `new`, no `null`, no exceptions.
- Every function that does I/O declares `uses`. Pure functions have no clause.
- Commit subjects use `spec:`, `feat:`, `fix:`, `docs:`, `chore:` prefixes; they decide the release version (CONTRIBUTING.md).
- Skills: `.claude/skills/cairn-code` for writing Cairn, `.claude/skills/cairn-spec` for changing the language.

## Workflow

- Never commit straight to `main`. A phase has a `phase-N` branch; each milestone or sub-task has a `phase-N-<task>` branch off it; work outside a phase gets a topic branch off `main` (CONTRIBUTING.md).
- Every push to `main` deploys: it cuts a release and updates GitHub Pages. Changes reach `main` and the `phase-N` branches only through pull requests. Agents open them as the `cairn-claude-agent` GitHub App when its token is available (`GH_TOKEN="$(~/.config/cairn-github-app/token.sh)" gh pr create ...`).
  - **Into `main`** (a finished phase, or a topic branch): needs an approval from the code owner (@sanjay-bhat). Mark it ready when CI is green and leave the review and the merge to the maintainer.
  - **Into a `phase-N` branch** (a milestone or sub-task): needs no approval. Once the independent review's findings are fixed and `compiler` and `spec` are green, the agent may merge it with a merge commit (`gh pr merge --merge`).
  - Never use `--admin` to bypass the rules, and never push to `main` or a `phase-N` branch.
- Before a sub-task's pull request into its phase branch is marked ready, an independent reviewer (a fresh agent with no context from the work) reviews the diff and tests it. Fix what it finds first.
- Run `scripts/check.sh` before pushing; the pre-push hook does it if enabled (`git config core.hooksPath .githooks`).
