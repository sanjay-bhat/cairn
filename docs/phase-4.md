# Phase 4 plan: runs everywhere

Phase 3 finished what surrounds the compiler: tests, the formatter, the playground, the language server, editors, the tools for coding agents, and two things that check the work, the fuzzer and the benchmark of models writing Cairn. Every one of them stops at the edge of one file, and every program runs in one place.

Phase 4 takes Cairn past both edges: programs of many files, and the same program in a browser, on a server and on an edge worker.

The roadmap's goal: **a program of several files runs in a browser, in Node and on an edge worker, and a TypeScript project imports a Cairn file.** And, from this phase on, the phase ends with two reports by independent agents: a security audit and a readiness score ([docs/audits/README.md](audits/README.md)).

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Modules across files** | A project is a folder with a `cairn.toml`; a folder under `src/` is a namespace; `using`; three levels of visibility (`private` for the file, nothing for the package, `public` for everyone), with exports to the host named by namespace; only the entry file runs code, and nothing sees it; other files hold constants the compiler works out; test files as guests; the database checks a file against other files' interfaces; `check`, `build`, `run`, `test` and `fmt` work on a project ([decision 0039](decisions/0039-modules-across-files.md)) | A program of three files in two namespaces builds and runs, its tests under `tests/` pass, and a test shows that editing one function's body checks no other file again |
| **M2. What a module shows, and tools across files** | `opaque` types; `cairn check --emit interface` and an `interface` tool in `cairn mcp` ([decision 0040](decisions/0040-what-a-module-shows.md)); `cairn lsp` and `cairn mcp` open a project, so definition, references, rename, completion and holes cross files | A rename of a name used in three files changes all three or refuses; another file can't build an opaque type by any of the ways decision 0040 lists; and a recorded `cairn mcp` session changes one namespace correctly having opened no file of another, only its `interface` |
| **M3. The standard library, written down** | The plain film recommender in Cairn as a project of several files; `docs/stdlib.md`, held to the rule of questions and promises by three tests, with the changes the rule asks of today's library ([decision 0041](decisions/0041-questions-and-promises.md)); the namespaces under `Std`, and `Std.Crypto`'s names (decision 0036); the members models expect (`GroupBy`, `Zip`, `Distinct`, `Chunk`, `Partition`, `CountBy`, `SelectMany`; `Map`, `AndThen`, `OrElse`); tuples, records and enums that sort, which needs a decision record first; `text[i]`, `foreach` over a string, `CodeAt`, `FromCode`, `Runes`, and a half character that can be written and printed ([decision 0042](decisions/0042-a-character-is-a-string.md)) | The recommender gives the answers one of its existing versions gives, every member it uses is on the list, and the list is accepted in a decision record |
| **M4. Small tools for agents** | Each fix marked certain or a guess, and `cairn fix` applying the certain ones across a project; a lost `}` found where it was lost; a `run` tool in `cairn mcp`; a `context` tool and a budget on every `cairn mcp` answer that grows with the project ([decision 0054](decisions/0054-context-is-a-budget.md)); `cairn test` failing a test that leaves buffer memory behind; a GitHub Action that posts `cairn check`'s errors on a pull request, and what the change does to the project's capabilities, interfaces, `Unwrap` sites and holes, with `cairn why Net` for the chain of calls behind a capability ([decision 0045](decisions/0045-ten-features-from-two-researches.md)); `[Deprecated]`; power asserts ([decision 0052](decisions/0052-research-batch-one.md)), and `let ... else` with list patterns ([decision 0056](decisions/0056-let-else-and-list-patterns.md)) | Each is used once on this repository's own Cairn code |
| **M5. Hosts and `async`** | `async` and `await` over the host's promises, by pausing the program's own stack and with no state machines ([decision 0047](decisions/0047-async.md)); every task owned by the nearest `async` call, or by a root, and ended with it, and cancellation that unwinds as `return` does and isn't a panic (decisions 0045 and 0047); streams that are pulled, with `await foreach` and `yield`; async `Main`, top-level `await` and async tests; one loader for the browser, Node, Deno and an edge worker, which refuses at start a program the host can't run; a CI job for each host (headless Chrome and Firefox, Safari on a macOS runner, Node, Deno, `workerd`), since a host is promised only when CI runs on it ([decision 0046](decisions/0046-hosts.md)); a hash for maps and sets seeded for each instance, before M6 lets a server program read from the network. Bun joins when it can wait on a promise; Wasmtime is after v0.1 | One program with an `await` and a stream in it runs unchanged on each host, in CI |
| **M6. Bindings, with `uses` checked** | The compile-time `uses` rule first, with borrowed function parameters read from the signature and `uses Nothing` for a kept function that uses nothing ([decision 0048](decisions/0048-uses-checked-and-the-first-bindings.md)); `extern`, `async extern` and `extern class`, each `extern` with a `uses` clause, naming a module the host hands over or declaring `Ffi`; values checked as they cross, a function handed to JavaScript refused once its call is over, and a binding to an object's member declaring `Ffi` outside the standard library; a corpus program for each way a borrowed function was found to escape in review; `Std.Http` over `fetch`, `Http.Serve` under `Serve`, `Std.Time`, `Std.Random`, `Std.Dom` with canvas and events as streams, and `JsValue` under `Ffi`; a loader that holds only what the module imports; the parts of `Std.Crypto` that hold no key ([decision 0036](decisions/0036-cryptography-from-the-platform.md)); with `Http.Serve`, a server benchmark against the same service in Rust under load, held to 2× Rust's slowest 1% of requests and peak memory ([decision 0064](decisions/0064-memory-at-scale.md)), and reporting throughput, CPU, size and build time beside them; a benchmark of what crossing an `extern` costs ([decision 0065](decisions/0065-lessons-from-rusts-adoption.md)) | A function that fetches without `uses Net` doesn't compile, one that declares it runs in the browser and on a server, and a program that serves answers a request on a server and on an edge worker |
| **M7. npm and TypeScript** | `cairn-lang` on npm, the compiler as WebAssembly with no dependencies and no install script, published by the release workflow with no stored token ([decision 0049](decisions/0049-npm-and-typescript.md)); `npx cairn-lang check`; `cairn build` writing a `.d.ts`, `cairn types`, and a plugin for Vite and Rollup, so a `.crn` file is imported into a TypeScript project with its types; values copied to plain objects and checked on the way in; capabilities and JavaScript modules granted in the build's configuration; a starter for an edge function; `examples/13-shared-rules/`, rules written once and run in the browser and on the server; the compiler's speed from npm measured beside the native one; what crossing into TypeScript costs, timed ([decision 0065](decisions/0065-lessons-from-rusts-adoption.md)) | A TypeScript project imports a Cairn file and its types check, a wrong value passed in is refused with its path, and a build that grants no `Net` fails on a file that uses it |
| **M8. The audits** | The security audit and the readiness score, each by an independent agent; every Critical and High finding fixed with a test; the application confirmed or replaced (decision 0033); every gap the compiler says Phase 4 brings either built or given to a later phase by name; every proposal of the two feature researches validated, its sources read, and given a verdict ([docs/research](research/README.md)) | Both reports are in `docs/audits/`, `scripts/check-audits.py` passes with Phase 4 marked done, no C0301 names Phase 4, and no row of `docs/research/README.md` says "To validate" |

