# Phase 3 plan: tooling, editors, playground, benchmarks

Phase 2 finished the language's data: everything that doesn't need `async`, permissions or the AI library compiles and runs. Phase 3 is what surrounds the compiler: running tests, formatting, the editor, the playground, and the tools a coding agent uses.

The roadmap's goal: **all nine editors show highlighting, errors with fixes and hover types; the playground is live; benchmarks run in CI; and an agent fills a `todo()` using `cairn mcp`.**

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Tests** | `cairn test` runs `test` blocks, each on a fresh copy of the program; `Assert` with real signatures and failures that show both values; results as text or JSON; code examples in doc comments run as tests | `cairn test examples/` passes, and a failing `Assert.Equal` shows what differed and where |
| **M2. Formatter** | `cairn fmt`: one style, no options (decision 0001); `--check` for CI; formatting keeps comments and is stable (formatting twice changes nothing) | Every example and corpus program formats to itself after one pass |
| **M3. Playground** | The compiler built to WebAssembly; a playground page on the website that checks and runs what the visitor types; the size budget (decision 0007) checked in CI | The website's "break it" section takes typed input, and the compiler's Wasm is under 3 MB compressed |
| **M4. Language server** | `cairn lsp`: errors with quick fixes, hover types, completion, go to definition, rename, outline and formatting, all from the query database (`db.rs`) | An editor shows a type error with its fix, and hover shows a type |
| **M5. Grammars and editors** | TextMate and tree-sitter grammars (decision 0012); packages for VS Code (and Cursor), JetBrains, Visual Studio, Neovim, Vim, Emacs, Helix, Zed and Sublime Text | Each of the nine shows highlighting, errors with fixes and hover types |
| **M6. Typed holes and the MCP server** | `todo()` fits anywhere and `cairn check` says the type it needs and what in scope has it; an MCP server that answers a coding agent's questions about errors, types, definitions, references, docs and test results (decision 0016) | An agent fills a `todo()` using only `cairn mcp` |
| **M7. Benchmarks** | BFS, JSON parsing, string-heavy work and start-up, against TypeScript, Kotlin/Wasm and Rust, run in CI; a 10% slowdown fails it (decision 0011) | The benchmark job runs on every push and its numbers are on the website |

Each milestone ends with an independent review, and what it adds joins the tests.

## Order

M1 comes first because every later milestone is tested with it, and because the examples have had `test` blocks since Phase 0 that nothing ran. The formatter (M2) and the playground (M3) need nothing from each other. The language server (M4) uses the formatter, and the editor packages (M5) are thin once the server exists. M6 builds on the server's queries. Benchmarks (M7) can land any time; they're last because nothing waits on them.

## Status

| Milestone | Status |
|---|---|
| M1. Tests | In progress |
| M2. Formatter | Not started |
| M3. Playground | Not started |
| M4. Language server | Not started |
| M5. Grammars and editors | Not started |
| M6. Typed holes and the MCP server | Not started |
| M7. Benchmarks | Not started |
