# Cairn: notes for coding agents

A language for building AI software: C#-style syntax, Rust-style types, `uses` permissions, compiled to WebAssembly GC. The compiler is written in Rust.

## Where things are

- `spec/`: the language specification. **The source of truth.**
- `docs/decisions/`: one record per design decision. Never rewrite an accepted record; supersede it with a new one.
- `examples/`: eleven sample programs. They must agree with the spec; CI checks each is listed in `spec/README.md`.
- `docs/roadmap.html`: the roadmap page (phases 0–13). It is also published as a claude.ai artifact and on GitHub Pages.
- `crates/cairn/`: the `cairn` CLI. Commands that aren't built yet say which phase brings them.
- `crates/cairn-compiler/`: the compiler library: `diag.rs` (diagnostics, JSON), `syntax/` (lexer, parser, syntax tree, outline, and `walk.rs`: what a lambda mentions, and whether a buffer leaves its block), `check/` (types, exhaustiveness, the class-field rule in `fields.rs`, the members of `List`, `Map`, `Set`, `Deque`, `Buffer` and `string` in `stdlib.rs`), `codegen/` (WebAssembly output, Wasm GC objects in `objects.rs`, lists in `lists.rs` and `list_fns.rs`, lambdas in `closures.rs`, maps and sets in `maps.rs`, deques in `deques.rs`, `Bytes` and `Buffer` (linear memory and its allocator) in `buffers.rs`, string methods and number formats in `strings.rs`, and the JS loader, which every new host function has to be added to), `db.rs` (the query database every caller goes through). `tests/examples.rs` parses and checks every example; `tests/codegen.rs` builds programs and runs them with Node when it's installed; `tests/corpus.rs` runs `tests/corpus/`.
- `tests/host/`: programs with a JavaScript side, for what only a host can check (bytes shared without a copy). `tests/codegen.rs` runs each pair.
- `tests/corpus/`: programs next to their expected messages (`.stderr`), output (`.stdout`) and fixed source (`.fixed`); every error code has one. Add a program here for any new error code or behaviour, and accept new output with `CAIRN_BLESS=1 cargo test --test corpus` after reading the diff (`tests/corpus/README.md`).
- `site/`: the website's home page. `site/index.html` is a template: `scripts/build-site.py` fills its placeholders and builds the whole site (home page, roadmap, brand sheet), making its data by running the compiler: the demos it runs in the browser, and the real errors and fixes it shows. `scripts/check.sh` and CI build it on every push; `site.yml` publishes it to Cloudflare Pages at <https://cairnlang.ing> and `pages.yml` keeps a copy on GitHub Pages; both run after each release (not beside it), so the site can name the release and its compiler carries that version.
- `crates/cairn-wasm/`: the compiler built for the browser (`compiler.wasm`), a few exported functions and no bindings generator. `site/play/` is the playground that uses it: `compiler.mjs` loads it, `worker.mjs` runs it and the programs it builds, `client.mjs` is the page's side (also used by the home page's errors section), `index.html` is the page. `scripts/build-site.py` builds the compiler (it needs `rustup target add wasm32-unknown-unknown`), checks the size budgets of decision 0007 and puts it all in `play/`; `scripts/test-playground.mjs` tests the modules in Node.
- `crates/cairn-compiler/src/ide.rs`: what an editor asks about a file (hover, definition, references, rename, completion, outline), answered from the syntax tree and from what the checker records about names (`Analysis::locals`). `crates/cairn/src/lsp.rs` is the language server, `cairn lsp`, a thin layer over it that speaks the protocol; `json.rs` beside it reads and writes its messages (decision 0028). A new way of resolving a name in the checker (a bare name, a pattern, a label) has to record it in `Analysis::locals`, or rename will miss it; rename re-checks the renamed text and refuses if anything changed meaning, and `tests/ide.rs` renames every name in the corpus.
- `editors/`: editor support (decision 0029). `textmate/` and `tree-sitter-cairn/` are the two grammars, each kept in one place; `build.mjs` writes the copies the packages carry (`node editors/build.mjs`, and `--check` in CI). After changing `tree-sitter-cairn/grammar.js`, run `npx tree-sitter generate` there and commit `src/`. A change to the language's syntax has to reach both grammars: `npm test` in `editors/` parses every compiling program with the tree-sitter grammar and fails on any error. `editors/test/editors.test.mjs` runs Vim, Neovim, Helix and Emacs with no window, and `npm test` in `editors/vscode/` runs the extension inside VS Code. Packages that haven't been run in their editor say UNTESTED at the top. The recordings on the home page (`site/editors/`) are made from the real editors by `editors/demo/`; never draw one by hand.
- `bench/`: the benchmarks, each in Cairn, TypeScript and Rust (decision 0027). `scripts/bench.mjs` builds and times them (`node scripts/bench.mjs`, after `cargo build --release -p cairn`); the `bench` job in CI runs them against the newest release's compiler and fails on a slowdown over 10%; the site's build puts the numbers on `/bench/` (`site/bench/index.html` is the template).
- `site/art/landscape.crn` and `site/art.js`: the home page's landscape. The Cairn program computes the ridges, stars and stones and runs in the visitor's browser; `art.js` only draws what it returns (and has a stand-in with the same recipes for browsers without Wasm GC: keep the two in step).
- Fonts on the site: code is JetBrains Mono with ligatures off (decision 0030); body text is IBM Plex Sans and headings Bricolage Grotesque. The home page's Editors section is drawn from the table in `editors/README.md`: change the table, not the page.
- `brand/`: the locked v1 logo. Don't redesign it unless asked.
- `docs/references.md`: open-source languages to study for each part of the build (Gleam is the closest match). Check it before starting a phase or milestone.