Each milestone ends with an independent review, and what it adds joins the tests.

## Order

M1 is first because every tool built in Phase 3 stops at the edge of one file (decision 0033), and because M2, M3 and the application all need more than one file.

M2 follows it directly: the interface is the same thing M1's database checks against, and the tools only need to be pointed at it.

M3 needs M1 for the application. Its parts that don't need modules (the new list members, sorting tuples and records, indexing a string) can land before it.

M4's tools need nothing from the rest and are small. They fit between larger milestones, as the manager for stuck agents ([decision 0038](decisions/0038-a-manager-for-stuck-agents.md)) did before this plan was written.

**A second round of design came before M5**, on 5 December 2026, once modules were built: decisions [0046](decisions/0046-hosts.md) (hosts), [0047](decisions/0047-async.md) (`async`), [0048](decisions/0048-uses-checked-and-the-first-bindings.md) (`uses` and the first bindings) and [0049](decisions/0049-npm-and-typescript.md) (npm and TypeScript). It was designed after modules and not before, because building modules showed things those designs should know: a file is checked against other files' interfaces, so whether a function parameter is borrowed has to be readable from a signature, and the first draft, which read it from bodies, was changed in review for that reason. Decision 0048 also says where `Std.Db` gets SQLite and Postgres ([decision 0043](decisions/0043-databases.md)), which is built in Phase 5, and decision 0046 places the binding to serve HTTP in M6, which no phase had and both `cairn serve --mcp` (Phase 6) and the framework ([decision 0044](decisions/0044-a-framework-for-ai-services.md)) need.

M5, M6 and M7 then go in order: nothing binds to a host before the program can wait for one, and nothing is packaged for TypeScript before it runs where TypeScript does.

M8 is last by definition.

## Status

