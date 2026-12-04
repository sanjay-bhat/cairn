# Phase 4 plan: runs everywhere

Phase 3 finished what surrounds the compiler: tests, the formatter, the playground, the language server, editors, the tools for coding agents, and two things that check the work, the fuzzer and the benchmark of models writing Cairn. Every one of them stops at the edge of one file, and every program runs in one place.

Phase 4 takes Cairn past both edges: programs of many files, and the same program in a browser, on a server and on an edge worker.

The roadmap's goal: **a program of several files runs in a browser, in Node and on an edge worker, and a TypeScript project imports a Cairn file.** And, from this phase on, the phase ends with two reports by independent agents: a security audit and a readiness score ([docs/audits/README.md](audits/README.md)).

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Modules across files** | A project is a folder with a `cairn.toml`; a folder under `src/` is a namespace; `using`; `public` means exported; only the entry file runs code; the database checks a file against other files' interfaces; `check`, `build`, `run`, `test` and `fmt` work on a project ([decision 0039](decisions/0039-modules-across-files.md)) | A program of three files in two namespaces builds and runs, and editing one function's body checks no other file again |
| **M2. What a module shows, and tools across files** | `opaque` types; `cairn check --emit interface` and an `interface` tool in `cairn mcp` ([decision 0040](decisions/0040-what-a-module-shows.md)); `cairn lsp` and `cairn mcp` open a project, so definition, references, rename, completion and holes cross files | A rename of a name used in three files changes all three or refuses; another file can't build an opaque type; an agent works on one namespace having read only the interfaces of the others |
| **M3. The standard library, written down** | The plain film recommender in Cairn as a project of several files; `docs/stdlib.md`, held to the rule of questions and promises by a test ([decision 0041](decisions/0041-questions-and-promises.md)); `Get` beside every `[]`, `InsertAt`; the members models expect (`GroupBy`, `Zip`, `Distinct`, `Chunk`, `Partition`, `CountBy`, `SelectMany`; `Map`, `AndThen`, `OrElse`); tuples, records and enums that sort; `text[i]`, `foreach` over a string, `CodeAt`, `FromCode`, `Runes` ([decision 0042](decisions/0042-a-character-is-a-string.md)) | The recommender gives the answers one of its existing versions gives, every member it uses is on the list, and the list is accepted in a decision record |
| **M4. Small tools for agents** | Each fix marked certain or a guess, and `cairn fix` applying the certain ones across a project; a lost `}` found where it was lost; a `run` tool in `cairn mcp`; `cairn test` failing a test that leaves buffer memory behind; a GitHub Action that posts `cairn check`'s errors on a pull request; `[Deprecated]` | Each is used once on this repository's own Cairn code |
| **M5. Hosts and `async`** | `async` and `await` over the host's promises; one loader for the browser, Node, Deno, Bun and an edge worker; a hash for maps and sets seeded on each run, before any server host ships; whether Wasmtime's GC support is enough to promise it | One program with an `await` in it runs unchanged on each host, in CI |
| **M6. Bindings, with `uses` checked** | The compile-time `uses` rule, no later than the first binding that does I/O; hand-written bindings for `fetch`, the DOM and canvas; a `JsValue` escape hatch; the parts of `Std.Crypto` that hold no key ([decision 0036](decisions/0036-cryptography-from-the-platform.md)) | A function that fetches without `uses Net` doesn't compile, and one that declares it runs in the browser and on a server |
| **M7. npm and TypeScript** | `npx cairn-lang check`; a `.crn` file imported into a TypeScript project with its types; a template for an edge function; one worked example of rules written once and run in the browser and on the server | A TypeScript project imports a Cairn file and its types check |
| **M8. The audits** | The security audit and the readiness score, each by an independent agent; every Critical and High finding fixed with a test; the application confirmed or replaced (decision 0033) | Both reports are in `docs/audits/`, and `scripts/check-audits.py` passes with Phase 4 marked done |

Each milestone ends with an independent review, and what it adds joins the tests.

## Order

M1 is first because every tool built in Phase 3 stops at the edge of one file (decision 0033), and because M2, M3 and the application all need more than one file.

M2 follows it directly: the interface is the same thing M1's database checks against, and the tools only need to be pointed at it.

M3 needs M1 for the application. Its parts that don't need modules (the new list members, sorting tuples and records, indexing a string) can land before it.

M4's tools need nothing from the rest and are small. They fit between larger milestones, as the manager for stuck agents ([decision 0038](decisions/0038-a-manager-for-stuck-agents.md)) did before this plan was written.

**A second round of design comes before M5.** Hosts, `async`, the first I/O bindings with the compile-time `uses` rule, JavaScript interop and the npm package each need a decision record. They are designed after modules are built and not before, because building modules will show things those designs should know: three review passes reshaped the manager's design in a day.

M5, M6 and M7 then go in order: nothing binds to a host before the program can wait for one, and nothing is packaged for TypeScript before it runs where TypeScript does.

M8 is last by definition.

## Status

| Milestone | Status |
|---|---|
| M1. Modules across files | Designed (decision 0039); not started |
| M2. What a module shows, and tools across files | Designed (decision 0040); not started |
| M3. The standard library, written down | The rule and string indexing designed (decisions 0041 and 0042); not started |
| M4. Small tools for agents | Not started. Built ahead of the plan: the `manager` tool (decision 0038) |
| M5. Hosts and `async` | Waits for the second round of design |
| M6. Bindings, with `uses` checked | Waits for the second round of design |
| M7. npm and TypeScript | Waits for the second round of design |
| M8. The audits | At the end |

## After the phase

Cairn's first real library, an unofficial typed client for Stripe's API, is written once Phase 4 lands (decision 0033). It is where Cairn's own generator of clients is built.

## Known gaps at the start

What Phase 3 left, listed in [phase-3.md](phase-3.md#known-gaps-after-m8) and [after M9](phase-3.md#known-gaps-after-m9), still stands. Two of them are now on this phase's list, and the compiler's message for them says so: indexing a string, and `foreach` over a string's characters (M3).