## Rules

- Current phase: **Phase 3** (tooling, editors, playground, benchmarks), on the `phase-3` branch; milestones and their status are in `docs/phase-3.md` (earlier phases: `docs/phase-1.md`, `docs/phase-2.md`). Error codes are in `docs/errors.md`. Don't start work from a later phase without saying so.
- Cairn code uses C# conventions: `PascalCase` types and methods, `camelCase` locals, `Assert.Equal` in tests, no `new`, no `null`, no exceptions.
- Every function that does I/O declares `uses`. Pure functions have no clause.
- Commit subjects use `spec:`, `feat:`, `fix:`, `docs:`, `chore:` prefixes; they decide the release version (CONTRIBUTING.md).
- Skills: `.claude/skills/cairn-code` for writing Cairn, `.claude/skills/cairn-spec` for changing the language.

## Workflow

`main` is protected (since 2026-11-30): nothing reaches it except a pull request the maintainer approves, with CI passing, and no one can bypass that, the project's AI agent included. Phase branches have no rules. Keep it simple, but keep it working:

- Work happens on the phase's branch, `phase-N`, pushed directly. A separate `phase-N-<task>` branch or a pull request is optional, for work worth looking at on its own.
- **Every merge into `main` deploys**: it cuts a release and updates the website. Open a pull request from `phase-N` into `main` only when a milestone, or a docs or process change, is ready, with `scripts/check.sh` passing, and wait for the maintainer's approval before merging. Never push to `main`, and never try to get round the rule. After a merge, merge `main` back into `phase-N` so the branches don't drift.
- After each milestone, an independent reviewer (a fresh agent with no context from the work) reviews the diff and tests it. Fix what it finds before moving on.
- Run `scripts/check.sh` before pushing; the pre-push hook does it if enabled (`git config core.hooksPath .githooks`). CI runs on every push: if it goes red, fixing it comes first.
- Pull requests are opened as the `cairn-claude-agent` GitHub App (`GH_TOKEN="$(~/.config/cairn-github-app/token.sh)" gh pr create ...`), so the maintainer can approve them: GitHub doesn't let anyone approve their own pull request.
