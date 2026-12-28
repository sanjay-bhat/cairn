# Phase 3 plan: tooling, editors, playground, benchmarks

Phase 2 finished the language's data: everything that doesn't need `async`, permissions or the AI library compiles and runs. Phase 3 is what surrounds the compiler: running tests, formatting, the editor, the playground, and the tools a coding agent uses.

The roadmap's goal: **five editors, each tested by running it, show highlighting, errors with fixes and hover types; the playground is live; benchmarks run in CI; an agent fills a `todo()` using `cairn mcp`; a fuzzer checks the compiler in CI; and the website shows how well models write Cairn.** The goal was nine editors until [decision 0033](decisions/0033-roadmap-after-phase-3.md), which also added the last two milestones.

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Tests** | `cairn test` runs `test` blocks, each on a fresh copy of the program; `Assert` with real signatures and failures that show both values; results as text or JSON; code examples in doc comments run as tests | `cairn test examples/` passes, and a failing `Assert.Equal` shows what differed and where |
| **M2. Formatter** | `cairn fmt`: one style, no options (decision 0001); `--check` for CI; formatting keeps comments and is stable (formatting twice changes nothing) | Every example and every program the corpus runs is in the formatter's style, and CI checks it |
| **M3. Playground** | The compiler built to WebAssembly; a playground page on the website that checks and runs what the visitor types; the size budget (decision 0007) checked in CI | The website's "break it" section takes typed input, and the compiler's Wasm is under 3 MB compressed |
| **M4. Language server** | `cairn lsp`: errors with quick fixes, hover types, completion, go to definition, rename, outline and formatting, all from the query database (`db.rs`) | An editor shows a type error with its fix, and hover shows a type |
| **M5. Grammars and editors** | TextMate and tree-sitter grammars (decision 0012); packages for VS Code (and Cursor), JetBrains, Visual Studio, Neovim, Vim, Emacs, Helix, Zed and Sublime Text | Each of the nine shows highlighting, errors with fixes and hover types |
| **M6. Typed holes and the MCP server** | `todo()` fits anywhere and `cairn check` says the type it needs and what in scope has it; an MCP server that answers a coding agent's questions about errors, types, definitions, references, docs and test results (decision 0016) | An agent fills a `todo()` using only `cairn mcp` |
| **M7. Benchmarks** | BFS, JSON parsing, string-heavy work and start-up, against TypeScript, Kotlin/Wasm and Rust, run in CI; a 10% slowdown fails it (decision 0011) | The benchmark job runs on every push and its numbers are on the website |
| **M8. A fuzzer, and line numbers in panics** | Generated programs checked for a chain of promises: what passes `cairn check` builds, what builds is valid WebAssembly, and formatting twice changes nothing. A panic names its file and line (decision 0033) | The fuzzer runs in CI on every push, and a panic in a test names the line it happened on |
| **M9. A benchmark of models writing Cairn** | Tasks with hidden tests, run by more than one vendor's models, open-weight coding models among them, with and without `cairn mcp`: first-try pass rate, rounds of fixes, tokens (decision 0033) | The numbers are on the website, and a published MCP client has run against `cairn mcp` |

Each milestone ends with an independent review, and what it adds joins the tests.

## Order

M1 comes first because every later milestone is tested with it, and because the examples have had `test` blocks since Phase 0 that nothing ran. The formatter (M2) and the playground (M3) need nothing from each other. The language server (M4) uses the formatter, and the editor packages (M5) are thin once the server exists. M6 builds on the server's queries. Benchmarks (M7) can land any time; they're last because nothing waits on them.

## Status

| Milestone | Status |
|---|---|
| M1. Tests | Done |
| M2. Formatter | Done |
| M3. Playground | Done |
| M4. Language server | Done |
| M5. Grammars and editors | Done: five editors tested; four more are untested drafts, no longer part of this phase's goal |
| M6. Typed holes and the MCP server | Done |
| M7. Benchmarks | Done |
| M8. A fuzzer, and line numbers in panics | Done |
| M9. A benchmark of models writing Cairn | Done: five open-weight models through thirty tasks, 480 answers judged, on the website at `/bench/models/` |