| Milestone | Status |
|---|---|
| M1. Modules across files | Built and reviewed: `cairn check`, `build`, `run`, `test` and `fmt` work on a project, with `private`, constants, decision 0039's rules for names and visibility, file and line on every frame of a panic, and a program of several files in `examples/12-shop/` |
| M2. What a module shows, and tools across files | Built and reviewed: `opaque` types, `cairn check --emit interface` and the `interface` tool, and `cairn lsp` and `cairn mcp` opening a project |
| M3. The standard library, written down | Built and reviewed: string indexing (decision 0042), values that sort (decision 0050), the members models expect, the library brought to decision 0041's rule, `docs/stdlib.md` accepted as the list (decision 0051) with three tests, and the film recommender in `apps/films/`, giving the Rust version's answers on every film compared |
| M4. Small tools for agents | Built and reviewed (v0.0.49): fixes marked certain or a guess, and `cairn fix`; a lost `}` found by indentation; power asserts; `cairn test` failing a test that leaves a buffer; `run` and `context` in `cairn mcp`, and a budget on the answers that grow (decision 0054); `[Deprecated]` (decision 0055), tried across a copy of `12-shop` (the repository's own Cairn code has nothing on its way out to mark); `cairn why`, `cairn check --emit reach`, and the GitHub Action in `action/`, which the `reach` workflow runs on this repository's pull requests for `apps/films` and `examples/12-shop`. Built ahead of the plan: the `manager` tool (decision 0038). `let ... else` and list patterns (decision 0056); research batch two validated (decision 0057). |
| M5. Hosts and `async` | Built and reviewed: one loader for every JavaScript host, CI on each (Node 22 and 24, Deno, Bun, `workerd`, Chromium, Firefox, Safari) and the seeded hash (decision 0046); `async` functions and methods, `await` on a call and on a task, `await` of several, an `async` `Main`, statements and tests that wait, and the refusal on a host that can't, lambdas that await, `async` functions as values and `async` methods through an interface (decision 0047); owners and cancellation, `Task.All` with `max:` and `Task.Race` (decisions 0057 and 0059), and streams with `yield`, `await foreach`, `Where`, `Select` and `Take` (decision 0060). The review's fifteen findings are fixed, each with a corpus program |
| M6. Bindings, with `uses` checked | Built and reviewed, and merged on 15 December 2026 ([pull request #61](https://github.com/sanjay-bhat/cairn/pull/61)), after three independent reviews whose findings are fixed. Built: the `uses` check, errors C0261 to C0268 with their fixes ([decision 0061](decisions/0061-the-uses-check-as-built.md)); the module's list of capabilities and the loader, `cairn run` and `cairn test` that hold a program to what they grant ([decision 0063](decisions/0063-what-a-run-is-granted.md)). `extern`'s first cut: checked bindings, numbers, `bool`, `string` and `void` crossing, `[modules]` for files ([decision 0069](decisions/0069-bindings-checked.md)); its second, records, lists, tuples, options, enums and `Result<T, JsError>` ([decision 0070](decisions/0070-extern-compound-values.md)); its third, maps, sets, enums with data, generic records and `Bytes` ([decision 0071](decisions/0071-extern-collections-and-bytes.md)). From decisions 0072 to 0074: the check that finds a `[Tool]` that keeps state (C0295), holes that show their whole goal, printing's new escapes, the spec's examples checked, `type_at`'s expected type, `[Deprecated]` on fields, parameters and cases, `Patch<T>`, `Log` with checked templates (C0296, C0297), its table of events, and records right on every host, with levels, escapes, limits and sampling; `Std.Time` and `Std.Random`, the first namespaces written in Cairn, with a virtual clock and a seeded generator in `cairn test` ([decision 0077](decisions/0077-time-and-randomness.md)); `async extern`, with `signal: true`, a plain function standing where a task-returning one is wanted, `Std.Json` with `[Name]` (C0298, C0299), and `Std.Http`'s requests ([decision 0078](decisions/0078-http-requests-and-serving.md)); `?` that converts an error through the function's own `From`, checked (C0214) and compiled, which chapter 2 had promised since Phase 2; and `Http.Serve`, on Node, Deno, Bun and `workerd`: a pool of instances with a bounded queue behind it, an instance made for each request in a worker, strict request decoding with a cross-site `POST` refused, a panic that ends only its own request, loopback and `no-store` by default, a log record for each request, a clean stop on an interrupt, and a handler that keeps state refused (C0295), as decisions 0072 to 0074 asked before anything served. And the server benchmark against Rust ([bench/serve](../bench/serve/README.md), decision 0064), at 500 requests a second: Cairn's slowest 1% of requests took 0.81 ms against Rust's 0.34 (2.3×, over the bar of 2×) and its process held 204 MB against 3.9 (53×), with TypeScript on the same engine at 0.48 ms and 93 MB. Neither miss is the collector's pauses: the time is the standard library's JavaScript side (its JSON reader, the records it builds, UTF-8 done twice, a log record a request), and the memory is Node's own 53 MB and then 73 KB allocated a request against TypeScript's 18. The pool's and the queue's sizes are set from it: 256 instances, and a queue as long. Measured again the same day, after the loader's JSON reader, arrays and UTF-8 were made cheaper and a buffer made in the middle of an expression stopped waiting for the collector: 0.70 ms against Rust's 0.36 (1.96×, inside the bar) and 197 MB (51×). 128 MB of that is V8's young generation, sized by the machine; started with it capped at 8 MB the service held 101 MB and was no slower ([research M](research/2026-12-12-server-memory.md)). The bar itself then changed ([decision 0079](decisions/0079-the-servers-bars-by-host.md)): on a JavaScript engine Cairn is held to the same service in TypeScript on the same host, 1.25× on the slowest 1% and no more memory, both of which miss today (1.43× and 2.1×, or 1.1× capped); twice Rust's memory and 1.5× its slowest 1% are the target of a native host, to be measured by a spike on Wasmtime after this milestone. Built from that record: `cairn run` passes the cap unless `NODE_OPTIONS` names a size (measured 13 December, `bench/serve/results/2026-12-13.json`: 101 MB against TypeScript's 92, 1.09×, and the slowest 1% at 0.67 ms against 0.49, 1.38×; both still over the bar, the cap having cost no time). Also built: `Json.Read` in one pass (13 December; a request's 168 µs to 158, 101 MB to 96, 1.04× TypeScript's), after measuring showed JSON was under a tenth of a request and the rest spread between serving itself, the log record and the handler's string work. Then the path to a handler (13 December): the request's log record written once its answer has gone, a list from JavaScript checked without defining each item or naming each place, and a body decoded by Node's own check: 158 µs a request to 130, and the record of that evening (`bench/serve/results/2026-12-13b.json`) has the slowest 1% at 0.59 ms against TypeScript's 0.49, 1.22× and inside the bar of 1.25× for the first time; memory 98.3 MB against 93.0, 1.06×, still over. A record's fields, and a map's and a set's items, from JavaScript no longer go to a setter a binding put on `Array.prototype`. A function value that gives a task, awaited where it is called, is a plain call on the caller's stack, as a named function is, and a function the loader makes for one wait is no longer allocated in the engine's old generation; with those the record of 13 December, late (`bench/serve/results/2026-12-13c.json`), was recorded as inside both bars: 1.17× TypeScript's slowest 1% and 0.90× its memory. An independent review the next day found that TypeScript had been run from its source, with 25 MB of Node's type stripper in its process; the bar is now against TypeScript compiled first ([decision 0080](decisions/0080-the-typescript-the-bar-is-against.md)), and the record of 14 December (`bench/serve/results/2026-12-14.json`) has the slowest 1% at 1.22×, inside it, and memory at 1.25× (84 MB against 67), over it. The maintainer put closing that off to Phase 8. The same review's confirmed findings in the loader and the compiler, fifteen, are fixed, fourteen with a test (the journal, 14 December). Streamed answers ([decision 0083](decisions/0083-streamed-answers.md), designed and built 14 December): `Response.Stream`, `Lines` and `Events` on Node, Deno, Bun and `workerd`, `Http.Stream` reading one as bytes, lines or events, and `response.Received()` for tests. Bodies of bytes ([decision 0082](decisions/0082-bodies-of-bytes.md), 14 December): `Body.Bytes`, `Response.Bytes`, `request.Bytes()` and `response.Bytes()`, a request's body text or bytes by its `Content-Type`. `cairn run` hands `SIGINT` and `SIGTERM` sent to it alone on to the program and ends as the program did, and a stop lets the requests in flight finish, for up to 10 seconds ([decision 0084](decisions/0084-a-stop-lets-requests-finish.md), 14 December). Moved after this milestone by the maintainer (14 December): a second `From` on one type, which a second error type does with `.MapErr(...)?` meanwhile. The deploying guide decision 0079 promised, which says to pass the cap `cairn run` passes, is [deploying.md](deploying.md) (14 December). Not built yet: the benchmark on Bun, Deno and `workerd`, and the spike; and, moved to Phase 8 with the memory, `Split` and `Trim` in the module and a cheaper log record. Not yet: anything the misses open, which is the maintainer's to decide; an address off this machine, which needs a way to say TLS stands in front; serving forms; streamed request bodies, not designed; a function that waits, lent to an `async extern`, which [decision 0085](decisions/0085-bindings-fourth-cut.md) allows; and connections never reused after a cancelled call, which waits for the first pooled adapter. The bindings' fourth cut ([decision 0085](decisions/0085-bindings-fourth-cut.md)) is built: `extern class` and its members (C0277), functions lent to JavaScript for a call, `JsValue` with `As<T>()` (C0278), streams from the host, `Std.Crypto`'s keyless part on every host, and `Std.Dom`, driven in each browser and refused elsewhere, with a chat page and its server as examples 13 and 14 |
| M7. npm and TypeScript | Designed (decision 0049); its scope and order settled by [decision 0086](decisions/0086-milestone-7-scope-and-order.md): npm and TypeScript first (checked exports, the `.d.ts` and `cairn types`, the package, the plugin, pinned npm modules, the starter and `examples/15-shared-rules/`, the measurements, publishing), then logs and tracing (`Log.With`, request ids and `traceparent`, the panic's record, the crash trail, `--emit logs` and `--emit wire`), then agent tooling (`cairn init --agent`, the ledger, the `fill` tool); `cairn dev` to Phase 8. In progress: checked exports and handles, the declarations and `cairn types`, the package (`check`, `build`, `run`, `fmt`, `types`, `test`), the plugin for Vite and Rollup, npm packages in `[modules]` pinned by version and integrity, the edge starter (`cairn new edge`), `examples/15-shared-rules/`, and the measurements (the compiler from npm, and what crossing costs, on the benchmarks page) are built. Publishing on npm's registry moved to Phase 8 (Sanjay, 16 December 2026): until then the package is a file of each GitHub release. Logs and tracing are built ([decision 0087](decisions/0087-logs-and-tracing-as-built.md), 18 December): `Log.With` (C0300), a served request's trace from `traceparent` with records carrying `trace_id` and `span_id`, `traceparent` going out only to hosts in `CAIRN_TRACE_TO`, the panic as one `FATAL` record, the crash trail on it and on a 5xx's line, `[log] release`, `cairn check --emit logs` and `--emit wire` (also in `--emit reach`, and in the Action's summary); and `?` in an `async` function now cancels what the function started, as `return` did. Not yet: a failed test's report carrying the trail. Agent tooling is built ([decision 0088](decisions/0088-agent-tooling-as-built.md), 18 December): `cairn init --agent`, which owns one marked block of `AGENTS.md` made from the project, with `--check`, composing the project's own `agents/*.md` and nothing from a dependency; the ledger (`cairn why todo`, `panic`, `Unwrap` and `extern`, `restsOn` in `--emit reach` and the Action, hover and the `interface` tool marking what reaches a hole); and `fill` in `cairn mcp`, candidates tried in a hole's place with tests run granting nothing. With that every part of the milestone is built; its independent review and its pull request are next |
| M8. The audits | At the end |

## What M1 has so far

The first slice: **`cairn check` on a project.**

- **A project is found on disk**: the nearest `cairn.toml` at or above a path, no higher than a folder with a `.git`. `cairn check` with no path, or with a folder, checks the whole project; with a file under its `src/` or `tests/`, that file with the rest in view.
- **A folder is a namespace**, and a file sees its own namespace, the ones it opens with `using`, and any declaration by its full name (`Acme.Orders.Find`), in types and in expressions. Two namespaces can each have a `Line`, and they are two types.
- **The entry file and the files under `tests/` are guests**: they see their namespace, and nothing sees them.
- **Two new errors**: C0239, a name two opened namespaces both have, with each full name offered as a fix; and C0240, a `using` of a namespace the project doesn't have. A name declared in two files of one namespace is C0211.
- **The database checks a file against the others' interfaces.** Editing a function's body, a comment or a test checks no other file again, which a test counts (`editing_a_body_checks_no_other_file_again` in `db.rs`): milestone 1's own test.
- **Inside the compiler, every declaration of a project has its full name**, and each file its own range of offsets, so a span says which file it is in (`project.rs`, `diag::file_base`). Messages show the short name.
- **The corpus has projects** (`tests/corpus/projects/`), and `explain` and the site's search take their examples for C0239 and C0240 from them.

The second slice: **`cairn build` and `cairn run` on a project.**

- **One module for the whole project.** `cairn build` with no path, with the project's folder, or with any file of it builds every file under `src/` into one module, written beside `cairn.toml` and named after the package (`shop.wasm` and `shop.mjs`), or where `-o` says. `cairn run` takes the same paths.
- **Only the entry file's statements run**, and its top-level variables can't be reached from another file's code.
- **An error is reported under the file it is in**, whichever file the command was given.
- **Exports to the host are named by namespace**: a `public` function `Count` in `Shop.Orders` is exported as `Orders.Count`, and one in the root namespace by its own name.
- **A value prints with its type's short name** (`Line(Quantity: 3)`), as a message does. Two types named `Line` in two namespaces print alike.
- **The corpus runs its projects**: a project with a `.stdout` file beside it is run and has to print exactly that (`shop`, `acme`).

The third slice: **`cairn test` on a project.**

- **A project is built once for its tests**, as one program with the files under `tests/` in it, however many of its files are named. `cairn test` in the project's folder runs every test; naming files or folders runs theirs. Each file's tests are reported under that file.
- **A test file is a guest of the namespace its folder mirrors**: `tests/orders/total.crn` calls `Total` from `src/orders/` with no `using`, and two test files can each have a `Fixture`.
- **A test starts from its own file's top-level `let`s, made afresh for it**, and no other file's. A `let` that panics in one test file fails that file's tests only. A test in `main.crn` starts from `main.crn`'s `let`s; its other statements don't run, as in a program of one file.
- **`test` blocks beside the code in `src/` run**, and so do the examples in doc comments, for the files that are named.
- **A failed `Assert` in a function of another file is reported at that file's line** (`"at"` in the JSON output has a `file` then).
- **If any file of the project has an error, no test runs**, and the files with errors are listed as not building, named or not. If the project uses something a later phase compiles, the tests of every file named are skipped, with the file the gap is in.
- **The corpus runs a project's tests**: a project with a `.tests` file beside it has to report exactly that, the times aside (`tested`).

The fourth slice: **`private`, and what the entry file keeps.**

- **`private` is a keyword**, written where `public` can be: on a function, a type, a member, or a top-level `let`. Writing both is an error. In a program of one file it changes nothing.
- **A `private` declaration is its file's own.** Two files of one namespace can each have a `private` `Twice`, and each means its own. Used from another file, by its bare name or in full, it is C0246, which names the file it is private to.
- **A `private` member** (a field, a method, a property, a constructor) can be used only in the file it is written in. An `extend` block in another file is another file.
- **A name the entry file declares, used from another file**, is C0245: it says the entry file has it and that nothing sees the entry file. Before, it was an unknown name.
- **A file's own declaration that hides its namespace's is a warning**, C0250: a `private` one, or one in a test file, with the name of a declaration the namespace offers from another file.
- **What a file offers leaves its `private` parts out**, names aside: changing a private function's signature checks that file again and no other (a test counts it).
- **The editors know the word**: the TextMate and tree-sitter grammars and the Vim, Emacs and Sublime files colour `private` as a modifier, where it was marked as reserved.

The fifth slice: **constants, and only the entry file runs code.**

- **A top-level `let` of one name in a file under `src/` other than `main.crn` is a constant.** It belongs to its namespace like a function: other files use it by its name, in full (`Acme.Limits.Timeout`), or through `using`, and `private` keeps it to its file.
- **The compiler works every constant out**, in whatever order they are written and across files, and writes the value where it is used. Its sums are the program's: an `int` divided rounds towards zero, `%` keeps the left side's sign, a `float`'s `%` is done as `double`s, strings are ordered by UTF-16 code units. The `constants` corpus project prints each constant beside the same sum done when the program runs.
- **A constant is a number, a string or a `bool`.** Its value is literals and other constants, with operators, number conversions (`long(Max)`), `Math.PI` and `Math.E`, and strings with constants inside. Its type is written unless its value is one literal, and always when it is `public` (C0242).
- **What would run is an error outside the entry file** (C0241): a `var`, a `let` of a pattern or with no value, a statement, a call, a list. A `double` joined to a string is one too: its digits are the host's to write. In a test file, `let`s and `var`s are still made afresh for each test, and any other statement is C0241.
- **A constant that needs itself is C0243**, which names the way round; **one whose arithmetic doesn't fit, or divides by zero, is C0244**. Both would have been a panic when run.
- **What a file offers holds each constant's name and type, not its value.** Changing a value checks that file again and no other (a test counts it); the constants are worked out again after every edit, in one step for the project, and what is wrong with one is said in its own file.
- **An entry file's global used from another file is C0245**, like its functions and types, where it was an unknown name.

The sixth slice: **what a signature may name, and what a declaration may be called.**

- **A signature names only types at least as visible as itself** (C0247): a `public` function can't take or give back a type that isn't `public`, and nothing outside a file names one of its `private` types, in parameters and results, a record's fields, an enum's cases, `where` bounds and implemented interfaces. A member is as visible as its word says, and never more than its type; what an interface asks for is as visible as the interface. How far a type is seen is part of what its file offers, so making a type less visible checks the files that use it again (a test). Only a project has the rule: in a program of one file everything is the program's own.
- **Nothing is called after a root namespace** (C0248): the project's own, or `Std`.
- **Nothing has the full name a folder gives** (C0249): a type `Orders` in `Acme` beside `src/orders/` would make `Acme.Orders.Find` mean a member of the type.
- **A function and a type of one namespace can't share a name** (C0211), and C0211 says which file the other declaration is in. Two folders that give one namespace stop the project from loading, as before; the `two-folders` corpus project shows it.
- **The `shop` corpus project broke the rule**: its exported `Count` took a list of a `Line` that wasn't `public`. Its `Line` is `public` now.

The seventh slice: **the rest of the tools, and an example.**

- **A project's panic names each frame's file and line**: `at Total (src/orders/total.crn:2:12)`. The `cairn.lines` section lists the files the code came from, and each entry says which; the source map it travels through `wasm-opt` in lists them as its sources, and the loader reads them. A program of one file has a list of one. A failed test's frames say the same.
- **`cairn fmt` with no path, anywhere inside a project, formats the project's files** under `src/` and `tests/` and nothing else, printing paths as seen from where it was run.
- **A name in a namespace the file doesn't open says so** (C0201, C0202): `the namespace Shop has a Money`, with `using Shop;` as the fix, put after the file's last `using`. Two namespaces that have it are both named.
- **`examples/12-shop/`** is a program of four files in two namespaces, with tests under `tests/`, using `using`, full names, `private`, constants and a `public` record. A test checks, runs and tests every project in `examples/`, and `scripts/check.sh` checks it is listed in the spec.

**The review.** An independent agent reviewed the milestone and tested it for half an hour: three High findings, five Medium, ten Low and some nits, every one reproduced but one. All three High and all five Medium are fixed, each with a test or a corpus project:

- *Two `public` functions with one export name passed `check` and crashed the build* (C0399): one in the entry file and one in the root namespace, or two in test files. A test file's functions are no longer exported, and the first case is a new error, C0251. An internal error is filed under no file.
- *A file's interface left out a type's type parameters and which interface methods have a default body*, so a kept check went stale (`cairn check --watch` showed it). The interface now holds both, and the entry file's global names. A test makes every one-line and one-word deletion to a sample project of five files, 241 edits, and compares every kept check with a fresh one; it fails if either part is taken out again.
- *Checking a project cost files × declarations* in time and memory: 300 files took 6 s and 2.9 GB, and 1,000 files ran past 29 GB. A project's declarations are now collected once after each edit and shared by every file's check: 300 files take 1.1 s and 70 MB, 1,000 files 3.4 s and 343 MB, and a test counts one collection an edit.
- *C0236 never fired in a project's entry file*; it does now.
- *C0239 was raised for types only*; a function, a constant or a constructor two opened namespaces have is C0239 now too, where it was C0202.
- *A full name didn't work in a pattern* (`Acme.Shapes.Kind.Round(r)`); it does, and the `full-names` corpus project runs one.
- *A root namespace named after a standard module* (`name = "math"`) took that module's place; it is refused when the project is loaded.
- *A typed hole listed functions the file can't write*, by internal names; it lists only those it can, by the names it writes.

Of the Low ones: a file can write its own `private` declaration in full; an unknown name suggests the closest one again; messages show short names (one pass over every message, which keeps full names where they are the point); a `private` and a public declaration of one name in one file are C0211, where they were C0250 about the same file; the entry file's and test files' globals that hide a namespace's declaration are C0250; another file's `Main` never runs, and C0235 looks at the entry file's own; C0247 skips type parameters and checks an `extend`'s interfaces; the project loader doesn't follow links, and neither it nor `fmt` goes into a nested project; `cairn test` with no path inside a project tests the project; a one-file project's frames say `src/main.crn`; C0249 says `./` from inside the folder; `cairn run` on a project with no `src/main.crn` says so; a `using` from `src/` of a namespace only `tests/` gives is C0240; and a default value that is one constant compiles.

**Known gaps after the review**, each left on purpose:

- Two files can't each have a `private` member of one name in an `extend` of a shared type: a type's members are one list. That is milestone 2's, with `opaque` (decision 0040), which needs file-own helpers the same way.
- `cairn check --watch` reads the project's files once, when it starts: a new file or folder isn't seen until it is started again.
- `cairn test --format json` names files as `./tests/...`, and the stacks name them `tests/...`.
- `public` on a top-level `let` in the entry file, and `private` on an `extend`, are accepted and mean nothing.
- A default value that does arithmetic on constants (`Base * 2`) is still C0301; one constant alone compiles.

**Left for milestone 2**, and built there: `cairn lsp` and `cairn mcp` opening a project, and `cairn check --emit interface`.

## What M2 has so far

The first slice: **`opaque` types** ([decision 0040](decisions/0040-what-a-module-shows.md)).

- **`opaque` goes before `record`, `enum` or `class`**, after `public` when both are written. It is a word only there, so a variable may still be called `opaque`, and no program that compiled before stops compiling.
- **In its own file the type is ordinary. In every other file what it is made of doesn't exist** (C0252): building one, naming an opaque enum's case, reading or writing a field, `with`, a pattern, and a field used in an `extend` block written in another file. It can still be passed, stored, compared, printed, used as a key, and have its methods and properties called. A test file is another file.
- **A typed hole never offers a hidden field**, nor a member private to another file, as something one step away.
- **Whether a type is opaque is part of what its file offers**, so adding or removing the word checks the files that use the type again; the sample project of the kept-check test has one.
- **The editors know the word** where it is one: both grammars and the Vim, Emacs and Sublime files.
- **Not built, with its phase:** the error for asking a model for a type with an opaque type inside it belongs to Phase 6, where schemas are made.

The second slice: **the printed interface.**

- **`cairn check --emit interface [--public] [file or folder]`** prints what a project's namespaces offer other files: Cairn declarations without bodies, a namespace at a time, with the first paragraph of each doc comment. Nothing `private` is shown, nor an opaque type's fields, cases or constructor. `--public` keeps only what other packages see. The entry file and test files offer nothing.
- **It is made from the same tree as what the database compares**, so it can't say something the compiler doesn't believe. Five corpus projects record theirs (`.interface`, `.interface-public`).
- **`cairn mcp` has it as its tenth tool, `interface`**, limited like the others to the folder the server was started in.

The third slice: **the tools across files.**

- **`cairn lsp` and `cairn mcp` open the project a file belongs to**, the first time they are asked about one of its files: the file is checked with the rest of the project, each other file read from disk (an editor's open files are the editor's text).
- **Definition, references, hover and rename cross files.** The queries written for one file (`ide.rs`) are unchanged: each file is read through a local view of its check (`check/view.rs`), with every full name replaced by the name that file writes and its places moved back into its own text. The database turns each file's answer back into full names and joins them.
- **A rename changes every file or refuses.** It is done on a copy of the project, which must gain no error, and asked from the declaration, the new name must be found in exactly the places that were edited. A name written in full (`Acme.Orders.Find`) is found and renamed by its last part.
- **The done-when holds as tests:** a rename of a name used in three files gives one edit in each, or an error (`db.rs`, `lsp.rs`); another file can't get inside an opaque type by any of the ways tried, bare case names included (`C0252-opaque`); and an `mcp` session reads `Shop.Orders`'s interface, writes new code for the entry file from it, and has it checked against the whole project, having sent no file of that namespace (`mcp.rs`).

**The review.** An independent agent reviewed and tested the milestone: one High finding, six Medium, and four lower. All are fixed, each with a test:

- *A rename could change what the program does and be accepted.* The check counted the places the new name was found, starting from the first edit; a local of the new name with as many uses passed. It now asks from the declaration and compares the places themselves.
- *A bare case name got inside an opaque enum*: `d is Sent`, or `Sent =>` in a `match`, from another file. It is C0252 now, and a `match` on an opaque type that isn't complete is told to end in `_`, where it was offered the cases it can't name.
- *`cairn mcp`'s folder could be left through a project whose `src` was a link.* A project whose `src` or `tests` is a link doesn't load, and the server reads a project only if every file of it is inside its folder.
- *`cairn mcp` missed a file added after it opened the project.* It reads the project's folders again at every question.
- *A name written in full wasn't found* by references, definition or rename. The checker records it now, at its last part.
- *The printed interface* dropped default values (a parameter with one now shows `= ...`), dropped every `extend` block under `--public`, and showed an interface's `private` member.
- *The cost of a question about a name* grew with files × declarations; each file's view is kept until the next edit.
- *The tree-sitter grammar took `opaque` for the word wherever a declaration could start*, so `opaque = 1;` was an error there; a variable of the name is let back in.
- The C0252 message lists the functions that return the type, as decision 0040 said it would.

**Known gaps after M2's build:**

- The first question about a name after an edit still makes a view of every file that writes it, each a copy of the project's declarations. It is kept until the next edit; making it cheaper is for when a project is large enough to notice.

- A constant has no hover, definition or rename: the queries know functions, types, members, cases and locals.
- Completion offers what the file itself can name; it doesn't yet offer the members of a namespace after `Acme.Orders.`.
- One project a server: a file of a second project is checked on its own.
- The language server reads a project's files when the first is opened, and a file added later when it is opened; it doesn't watch the disk for new ones.

## What M3 has so far

The first slice: **strings you can index** ([decision 0042](decisions/0042-a-character-is-a-string.md)).

- `text[i]`, `text.Get(i)`, `CodeAt`, `string.FromCode`, `Runes`, and `foreach` over a string, on the host's own `charCodeAt`, `substring` and `fromCharCode` after Cairn's own check of the index. `text[i] == "("` compares two numbers, and a `foreach` makes no list first.
- **Half a character** is written `"\u{d83d}"`, carried as a segment of its own (a Rust string can't hold one), and prints inside a value as that escape. A constant can't hold one yet (C0241 says why).
- **Single quotes** are C0122, with a fix to double quotes, for a C# character and a JavaScript string alike; both editor grammars read them as a string.
- **The JSON benchmark takes its characters with brackets** now, as the TypeScript one does: 41.7 ms against 66.6 ms with `Slice(i..i + 1)`, from 2.37 to 1.47 times TypeScript's time, on one laptop.

The second slice: **values that sort** ([decision 0050](decisions/0050-values-that-sort.md)), field by field, and an enum by its cases first; `<` and `CompareTo` on them; C0229 and C0204 name the field in the way.

The third slice: **the members models expect, and the rule.** `GroupBy`, `CountBy`, `Distinct`, `Zip`, `SelectMany`, `Chunk` and `Partition` on lists; `Map`, `AndThen` and `OrElse` on `Option` and `Result`; `Get` on lists and buffers; `Math.Log` and `Math.Exp`. Decision 0041's changes: `InsertAt` (with a fix from `Insert`), `Repeat` and buffer lengths below zero as none, a sort that changes its list sorting a copy, `CopyFrom` copying what fits.

The fourth slice: **the list, and the application.**

- **`docs/stdlib.md`** is the list, accepted in [decision 0051](decisions/0051-the-standard-library-list.md). `tests/stdlib.rs` holds the compiler to it: every panic the sources raise is in `check::stdlib::PANICS`, every member called at its edges panics only as that table allows, the page and the checker's table name the same members with the same kinds, and the recommender calls nothing the page doesn't list.
- **The film recommender**, `apps/films/`: the Rust version ported, its data compiled in (Cairn can't read a file until Phase 5) by `tools/export.rs`, which reuses the Rust version's own loading code. Porting it found two bugs in the Rust version's JSON reader, which read no genre, keyword or cast name for any film; they are fixed in [sanjay-bhat/film_recommendation_engine#100](https://github.com/sanjay-bhat/film_recommendation_engine/pull/100), and the Cairn version matches the fixed one. On every eighth film, 601 in all, the two give the same five films in one run of each. On two of them (1784 and 2704) the Rust version's answers change from run to run, so `tests/answers.crn` holds the Cairn version to the other 599.
- **The first research batch** ([decision 0052](decisions/0052-research-batch-one.md)): ten proposals validated, four adopted.

**The review.** An independent agent reviewed and tested the milestone: one High finding, two Medium, and seven lower. All are fixed, or kept as gaps below:

- *A `CompareTo` of the wrong shape made a type sortable*, and the build emitted invalid WebAssembly. Only `public int CompareTo(T other)` is an order now; any other is C0229 or C0204 naming the shape (`C0229-compare-to-of-the-wrong-shape`).
- *The rule's tests could be passed by a panic they couldn't read*: a message the reader found no literal for, a prefix taken the wrong way round, an engine's raw words in the loader. Each now fails the test, and an unknown trap is "a bug in the compiler".
- *The docs said 601 films were held where the test holds 599*: two of them change from run to run in the Rust version itself.
- Two escaped halves next to each other are one character; a literal is keyed by its UTF-16 units in a `match`; `"".Split("")` is `[]`; `OrElse` to a `void` error is allowed.

**Known gaps after M3's build:**

- A constant can't hold half a character on its own (an escaped pair is fine).
- A `using` of a name under `Std` isn't checked (milestone 6).
- `Distinct()` and `ToSet()` in a generic function, on a type that can't be a key, pass the checker and fail to build with no place.
- A type that says `: Comparable<T>` isn't checked to have the `CompareTo` it promises; a wrong one is refused only when building (C0301), as before this milestone.

## What M6 has so far

**The `uses` check** ([decision 0048](decisions/0048-uses-checked-and-the-first-bindings.md), and [decision 0061](decisions/0061-the-uses-check-as-built.md) for what building it settled). `cairn check` holds every call to its caller's `uses` clause, down to the entry file's `uses` line:

- **Errors C0261 to C0268**, each with a corpus program: a capability missing (the fix writes it), a name that isn't a capability, a function that uses more than its type allows, a borrowed function kept (the fix writes `uses Nothing`), an implementation that uses more than its interface, a capability declared and not used (a warning; the fix removes it), a test that needs more than tests are given (the fix writes `[Allow(...)]`), and code with nowhere to declare, which includes `ToString` and `CompareTo`, since the language calls them itself.
- **A function type carries what it uses**, `Func<int> uses Db.Read`, in a parameter, a field, a result, a `let` with a type and inside other types. A capability may have a dot.
- **Borrowed parameters**, read from the signature, so the rule holds across files (`projects/C0261-uses-across-files`).
- **`run/uses.crn`** runs a program under a `uses` line. Its capabilities come from interfaces, since nothing a program can run uses one yet.
- **`extend` on a type the program didn't declare** (decision 0062): `extend int { int Twice() => this * 2; }` adds `3.Twice()`, checked, held to its `uses` clause and compiled (`run/extend-standard-types.crn`). This was the check's one recorded gap; the fuzzer broke a promise through it (seed 28), and it was closed instead of listed. Still open there: a block's interfaces for such a type, and a sibling's bare name inside the block (`this.` reaches it).

**What a run is granted** ([decision 0063](decisions/0063-what-a-run-is-granted.md), chosen by the maintainer: nothing unless the host says so, and JavaScript modules from a list in `cairn.toml`):

- **The module says what it declares**, in a `cairn.uses` section: the entry file's `uses` line, `Main`'s clause and the clauses of exported functions, with a capability a wider one covers left out. Built for tests, it lists what the tests allow themselves.
- **The loader refuses a program its host doesn't grant enough**, before any of it runs: `instantiate({ grant: [...] })`, or `node app.mjs --grant Net,Db`, with exit code 2 and the flag to type. `scripts/test-hosts.mjs` holds every host to it, with `run/uses.crn` run granted and refused.
- **`cairn run` grants nothing by default**: `--grant` (repeated, or a list) and `[run] grant = [...]` in the manifest add up, and a program not granted enough is refused before Node starts, with the command that would run it and, in a project, the manifest's line as it would be (`crates/cairn/tests/grants.rs`, `run/uses-not-granted.crn`).
- **`cairn test` gives the four stand-ins always**, and a test's `[Allow(Net)]` needs `--grant Net` or `[test] grant`. One that isn't granted isn't run: the report names it with the flag, the summary counts it, `--format json` says `"not_run"`, and the run doesn't fail (`projects/grants`).
- **The corpus grants a run with `//@ grant: Db,Clock`**; without it nothing is granted, as for `cairn run`.
- Not yet: the `[modules]` table and `--module`, which come with `extern`.

Known gaps:

- A method of a value the standard library gave back (`response.Json<Repo>()`) is charged nothing: the value has no type until its binding exists.
- The compiler's table says what the library's namespaces use. The library declares its own from Phase 5.
- `cairn build` doesn't compare a project's `[run]` list with what the program declares; the list is read only when the program is run (open in decision 0063).

## `extern`, first cut (decision 0069)

**Built.** An `extern` is checked as a function, with C0270 to C0276 for its attribute, its `uses` clause, `Ffi`, types that can't cross, functions from JavaScript and modules a project doesn't list. Each binding is an import in its module's own namespace, listed in a `cairn.externs` section, and the loader wraps each one: numbers, `bool`, `string` and `void` cross, checked and never converted, and a wrong value or a JavaScript exception stops the program, naming the binding. `cairn run` hands over modules from `[modules]` (files in the project) or `--module`. `run/extern-globals` runs on every host; `projects/bindings` runs a module from a file.

**Second cut** ([decision 0070](decisions/0070-extern-compound-values.md)). Records, lists, tuples, options, enums with no data and `Result`s cross, in a plain form between the module and the loader, which checks each value once from its own properties and builds chapter 7's shapes. `Result<T, JsError>` makes an exception or a wrong value an `Err`. `run/extern-values` runs on every host; `crates/cairn/tests/bindings.rs` holds pollution and a changing getter against the loader.

**Third cut** ([decision 0071](decisions/0071-extern-collections-and-bytes.md)). Maps and sets (a JavaScript `Map` or `Set` where JavaScript compares the key as Cairn does, pairs or items otherwise), enums with data as `{ kind, ...fields }`, generic records, and `Bytes` copied each way. The loader knows a `Map`, a `Set` or a `Uint8Array` by the engine's own getters and reads them with built-ins taken at load, and refuses a key given twice. `run/extern-collections` runs on every host; `bindings.rs` adds a binding that returns a lying `Map` subclass and replaces the built-ins before it returns.

**Next cut.** Maps and sets, enums with data, generic records, `Bytes` copied, functions handed to JavaScript and revoked after the call, `async extern` with `signal:`, `extern class`, `JsValue`, npm packages pinned by version and hash, Node's permission model for `cairn run`.

## From C++ and PHP (decisions 0066 and 0067)

Beside milestone 6, seven small changes adopted from two independent agents' reports, on C++ ([research](research/2026-12-07-cpp.md)) and on PHP and Laravel ([research](research/2026-12-07-php-laravel.md)), each a slip an agent makes today that the compiler doesn't mention:

- An attribute the compiler doesn't know is an error, with the nearest known names as the fix.
- A thrown-away result of a member that changes nothing (`name.Trim();`, `xs.Where(...);`, a `with`) is a warning; `[MustUse("why")]` puts it on a program's own type or function.
- The order of evaluation is in chapter 1 (written down; it was already so), with a corpus program.
- `MapErr` on `Result`.
- A list changed inside its own `foreach` is a warning.
- `"n = " + 5` is an error, with interpolation as the fix (changed from a warning by [decision 0067](decisions/0067-ideas-from-php-and-laravel.md)).
- From PHP and Laravel (decision 0067): a method that implements an interface keeps the interface's parameter names, an error with a certain fix. Today a rename makes `p.Price(cents: 5, qty: 2)` give 25 through the interface and 52 on the record.

**Built**, each with a corpus program: C0290 (`+` between a string and something else, `errors/C0290-joined-not-string`), C0291 (parameter names, with a fix that renames every use, named arguments included; an editor's rename of such a parameter renames the interface's and the other implementations' in the same file), C0292 (unknown attributes), C0293 (thrown-away values and `[MustUse]`), C0294 (a list changed in its own loop), `MapErr` (`run/result-map-err`), and the order of evaluation (`run/evaluation-order`). Nothing outside the corpus relied on `+` with a number; four corpus programs and two projects that did now use interpolation, and `run/lists-nested`, which grows a list in its loop on purpose, now has the warning in its expected output. Not yet: a rename across files of a parameter shared with an interface (a project's rename refuses, since it would break the program).

Later in the phase: `Std.Time` with no bare numbers for time (milestone 6), a warning for arguments that look swapped once its false alarms are counted, and new suppressions and `let _ =` drops listed in the pull-request report. Not started.

## From JavaScript's and Python's security history (decision 0068)

Two independent agents studied the vulnerabilities of JavaScript and npm ([research E](research/2026-12-07-javascript-npm.md)) and of Python and its AI frameworks ([research F](research/2026-12-07-python-ai.md)). Fixed now, each with a test:

- **The loader reads only options passed to it**, and its import objects have no prototype. A polluted `Object.prototype.grant` had made it run a program nothing granted, undoing decision 0063 (`crates/cairn/tests/grants.rs`).
- **Number parsing can't backtrack.** 20,000 digits and a letter took 1.8 s in `double.Parse`; a million now take a moment (`run/parse-long-number`).
- **A constant's text is capped at 64 KB** (C0244). Thirty lines that each doubled a string had made `cairn check` use 24 GB; now the first line past the cap is an error (`projects/C0244-constant-too-long`).
- **Each turn of a `for` loop has its own variable**, changing decision 0019: lambdas made in three turns give 0, 1 and 2, not 3, 3 and 3 (`run/for-loop-turns`). And a default argument is worked out at each call, now written in chapter 1.
- **CI runs no npm install script** but the two named that the editors' tests and the packager need.

Decided for the `extern` boundary, which milestone 6 builds next: values never coerced and each read once, own properties only, `Bytes` copied, an import namespace per capability, decoding limits with no panics, `[modules]` pinned by hash, the loader's built-ins captured, a re-entry rule, Node's permission model for `cairn run`, a strict Content-Security-Policy test.

## After the phase

Cairn's first real library, an unofficial typed client for Stripe's API, is written once Phase 4 lands (decision 0033). It is where Cairn's own generator of clients is built.

## Known gaps at the start

What Phase 3 left, listed in [phase-3.md](phase-3.md#known-gaps-after-m8) and [after M9](phase-3.md#known-gaps-after-m9), still stands. Two of them are now on this phase's list, and the compiler's message for them says so: indexing a string, and `foreach` over a string's characters (M3).

**A file that uses something this phase hasn't built yet has its tests skipped, not failed**: `async`, `await`, `extern`, and those two. `cairn test` says which files it skipped. That hides a failing test in such a file until the gap is closed, which is the price of not failing every `async` example from the phase's first day. M8 doesn't pass while any is left.

## The first round of design, and its review

Decisions 0039 to 0042 were reviewed by an independent agent before they were accepted. It found no reason to change which option was chosen in any of them. Its twenty findings were places where the chosen design was incomplete or wrong in a detail, among them: constants that could run code, the entry file's globals seen from other files, exports to the host that could collide, an `opaque` rule that gave `public` a second meaning, a claim that nothing else in the library panics that several members disproved, and a half character that could be printed but not written. Each is settled in the records as accepted. A second pass found eight more, smaller ones, settled the same way; one of them was put to the maintainer, who chose to add `private`. The journal has both lists.
