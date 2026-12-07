# Decision records

Each record states one design decision, the options that were considered and why one won. A record is never edited to say something different: a later record supersedes it and both stay.

| # | Decision | Status |
|---|---|---|
| [0001](0001-focus.md) | Cairn is a general-purpose language for AI development | Accepted |
| [0002](0002-syntax-and-types.md) | C#-style syntax with Rust-style types | Accepted |
| [0003](0003-memory-wasm-gc.md) | Memory is managed by WebAssembly GC | Accepted |
| [0004](0004-generics-across-modules.md) | Generics are instantiated per type, including across modules | Accepted (v0) |
| [0005](0005-permissions.md) | Functions declare the capabilities they use | Accepted (v0) |
| [0006](0006-strings.md) | Strings have UTF-16 semantics and a host-dependent representation | Accepted (v0) |
| [0007](0007-size-budget.md) | Size budget, enforced in CI | Accepted |
| [0008](0008-packages.md) | Packages come from git as source; no registry for v0.1 | Accepted |
| [0009](0009-file-extension.md) | Source files use the `.crn` extension | Accepted |
| [0010](0010-platform-targets.md) | Platform targets; native apps through an embedded runtime | Accepted |
| [0011](0011-target-and-optimisation.md) | WebAssembly as the target, optimised with wasm-opt and tracked by benchmarks | Accepted |
| [0012](0012-editor-support.md) | Editor support through one language server and two grammars | Accepted |
| [0013](0013-code-generation.md) | Code generation writes Wasm directly and checks it before writing a file | Accepted |
| [0014](0014-query-database.md) | A small query database of our own, keyed by file content, and a test corpus beside it | Accepted |
| [0015](0015-printing-and-equality.md) | Values print as the code that makes them, and data compares by value | Accepted |
| [0016](0016-ai-first-tooling.md) | Typed holes, an MCP server, capability budgets, and record and replay | Accepted |
| [0017](0017-setting-class-fields.md) | A constructor sets every field in straight-line code before using `this` | Accepted |
| [0018](0018-standard-library-core.md) | The first standard library: list and string members, number formats, and out-of-range as a panic | Accepted (v0) |
| [0019](0019-closures.md) | A lambda shares the variables it captures, and the list methods that take a function | Accepted (v0) |
| [0020](0020-hashed-collections.md) | `Map`, `Set` and `Deque`: their members, and keys are any type compared by value | Accepted (v0) |
| [0021](0021-math-parsing-and-main.md) | `Math`, `int.Parse` and friends return an Option, and `Main` runs after top-level `let`s | Accepted (v0) |
| [0022](0022-buffers.md) | `Bytes` and `Buffer<T>`: released by the collector or by `Free()`, and seen from JavaScript without a copy | Accepted (v0) |
| [0023](0023-scoped-buffers.md) | Buffers are freed at the end of their block (by the compiler or `using`), views survive memory growth, and large blocks are exact-size | Accepted (v0) |
| [0024](0024-tests.md) | `cairn test`: a fresh copy of the program per test, six `Assert` members, doc examples as tests | Accepted (v0) |
| [0025](0025-formatter.md) | `cairn fmt` works on tokens: it decides white space and keeps the author's line breaks | Accepted (v0) |
| [0026](0026-playground.md) | The playground compiles and runs in the visitor's browser, in a worker, with no server; the size budgets are checked | Accepted (v0) |
| [0027](0027-benchmarks.md) | Benchmarks in Cairn, TypeScript and Rust run in one engine; the 10% guard times the new compiler beside the newest release's; Kotlin/Wasm later | Accepted (v0) |
| [0028](0028-language-server.md) | `cairn lsp` answers from what the checker records as it checks; hand-written protocol layer, whole documents, no new dependencies | Accepted (v0) |
| [0029](0029-editor-packages.md) | Editor support lives in `editors/`: two grammars, thin packages, each tested by running its editor; the ones that couldn't be run are marked untested | Accepted (v0) |
| [0030](0030-code-font.md) | Code is set in JetBrains Mono (open source, SIL Open Font License), with ligatures off | Accepted (v0) |
| [0031](0031-holes-and-mcp-server.md) | Typed holes and `cairn mcp` as built: a hole says its type, the names that have it and the functions that return it; eight tools that take a position as a line and a name; both forms of the protocol | Accepted (v0) |
| [0032](0032-positioning.md) | The line: the language your model writes and your product can safely run; the two aims of 0001 are one; each phase is weighed against it | Accepted (v0) |
| [0033](0033-roadmap-after-phase-3.md) | What proves the line comes sooner: a fuzzer and a benchmark of models writing Cairn close Phase 3, modules open Phase 4, an AI preview follows Phase 5; five editors, not nine; four practices from OCaml; clients for what AI teams depend on, from Cairn's own generator | Accepted (v0) |
| [0034](0034-fuzzer-and-panic-lines.md) | A fuzzer that changes real programs and holds the compiler to five promises; a panic names the file, line and column of every frame, from a table in the module | Accepted (v0) |
| [0035](0035-one-answer-on-what-never-finishes.md) | The checker decides once, after checking, which code never finishes and whether every type is known; the builder reads the answer | Accepted (v0) |
| [0036](0036-cryptography-from-the-platform.md) | Encryption comes from the platform's Web Crypto, behind `Std.Crypto`: keys that can't be printed, no nonce to supply, decryption that is all or nothing; designed now, shipped in Phases 4 and 5 | Accepted (v0) |
| [0037](0037-an-ignored-result-is-a-warning.md) | A `Result` left unused is warning C0238, with `?` offered as the fix where it compiles; an ignored `Option` stays quiet | Accepted (v0) |
| [0038](0038-a-manager-for-stuck-agents.md) | `cairn mcp` marks an error that three edits near it haven't fixed `stuck`, and a `manager` tool hands over everything about it: the fix tried on the agent's file, the meaning, a program that causes it, and the spec section `docs/errors.md` now links each code to | Accepted (v0) |
| [0039](0039-modules-across-files.md) | A project is a folder with a `cairn.toml` and a folder is a namespace: files in one see each other, `using` opens another; three levels of visibility (`private` is the file, nothing is the package, `public` is exported); only the entry file runs code, and nothing sees it; the database checks a file against other files' interfaces | Accepted (v0) |
| [0040](0040-what-a-module-shows.md) | Outside its file, nothing an `opaque` type is made of can be used: no building one, no fields, no patterns; every file has an interface the compiler makes and nobody types, printed on demand and by an `interface` tool for agents | Accepted (v0) |
| [0041](0041-questions-and-promises.md) | How a library function fails is in its name: a question returns an Option or a Result, and only four kinds of promise a programmer writes can panic (a position, arithmetic, `Unwrap`, saying so), besides running out of stack or memory; `Get` beside `[]`; the v0.1 library's list is set by an application built in Cairn | Accepted (v0) |
| [0042](0042-a-character-is-a-string.md) | `text[i]` is a string of one UTF-16 unit, the unit `Length` and `Slice` count on every host; `foreach` walks them; `CodeAt` and `FromCode` for numbers; no `char`; half a pair can be written and printed. Supersedes 0006's rule against indexing | Accepted (v0) |
| [0043](0043-databases.md) | SQLite and Postgres behind one `Db`; queries are SQL in a literal, checked when compiling against the project's migrations, each `{...}` a bound parameter; the host holds the credential and a statement's kind is checked against `uses`; only the tool changes a schema; previews and row caps; a fresh database for each test; built in Phase 5 and after | Accepted (v0) |
| [0044](0044-a-framework-for-ai-services.md) | An official framework for AI services and agents, in its own repository, begun after packages (Phase 8), extracted from the first real application; the standard library keeps what two frameworks would both need | Accepted (v0) |
| [0045](0045-ten-features-from-two-researches.md) | Ten features from two independent researches: durable runs; values from outside tagged by the host, with quarantined extraction checked by the compiler; schemas lowered for each provider; structured concurrency; shadow replay; capabilities a library declares; OpenTelemetry from the capability layer; a pull-request summary of an agent's reach; idempotency keys; statistical evals and simulation testing | Accepted (v0) |
| [0046](0046-hosts.md) | JavaScript hosts for v0.1 (browsers, Node, Deno, edge workers; Bun when it can wait on a promise), each promised only when CI runs on it; one loader that refuses at start what a host can't do; standalone runtimes after v0.1, as components; a hash seeded for each instance; serving HTTP built in milestone 6, under a capability of its own. Amends 0010 and 0043 | Accepted (v0) |
| [0047](0047-async.md) | `await` pauses the program's own stack (JSPI only, no state machines); a task is a promise, owned by the nearest `async` call and ended with it; cancellation unwinds as `return` does and is not a panic, and a panic still ends the program; streams are pulled, made with `yield`, and leaving a loop early cancels the producer. Amends 0045 | Accepted (v0) |
| [0048](0048-uses-checked-and-the-first-bindings.md) | `uses` is checked from milestone 6; a function passed as an argument is borrowed and its caller pays for what it uses, while a function that is kept says what it uses in its type (`uses Nothing` for none); `Serve`; an `extern` always has a `uses` clause, and names a module the host hands over or declares `Ffi`; the first bindings, with events as streams; where `Std.Db` gets its database. Amends 0005 and 0045 | Accepted (v0) |
| [0049](0049-npm-and-typescript.md) | `cairn-lang` on npm carries the compiler as WebAssembly, with no dependencies and no install script; a `.crn` file is imported into TypeScript with generated types, its values copied to plain objects and checked on the way in; capabilities and JavaScript modules granted in the build's configuration | Accepted (v0) |
| [0050](0050-values-that-sort.md) | Tuples, records and enums whose fields all sort can be sorted, compared with `<` and used in `Min` and `Max`, field by field in the order they are declared, and an enum by its cases first; a type that declares `CompareTo` is ordered by it | Accepted (v0) |
| [0051](0051-the-standard-library-list.md) | `docs/stdlib.md` is the v0.1 standard library's list, set by the film recommender in `apps/films/` and held to decision 0041's rule by three tests; `CopyFrom` copies what fits, `Chunk` below 1 counts as 1, `Math.Log` and `Math.Exp` join | Accepted (v0) |
| [0052](0052-research-batch-one.md) | The first ten research proposals validated: power asserts (M4), `is not` binding and list patterns (a record before M5), `dbg` (Phase 8) and `decimal` (before the payments client) adopted; records as JavaScript objects declined for v0.1; JSPI without a fallback kept | Accepted (v0) |
| [0053](0053-emoji-shortcodes.md) | Emojis by name in a string, `"\:frog:"`, with GitHub's gemoji names (MIT); an unknown name is C0123 with the nearest names as fixes | Accepted (v0) |
| [0054](0054-context-is-a-budget.md) | Context is a budget: `context` in `cairn mcp` and bounded answers; a conversation's `context:` budget that clears old tool results, then fails with a typed error unless compaction was asked for; cache markers placed by the adapter, with a warning when a run-time value breaks the cache; tool results cut by their type; code mode moves into Phase 6 | Accepted (v0) |
| [0055](0055-deprecated.md) | `[Deprecated("why", use: "New")]`: every use warns (C0253), `use:` names a declaration beside it and gives a fix, certain when the types match; `[Obsolete]` is C0255 with a fix; always a warning | Accepted (v0) |
| [0056](0056-let-else-and-list-patterns.md) | Rust's `let Some(user) = x else { return ...; };`, chosen over C#'s `is not`; list patterns `[]`, `[first, ..]`, `[.., last]`, whose `..` binds nothing, so a copy is a slice in plain sight; C0124, C0125, C0256, C0257 | Accepted (v0) |
| [0057](0057-research-batch-two.md) | The second fourteen research proposals validated: `Task.All(max:)` (M5), `cairn init --agent` (M7), the primer and `llms.txt` (Phase 4), fuel and capability fakes (Phase 5), cached tests and evals (Phase 7), a `[lints]` profile (Phase 8) adopted; the debugger not; two deferred to M6 | Accepted (v0) |
| [0058](0058-the-home-page-in-few-words.md) | The home page in few words: the landscape first, seven sections of one idea each, the detail behind a click, Camp 4, pebbles and a summit register; a word budget `scripts/check-words.py` checks in CI (hero 45, section 40, page 350) | Accepted (v0) |
| [0059](0059-task-all-race-and-cancelling.md) | `Task.All(inputs, f, max: n)` beside `Task.All(tasks)`; the first `Err` fails a batch and cancels the rest; `Task.Race` gives the first to finish, `Ok` or `Err`; owners made only when a task starts; a cancelled task unwinds as `return`, checked after each `await` | Accepted (v0) |

"Accepted (v0)" means the decision holds for the v0 spec and is expected to be revisited once the compiler exists.