## What M1 adds

- **`cairn test`** (`crates/cairn/src/test_cmd.rs`) runs the `test` blocks of the files or folders it's given. The compiler builds a test module (`codegen::compile_tests`): the top-level `let`s are its entry, and each `test` block is an exported function. A small JavaScript runner gives every test a fresh instance, so no test sees another's changes. A panic fails its own test and the rest still run.
- **`Assert`** has real signatures in the checker and compiles: `Equal`, `NotEqual`, `True`, `False`, `Near` and `Fail` ([decision 0024](decisions/0024-tests.md)). A failure is a panic carrying both values and where the `Assert` is.
- **The report** says, for a failed `Assert.Equal`, both values, the file, line and column, and for long values where they first differ. `--format json` has the same as data, for coding agents.
- **Doc examples run as tests**: code between two lines of three backticks in a `///` comment.
- **A file that needs a later phase** is skipped, not failed, and the summary says how many were.
- The examples' tests, written in Phase 0, run for the first time: `cairn test examples` passes ten tests and skips the three files that need `async`. `scripts/check.sh` and CI run it, with the corpus's tests.

- **The review** found the runner trusting what tests said: separator characters in a panic message moved results onto the wrong tests (two failing tests were reported as passed), a test's own printing landed in front of the JSON report, and a string past the engine's limit took the whole run down with a Node stack trace. Results are now encoded, output is captured per test, and anything a test throws fails that test. Also fixed: a file was skipped with exit 0 when one test used something this phase should compile (it now fails, with the error); the checker accepted `Assert.True` as a value, named arguments, and comparing functions or `void`; errors in a doc example pointed at lines that don't exist; a fence tagged `text` was compiled; `///` inside a multi-line string was taken for a comment; and `Assert.Near(inf, inf, x)` failed.

## Known gaps after M1

