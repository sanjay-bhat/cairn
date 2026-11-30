# Cairn: notes for coding agents

A language for building AI software: C#-style syntax, Rust-style types, `uses` permissions, compiled to WebAssembly GC. The compiler is written in Rust.

## Where things are

- `spec/`: the language specification. **The source of truth.**
- `docs/decisions/`: one record per design decision. Never rewrite an accepted record; supersede it with a new one.
- `examples/`: eleven sample programs. They must agree with the spec; CI checks each is listed in `spec/README.md`.
- `docs/roadmap.html`: the roadmap page (phases 0–13). It is also published as a claude.ai artifact and on GitHub Pages.
- `crates/cairn/`: the `cairn` CLI. Commands that aren't built yet say which phase brings them.
- `crates/cairn-compiler/`: the compiler library: `diag.rs` (diagnostics, JSON), `syntax/` (lexer, parser, syntax tree, outline), `check/` (types, exhaustiveness, the class-field rule in `fields.rs`), `codegen/` (WebAssembly output, Wasm GC objects in `objects.rs`, and the JS loader), `db.rs` (the query database every caller goes through). `tests/examples.rs` parses and checks every example; `tests/codegen.rs` builds programs and runs them with Node when it's installed; `tests/corpus.rs` runs `tests/corpus/`.
- `tests/corpus/`: programs next to their expected messages (`.stderr`), output (`.stdout`) and fixed source (`.fixed`); every error code has one. Add a program here for any new error code or behaviour, and accept new output with `CAIRN_BLESS=1 cargo test --test corpus` after reading the diff (`tests/corpus/README.md`).
- `site/`: the website's home page. `site/index.html` is a template: `scripts/build-site.py` fills its placeholders and builds the whole site (home page, roadmap, brand sheet), making its data by running the compiler: the demos it runs in the browser, and the real errors and fixes it shows. `scripts/check.sh` and CI build it on every push; Pages deploys it from `main`.
- `brand/`: the locked v1 logo. Don't redesign it unless asked.
- `docs/references.md`: open-source languages to study for each part of the build (Gleam is the closest match). Check it before starting a phase or milestone.

## Rules

- Current phase: **Phase 2** (heap data on Wasm GC), on the `phase-2` branch; milestones and their status are in `docs/phase-2.md` (Phase 1's are in `docs/phase-1.md`). Error codes are in `docs/errors.md`. Don't start work from a later phase without saying so.
- Cairn code uses C# conventions: `PascalCase` types and methods, `camelCase` locals, `Assert.Equal` in tests, no `new`, no `null`, no exceptions.
- Every function that does I/O declares `uses`. Pure functions have no clause.
- Commit subjects use `spec:`, `feat:`, `fix:`, `docs:`, `chore:` prefixes; they decide the release version (CONTRIBUTING.md).
- Skills: `.claude/skills/cairn-code` for writing Cairn, `.claude/skills/cairn-spec` for changing the language.

## Workflow

While Cairn is being built out, GitHub enforces nothing: no required approvals, checks or pull requests (decided 2026-11-30; the old rules are saved and can be switched back on). Keep it simple, but keep it working:

- Work happens on the phase's branch, `phase-N`, pushed directly. A separate `phase-N-<task>` branch or a pull request is optional, for work worth looking at on its own.
- **Every push to `main` deploys**: it cuts a release and updates GitHub Pages. So `main` gets a push (or a merge of `phase-N`) only when a phase, or a docs or process change, is ready, and only with `scripts/check.sh` passing.
- After each milestone, an independent reviewer (a fresh agent with no context from the work) reviews the diff and tests it. Fix what it finds before moving on.
- Run `scripts/check.sh` before pushing; the pre-push hook does it if enabled (`git config core.hooksPath .githooks`). CI runs on every push: if it goes red, fixing it comes first.
- Pull requests, when there are any, are opened as the `cairn-claude-agent` GitHub App (`GH_TOKEN="$(~/.config/cairn-github-app/token.sh)" gh pr create ...`).