- **A panic that isn't an `Assert`** (an index out of range, say) is reported with its message and the functions on the stack, but no line. The same goes for a failed `Assert` under `cairn run`.
- **A top-level `var` with no value**, assigned by a later statement, is unset in a test (the statement doesn't run), and reading it can stop with "dereferencing a null pointer".
- **Stopping `cairn test` with a signal** leaves its temporary folder behind.
- **`Assert.Panics`** needs catchable panics. Filtering tests by name and running them in parallel aren't there either.
- **Tests inside a type or a function** aren't run: only top-level `test` blocks and doc examples.

## What M2 adds

- **`cairn fmt`** (`crates/cairn-compiler/src/syntax/format.rs`, `crates/cairn/src/fmt_cmd.rs`) formats files in place; `--check` lists what would change and fails, for CI. The style is in [decision 0025](decisions/0025-formatter.md).
- **It works on tokens**: every token and comment is kept as written and in order, and only the white space between them is decided. The result is checked against the source, token by token and comment by comment, so the formatter can't change what a program means; if the check ever fails, the file is left as it was and the command reports an internal error.
- **It decides** indentation, the space between tokens, where `{` and `else` go, and blank lines. **It keeps** the author's line breaks and the position of comments at the ends of lines.
- **The parser tells it** which `<` and `>` enclose type arguments and which `:` comes before interfaces or bounds, which `??` is two optionals and which `-` negates, so `a<b` becomes `a < b`, `List < int >` becomes `List<int>` and `if (c) -1` keeps its sign. A file that doesn't parse is still formatted, with `<`, `>`, `:` and `??` left as written.
- **The command** takes paths (it won't format the current folder unasked), rewrites only `.crn` files, doesn't follow links inside a folder, carries on past a file it can't read, and says how many files it left alone.
- The examples, the programs the corpus runs and the website's landscape program are in the style (two files changed), and `scripts/check.sh` and CI run `cairn fmt --check` on them.
- Tests (`tests/format.rs`): over every program in the repository, formatting changes only white space and is stable; a deliberately messy program comes out as expected, and so does everything the independent review found (blocks on continuation lines, `if`/`else` without braces, standalone blocks, tokens that must stay apart).

## What M5 adds

Everything is in `editors/` ([decision 0029](decisions/0029-editor-packages.md)); `editors/README.md` says how to install each.

- **A TextMate grammar** (`editors/textmate/`), tested with the engine VS Code uses.
- **A tree-sitter grammar** (`editors/tree-sitter-cairn/`): a real parser, with highlight queries. It parses every program in the repository that compiles (84 of them) with no errors.
- **VS Code** (and Cursor, Windsurf, VSCodium): an extension, attached to each release as a `.vsix` file. Tested inside VS Code: the error, its quick fix, hover, definition, references, outline, completion, rename and formatting.
- **Neovim**: file type, server settings and queries. Tested in Neovim: tree-sitter highlighting, and the error, hover, the fix and definition through the server.
- **Emacs**: `cairn-mode` and `cairn-ts-mode`, with Eglot settings. Tested in Emacs: both modes' highlighting, and the error and hover through Eglot.
- **Vim**: file type, syntax and indentation. Highlighting and indentation are tested in Vim.
- **Indentation in Vim and Emacs follows `cairn fmt`**: the tests indent every formatted program in the repository in each editor and expect nothing to change.
- **The independent review found the tree-sitter grammar wrong in ways no error showed**: `x is Some(v)` parsed as a call, an `if` without braces lost its `else`, keywords were accepted as names, ranges had the wrong precedence. Those are fixed and tested by the shape of the tree, not only by the absence of errors. It also found the editors' indentation undoing `cairn fmt`'s, which is what the rule above replaced.
- **Helix**: settings and queries, accepted by `hx --health`.
- **Zed and Sublime Text**: packages written from their documentation, marked untested. **JetBrains IDEs**: instructions (a TextMate bundle and LSP4IJ). **Visual Studio**: highlighting only.
- **The website shows each tested editor at work**: recordings made by starting the editor, pressing keys in it and saving what it drew (`editors/demo/`). Making them showed Helix drawing a file and applying a fix, and found the language server sending Markdown hovers to an editor that had asked for plain text, which is fixed.
- **CI** has an `editors` job that runs the grammar tests, installs Vim, Neovim, Helix and Emacs and runs each with no window, and runs the extension inside VS Code.

## Known gaps after M5

- **The milestone asked for nine editors and five are verified.** Zed and Sublime Text haven't been run. JetBrains has no plugin and Visual Studio no language server: each needs a toolchain (Kotlin and Gradle; C# on Windows) this repository doesn't have.
- **Vim's language server settings** are for the `vim-lsp` plugin, which wasn't installed: untested.
- **Helix is checked by its health report on every change**; it was seen drawing a file and applying a fix when it was recorded, which isn't a test that runs again.
- **The recordings are made by hand-run scripts**, not in CI: they go stale if an editor's look changes and nobody records again.
- **Nothing is published to a marketplace**: that needs the maintainer's accounts.
- **Only highlighting uses the tree-sitter grammar** so far: no indentation, folding or text objects from it.
- **The grammar accepts a little more than the compiler does** (a trailing comma in a few places, a function with no body outside an interface): harmless for highlighting, and listed here so nobody takes it for the language's definition.
- **The spec's operator table disagrees with the parser** about where `is` and ranges sit (`spec/01-syntax.md`). The grammar follows the parser; the spec or the parser needs correcting.

## What M9 adds

- **A benchmark of models writing Cairn** (`bench/models/`, `scripts/bench-models.mjs`; method in `bench/models/README.md`). A model gets a primer (a short note, then the spec's chapters on syntax and types) and a task, and answers with a file of Cairn. Hidden tests it never sees judge the answer; when they fail, the model is told what the compiler or the tests said, and tries again, up to four times. Every task is run twice: on its own, and with `cairn mcp` to ask the compiler while it writes.
- **Thirty tasks**, ten easy, fourteen medium and six hard, each with a reference solution that passes its hidden tests (`--validate` checks them all in CI).
- **A judge that is hard to fool**: an answer declaring, or binding in a pattern, any name the hidden tests lean on (`Assert`, `Some`, `Ok`, a task's own types) is tampering; hidden tests run without the answer's doc examples; two tests that must fail are added to every run; a pass is every hidden test, by name, run and passed; an answer the compiler can't build yet (C0301) is the compiler's gap, not the model's mistake.
- **Money kept in hand**: a priced model runs only under `--max-dollars`; the harness stops before any request that could pass it, taking the longest answer the model has given as the worst case, and says so and fails if a host that ignores the limit takes one request past it; it counts what the provider says it charged; an answer that never arrives, or a connection dropped after sending, is counted at its worst and isn't sent again. Keys come from environment variables and never reach a file or the console.
- **Results that can be checked**: written after every attempt, resumable, an attempt that ended in an error tried again, every answer kept with its round. The run of 3 December is in `bench/models/results/2026-12/`: Kimi K3.1 Pro, Qwen3.8 2.4T, DeepSeek V4 Pro, GLM-5.4 and Beam 1.0, the first three of them twice; 480 answers, 98.1% right the first time, all in the end; $9.00.
- **The page** `/bench/models/`, drawn by `scripts/models_site.py` from the newest run at every build of the site.
- **Four errors from what models got wrong**: C0117 (a C# cast, with a fix to `long(x)`), C0121 (`pair.0`), and on C0204 a fix that adds `()` to a method named without it and one that converts the narrower of two number types. A C0301 gap from a finished phase no longer promises a phase.
- Tests: `scripts/test-bench-models.mjs` (stand-in models and a local server in place of a provider: judging, tampering, money, retries, keys), in `scripts/check.sh` and CI; five corpus programs for the new errors.

## Known gaps after M9

- **The tasks are too easy** to rank the models that ran: 98% right the first time. A harder set is the next step, and with it the harness's output limit, which hosts don't all keep to.
- **Only open-weight models ran.** Claude, through Claude Code on a subscription, has an adapter that has never been run; paid frontier models were left out for cost.
- **The first runs' answers weren't kept** (keeping them came during the run), and the harness changed during the run, each change in its own commit; the second runs' answers are all kept.
- **One run per model, or two.** First-try rates moved by up to four tasks in sixty between runs.
- **The tasks are public**, so a model trained on this repository later could have seen them.

## What M8 adds

- **A panic names the file, line and column of every frame** ([decision 0034](decisions/0034-fuzzer-and-panic-lines.md)): the one that failed and its callers. The compiler writes where each instruction came from into the module (the `cairn.lines` section, `codegen/lines.rs`), and the loader looks each frame up. Development builds have it, at a cost of 16% to 30% in size; release builds don't. A page that runs two programs passes the module to `cairnFrames(error, module)`, and each module keeps its own table.
- **The lines go through `wasm-opt` as a source map** (`crates/cairn/src/sourcemap.rs`) and back into the module, so an optimised development build names the same lines.
- **`cairn test` says where a test failed**: the place in what it called, and the line of the test that made the call.
- **The fuzzer** (`crates/cairn-compiler/tests/fuzz.rs`): every program in the repository, changed a little at random, held to five promises: no crash or internal error; what has no errors builds; what builds is valid WebAssembly; formatting twice changes nothing and never changes what the checker says; the editor's questions never crash. A break is cut down to the lines that matter and printed with its seed.
- **Where it runs**: `cargo test` with a fixed seed on every push; the `fuzz` workflow, every day and on request, with 60,000 programs and a seed of its own (daily since decision 0035 brought full-size rounds back clean: see below). By hand: `CAIRN_FUZZ_SEED=7 CAIRN_FUZZ_COUNT=20000 cargo test --profile fuzz --test fuzz -- --nocapture`.
- **What it found while it was built**: about thirty-five gaps in about 75,000 programs, nearly all the checker accepting what could never run: a member of an `int`, `Console.Nope`, a module or a type used as a value, `1 += x`, `Console.Print([])`, a constructor's default of the wrong type and a property declared twice (each built an invalid module), a function called `Some` (never built), `List` with no element type. Each is refused now, with a reason, and has a program in `tests/corpus/errors`.
- **The independent review found the new rules refusing valid programs**: a generic function handed a lambda that returns nothing, a later phase's value held in a tuple, a list or a `Some`, and a generic method called by its bare name. Those are accepted again. It also found a failed test's name cut short at a bracket and a doc example's frames naming lines past the end of the file; the loader giving one program's lines to another when two are loaded, and hanging on a damaged table; and the default value of a record's field never checked. All fixed, each with a test.
- **It also found the fuzzer clean only on the seed it was built with.** Other seeds turned up more of the same kind, about twenty in all, now refused: a type's name inside `$"..."` or compared, `[] == []`, `void` in a map, an index on a record, `foreach` over a tuple or an Option, a function in a string, an unknown member of `Buffer<T>` or of a generic type, a `let` with no type and no value, `match None`. The fuzzer's own judging was tightened too: a name from a later phase in a comment no longer excuses a program, and a known gap is matched by how its message begins.
- Tests: the fuzzer's own (the same seed makes the same programs; a break is told apart from a refusal); fourteen corpus programs for what it and the review found; two programs loaded together, one with a damaged table (`tests/host/two-programs`); a run of a panicking program without the optimiser, through it and in a release build; `codegen/lines.rs` and `sourcemap.rs` read back what they write.

## Known gaps after M8

Valid Cairn that the checker accepts and this phase doesn't compile yet. Each says so plainly (C0301), and the fuzzer lists them so it reports only what is new:

- **A function or a type declared inside a function.**
- **`foreach` over a string's characters, or over an open-ended range** (`0..`).
- **A generic call whose type arguments can't be worked out from its arguments**; write them.
- **A static or generic method called through an interface value.**
- **A generic function that calls itself with an ever larger type**, or is used as a value.
- **`?` that converts one error type to another**, which waits for `From`.
- **Indexing a string** (`text[0]`), and **a range kept in a variable** rather than written in the `foreach`.
- **A default value that isn't a literal** (`int b = 1 + 1`), and **a field declared in a record's body**.
- **`Equals` and `GetHashCode` called by name** on a number or on a generic `T` (`==` works).
- **A method taken as a value** (`let f = point.Twice;`), and **`extend` on `int`, `bool` or `string`**.
- **Assigning to a tuple inside a tuple** (`(a, (b, c)) = ...`).

Not accepted yet, though the language has them: **a static property** (`Stack.Count`) and **a `let` given its value later** (`let total: int; total = 3;`).

Other gaps:

- **The fuzzer at full size.** Twelve seeds of 6,000 programs come back clean. Seeds of 60,000, run in rounds of eight, did not: four rounds of fixing what each found closed about thirty gaps (an internal error among them: type arguments on a method called by its bare name, `Total<int>()`, C0205 now) and still left four seeds of eight with a break. Fixing one shape at a time wasn't ending, because the checker and the builder each decided for themselves what never finishes and whether a type is fully known. [Decision 0035](decisions/0035-one-answer-on-what-never-finishes.md) makes the checker decide both once (`check/settle.rs`) and the builder read the answer. After it, and after the fixes its independent review and four more rounds asked for, two rounds in a row came back with no break at all: seeds 607, 701, 702, 707 and 801 to 805, then 901 to 908, seventeen seeds of 60,000. The rounds on the way there: 4 of 8 seeds clean before the change, then 6 of 8, 9 of 10, 8 of 9, 5 of 9 (four bugs that had nothing to do with holes), 0 of 9 (one bug, in a fix made for the review), 9 of 9, 8 of 8. The `fuzz` workflow runs daily again. A clean round is not a proof: a new seed can still find something, and when one does the fix is a corpus program and a cause, as before.
- **Also not compiled yet, and listed in the fuzzer**: a tuple assigned from something that isn't written out as a tuple (`(a, b) = pair;`).
- **The fuzzer doesn't run what it builds**: it can't see a program that builds and then behaves wrongly.
- **It changes text, not trees**, so some shapes of program are out of its reach.
- **Release builds have no lines in their panics.**
- **What a later phase's modules give back isn't checked** (`Http`, `Llm`): their members have no signatures yet, so code that uses them can pass the checker in ways that won't hold once they do.

## What M6 adds

- **Typed holes** ([decision 0031](decisions/0031-holes-and-mcp-server.md)): `todo()` and `todo("why")` fit anywhere. `cairn check` warns (C0231) with the type the hole needs, the names in scope whose values could stand there (nearest first), what is one step from a name (`item.Price`, `Some(item)`) and the functions that return one. In JSON these are the diagnostic's `hole` field.
- **A hole has the type wanted where it stands**, so the code around it is checked and compiled as usual; where nothing says the type, the compiler runs what comes before the hole and stops there.
- **A hole with nothing to say its type** (`let path = todo();`) is accepted, as the spec's example writes it: the warning says how to be told, and what uses the name isn't checked until then. A top-level `let`, a pattern, a loop's variable and a lambda whose result is only a hole need the type written (C0234).
- **A program with holes builds and runs**, and stops with `panic: not written yet` (and the message) if it reaches one.
- **`cairn mcp`** (`crates/cairn/src/mcp.rs`): a Model Context Protocol server over standard input and output, answering from the same queries as `cairn lsp`. Eight tools: `check`, `type_at`, `definition`, `references`, `outline`, `docs`, `test`, `explain`. A position can be a line and a name instead of a line and a column.
- **Both forms of the protocol**: the one that opens with `initialize` (up to revision 2025-11-25), and revision 2026-07-28, where each request names its revision.
- **`explain` is built from the tests' own files** (`crates/cairn/build.rs`): the meaning of each code from `docs/errors.md` and a program from `tests/corpus/errors` with what the compiler says and its fix.
- **`cairn test --timeout <seconds>`** stops a file's tests that run too long and reports the test as failed; the server's `test` tool always sets one. The test runner also stops, and removes its folder, when the command that started it is killed.
- **The independent review found the first version's holes didn't fit where they claimed to**: a dozen everyday shapes (`Some(todo())`, `[todo(), 1]`, `-todo()`, a hole on an untyped top-level `let`) passed `cairn check` and then failed to build, or didn't check at all, because a hole was treated as a value that never arrives. A hole is now a value of the wanted type. The review also found a rule added for holes let `bool + panic("x")` through (removed), holes offering names that are errors in a constructor (fixed), the server ending on bytes that aren't text (fixed), a killed server leaving a test running (fixed), and `explain` showing fixes that didn't fix (now shown only when they do). Filling holes itself with only the server's answers, it found the value wanted was usually one step from a name in scope, which is why holes now list that.
- **`todo` is coloured as a built-in** in every editor package.
- **How to connect an agent** is in [docs/agents.md](agents.md).
- Tests: the corpus has programs with holes in every kind of place, run and not reached, typed and not; every one of the review's 534 programs that checks without errors was built and validated; `mcp.rs` has whole conversations in both forms of the protocol, asks every tool for what it can't do, explains every code, and fills the holes of a program using only the server's answers before running its test through the server; `tests/mcp_process.rs` runs the real process over pipes.

## Known gaps after M6

- **No published MCP client has been run against the server.** It is tested by speaking the protocol to it; the 2026-07-28 form is built from the specification's text alone.
- **Holes are only a warning**: nothing refuses a release build that has them.
- **One file at a time**, as everywhere until the language has modules.
- **The server doesn't change files**: fixes come back as exact edits for the agent to apply.

## What M4 adds

- **`cairn lsp`** (`crates/cairn/src/lsp.rs`): the language server, over standard input and output ([decision 0028](decisions/0028-language-server.md)). It answers from the same query database as `cairn check`, using the text the editor holds.
- **What it does**: errors and warnings as you type, each `cairn check` fix as a quick fix; hover (a declaration with its doc comment, or an expression's type); go to definition; find references; rename; completion (members after a dot, otherwise what's in scope); the file's outline; formatting.
- **The checker records what names mean** as it resolves them: where each local is declared and how far it's visible, and what every bare name is. `ide.rs`, in the compiler, answers the editor's questions from that, so later tools (the MCP server of M6, the playground) can ask the same ones.
- **Rename checks its own work**: the change is made on a copy and checked, and it's only handed to the editor if there are no new errors and every name still means what it meant. Names the language looks for (`ToString`, `CompareTo`, `Main` and the like) can't be renamed or renamed to; a member that implements an interface's is renamed with it and with every other implementer; a function or type is renamed in doc-comment examples too.
- **The independent review found rename unsafe in its first version**: an enum case called `None` dragged Option's `None` with it, two enums sharing a case name were mixed up, argument labels were missed, and a rename to a name already in scope silently changed the program's output. The fix was to stop guessing: the checker now says what each pattern and label means, and every rename is verified.
- **A compiler panic** found by the review's fuzzing (a tuple pattern with one part too many) is fixed, and a panic no longer ends the server.
- **No new dependencies**: the JSON reader and writer are in `crates/cairn/src/json.rs`.
- **How to use it today** is in [docs/editors.md](editors.md); the packaged editor support is M5.
- Tests: `tests/ide.rs` asks every question at every place in every program of the repository (the error corpus included), and renames every name in every runnable program, checking each result still compiles. `lsp.rs` has whole conversations in the protocol, through the real message framing.

## Known gaps after M4

- **No real editor has been tried**: the server is tested in the protocol and as a real process over pipes. M5 is where it meets editors, and the settings in `docs/editors.md` are untested.
- **Not in this version** (decision 0012 lists them): semantic highlighting, inlay hints, signature help.
- **One file at a time**, until the language has modules.
- **It slows down on very large files**: every request reads the whole file, so a hover takes about 70 ms at 5,000 lines and half a second at 19,000.
- **Rename's limits**: a field, method or case isn't followed into doc-comment examples; generic parameters can't be renamed; a type named inside a string's `{...}` makes the rename refuse.
- **Completion's limits**: nothing after a dot on a value of a generic type; a `let` is offered inside its own initialiser; a pattern's names are offered to the end of the block.
- **Compiler bugs the review met, not fixed here**: an implementing method whose parameter is named differently from the interface's, called with a label from the interface's default method, passes `cairn check` and fails `cairn build` (C0399); a wrong label on a call through a generic bound says "takes 1 argument, found 1"; a capitalised name that isn't a case is accepted as a catch-all when matching an Option.

## What M7 adds

M7 was done before M4: nothing waits on it, and its numbers were wanted early.

- **Four benchmarks** in `bench/`, each in Cairn, TypeScript and Rust: shortest paths on a grid, parsing JSON by hand, building prompts and reading replies, and the start-up of hello world ([decision 0027](decisions/0027-benchmarks.md)).
- **One engine**: Cairn and Rust are compiled to WebAssembly and TypeScript runs as JavaScript, all in the same Node. Every version returns a number for the work it did, and nothing is timed until they agree.
- **The runner** (`scripts/bench.mjs`) takes the best of 15 runs with the versions taking turns, prints a table, and writes the results as JSON.
- **The guard** (the `bench` job in CI): the new compiler and the newest release's both build the benchmarks, and the two run side by side. More than 10% slower, confirmed by measuring again in fresh processes, fails the job unless a commit since that release has a `Bench-slower(<benchmark>): <why>` line. With nothing to compare (no download, a baseline that can't build), it fails.
- **The website** has a benchmarks page, `/bench/`, filled with what the site's own build measured.
- **First numbers** (an Intel laptop, Node 24): against TypeScript, Cairn takes about 1.1 times as long on the grid search, 1.2 times on prompts and 2.4 times on parsing. Rust in WebAssembly, written for speed, takes about a quarter of Cairn's time on the grid and on parsing. Start-up is about 0.1 ms, under Rust's.
- **The independent review changed the numbers**: the first version timed a file read as Cairn's start-up, and gave Rust its slow default hasher, which made Cairn look closer to Rust than it is. Both are fixed, and where the versions differ the page now says so.

## Known gaps after M7

- **Kotlin/Wasm isn't in the comparison yet** (decision 0011 lists it): it needs its own toolchain and CI job.
- **Parsing is slow because reading one character makes a string** (`s.Slice(i..i + 1)`), through the host. Cairn has no cheaper way yet.
- **The `bench` job isn't one of the checks `main` requires**: a failure shows on the pull request and stops the release, but doesn't block the merge until the maintainer adds it to the branch rule.
- **Start-up in a browser** (download included) isn't measured, and a slowdown spread thinly over many releases isn't caught: the guard compares with the newest release only, and only best times.
- **A new or changed benchmark** fails the guard until a release can build it, unless a commit carries its `Bench-slower` line.

## What M3 adds

- **The compiler as WebAssembly** (`crates/cairn-wasm`): the same library `cairn` uses, built for `wasm32-unknown-unknown` as `compiler.wasm`, about 1.5 MB and 360 KB compressed. It exports functions to check, build and format; no bindings generator is involved ([decision 0026](decisions/0026-playground.md)).
- **The playground** (`site/play/`, at `/play/` on the website): an editor that checks as you type, Run, Format, examples, and a link that holds the whole program. It shows output, the problems with a button for each fix on offer, and the report as JSON. Nothing is sent to a server.
- **A worker** runs the compiler and the programs: a program still running after five seconds is stopped (or sooner, by the visitor), and so is one that prints more than the page can show.
- **Fixes are only applied to the text they were made for**: the independent review found that a fix button pressed just after typing changed the wrong bytes. The buttons now go as soon as the text changes, on both pages.
- **The home page's errors section takes typed input**: "Make your own" loads the same compiler and checks what the visitor types, with the fix applied from the report's data.
- **The size budgets** of decision 0007 are checked whenever the site is built, so in CI on every push: `compiler.wasm` against 3 MB compressed, and hello world with its loader against 20 KB (it's 5.5 KB).
- **The loader** takes a module the caller already holds: `instantiate({ bytes })`.
- **`foreach` over a `void` value** (`foreach (x in xs.SortBy(...))`) is now an error when checked (C0223), with a note that such methods change the list in place. It used to pass `cairn check` and fail only in `cairn build`; writing the playground's first program found it.
- Tests: `crates/cairn-wasm` has unit tests for the report and for passing text through memory; `scripts/test-playground.mjs` runs the built compiler in Node (every example on the page checks, builds and runs; fixes applied by byte, and fixes that touch each other; formatting; a panic; code nested too deeply), in `scripts/check.sh` and CI.

## Known gaps after M3

- **The editor is a text box with colours behind it**, not a code editor: no completion or hover. Those come with the language server (M4).
- **Nesting limits are lower in the browser**: about 90 brackets inside each other and 500 operations in a chain, against about 500 and 10,000 for `cairn`, because the browser gives the compiler much less stack. Past them the program gets the usual "nested too deeply" error.
- **Running needs WebAssembly GC** (Chrome 119, Firefox 120, Safari 18.2). Checking and formatting need only workers that load modules (Firefox 114, Safari 15).
- **The editor was tested in Chromium only**; Firefox, Safari, input methods and screen readers haven't been tried.
- **The third size budget**, a typical AI example at 60 KB, waits for Phase 6, when one compiles.
- **`compiler.wasm` isn't run through `wasm-opt`**; the budget has room.

## Known gaps after M2

- **No line wrapping**: a long line stays long, and where to break is the author's.
- **The error corpus isn't formatted**: its programs are wrong on purpose and their expected messages depend on positions.
- **Line ends become `\n`**, except inside a string over several lines, which keeps what it has.
- **No formatting from standard input** yet; the language server (M4) will call the library.
