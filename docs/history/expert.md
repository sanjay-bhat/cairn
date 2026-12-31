# How Cairn got here: the record

This is the history of Cairn's design for experienced developers and coding agents: every decision in the order it was made, what was chosen, what was turned down, what it cost, and where the full record is. It covers 28 November to 2 December 2026, from the first commit to release 0.0.33.

It is written from the repository and nothing else: the [decision records](../decisions/README.md), the [specification](../../spec/README.md), the phase notes ([1](../phase-1.md), [2](../phase-2.md), [3](../phase-3.md)), the [error codes](../errors.md), the commit history of `main` and its merged pull requests. Where those say little, this says so ([what the record doesn't say](#what-the-record-doesnt-say)). A decision record is never edited to say something different, so each link below is to the text as it was accepted.

Other forms of the same history: [for new developers](newbie.md), and [as a story](story.json). On the website, <https://cairnlang.ing/history/> has a search over all of it, and this page as plain Markdown at `/history/expert.md`.

## Summary

- **What Cairn is.** A language for building AI software: C#-style syntax, Rust-style types, a `uses` clause on every function that reaches outside the program, compiled to WebAssembly GC. The compiler is written in Rust. The positioning line, since [decision 0032](../decisions/0032-positioning.md): *the language your model writes and your product can safely run*.
- **How it was built.** Spec and decisions first (Phase 0), then a compiler in milestones, each ending with a review by an agent that had no context from the work. Three phases were built in five days. [Decision 0033](../decisions/0033-roadmap-after-phase-3.md) says plainly that this speed outran validation, and adds a fuzzer and a benchmark of models writing Cairn as the counterweight.
- **Where it stands.** Phase 4 (runs everywhere), its first milestone built. Before it, Phase 3 (tooling), all nine milestones done: the last, a benchmark of models writing Cairn, ran on 3 December. What runs: numbers, strings, functions, records, classes, enums, generics, interfaces, closures, lists, maps, sets, deques and byte buffers shared with JavaScript; `cairn check`, `build`, `run`, `test`, `fmt`, `lsp` and `mcp`; a playground; benchmarks. Since then, Phase 4's first milestone: programs of several files. What doesn't yet: `async`, permissions enforced at run time (Phase 5) and the AI library (Phase 6). The compiler checks those and says which phase compiles them (C0301).
- **The recurring fault.** A program that passes `cairn check` and then fails to build. Reviews found it by hand in every phase; the fuzzer ([0034](../decisions/0034-fuzzer-and-panic-lines.md)) found about eighty-five more shapes of it (about thirty-five while it was built, twenty on other seeds, thirty at full size), and is still not clean at full size.

## Timeline

Dates are the records' and the commits' own. Releases are `0.0.x` pre-releases: until v0.1.0 every merge into `main` cuts one ([CONTRIBUTING.md](../../CONTRIBUTING.md)).

| Date | What happened | Record |
|---|---|---|
| 28 Nov | Phase 0: the spec's seven chapters, ten sample programs, decisions 0001 to 0009 in one commit (`af41770`); 0010 and 0011 (`50a87e4`) and 0012 (`d7a6306`) the same day | [Phase 0](#phase-0-the-spec-and-twelve-decisions) |
| 28 Nov | Phase 1 M1 (lexer, parser, diagnostics, `cairn check`) and M2 (names, types, exhaustiveness) | [Phase 1](#phase-1-the-language-core) |
| 28 to 29 Nov | Three independent reviews of M2, each followed by a fix commit | [Reviews](#independent-reviews) |
| 29 Nov | M3: numeric programs compile to WebAssembly ([0013](../decisions/0013-code-generation.md)); M4: the query database and the test corpus ([0014](../decisions/0014-query-database.md)) | [Phase 1](#phase-1-the-language-core) |
| 30 Nov | Phase 1 merged into `main`. Phase 2 planned. Decisions 0015, 0016 and 0017. M1 (objects) and M2 (generics and interfaces) | [Phase 2](#phase-2-heap-data-on-wasm-gc) |
| 30 Nov | The website becomes an interactive page, is reviewed, and is published at cairnlang.ing; `main` is protected (pull request 9) | [Process](#process-how-the-work-is-governed) |
| 30 Nov to 1 Dec | Phase 2 M3 to M5 and their follow-ups: decisions 0018 to 0023, pull requests 13 to 17. Two Sum and BFS run | [Phase 2](#phase-2-heap-data-on-wasm-gc) |
| 1 Dec | Phase 3 M1 to M7: `cairn test`, `cairn fmt`, the playground, benchmarks, `cairn lsp`, editor packages, typed holes and `cairn mcp`: decisions 0024 to 0031, pull requests 18 to 25 | [Phase 3](#phase-3-tooling) |
| 1 Dec | The line, and the roadmap changed to prove it sooner: decisions 0032 and 0033, pull requests 26 and 27 | [The line](#the-line-and-the-roadmap-after-phase-3) |
| 2 Dec | M8: the fuzzer and panic lines ([0034](../decisions/0034-fuzzer-and-panic-lines.md)), pull request 28, release 0.0.32. Four rounds of full-size fuzzing, pull request 29, release 0.0.33 | [The fuzzer](#0034-a-fuzzer-and-lines-in-panics) |
| 3 Dec | One answer on what never finishes (0035, pull request 30); the History section (31); a security review's fixes and cryptography from the platform (0036, pull request 33, release 0.0.36); an ignored `Result` is a warning (0037, pull request 35, release 0.0.37) | [0035](#0035-one-answer-on-what-never-finishes-and-on-open-types) |
| 3 Dec | M9: five open-weight models through thirty tasks, 480 answers, 98.1% right the first time; four errors made clearer from what they got wrong; an audit and a readiness score at the end of every phase from Phase 4, and a Phase 3 baseline of 28 / 100 | [M9](#m9-a-benchmark-of-models-writing-cairn) |
| 4 Dec | Milestone 9 merged (pull request 37, release 0.0.38), closing Phase 3; Dependabot's three alerts fixed by hand (pull request 38, release 0.0.39). A piece of Phase 4 built early: the manager for stuck coding agents (0038) | [0038](#0038-a-manager-for-stuck-coding-agents) |
| 4 Dec | Phase 4 begins: the manager merged (pull request 39, release 0.0.40); the phase's plan, and its first round of design, decisions 0039 to 0042 | [Phase 4](#phase-4-runs-everywhere) |
| 5 Dec | M2 built: `opaque` types, the printed interface, and the language server and `cairn mcp` across a project's files | [M2](#m2-what-a-module-shows-built) |
| 5 Dec | Decisions 0043 and 0044: SQLite and Postgres behind one `Db` with SQL checked against the migrations, and an official framework for AI services after v0.1 | [0043](#0043-databases) |
| 5 Dec | M1 built: a project of several files checks, builds, runs, tests and formats; `private`, constants, and ten new error codes (C0241 to C0250) | [M1](#m1-modules-across-files-built) |

## Phase 0: the spec and twelve decisions

Phase 0 wrote the language down before any of it was built: [seven spec chapters](../../spec/README.md), ten sample programs (three of them AI programs) that had to agree with the spec, and the decision records. The first commit carries nine records; three more landed the same day. All twelve are dated 28 November 2026.

### 0001: focus

**Chosen.** Cairn is a general-purpose language for AI development in two senses: building AI applications and agents (model calls, tools, structured output), and being a language coding agents write well and whose code can be run safely. Numeric ML work stays in Python.

**Before this.** The first sketch centred on a notebook that runs in the browser. The record moves the notebook to after v0.1 (roadmap Phase 9). That one sentence is all the repository says about the sketch.

**Consequences.** The features that matter most are typed model calls, tools, declared permissions, machine-readable diagnostics and built-in evals. Numeric performance is not a design driver. MoonBit is named as the closest competitor.

**Left open, closed later.** Which of the two aims leads. [0032](#0032-the-line) answers: neither, they are one aim.

Record: [0001](../decisions/0001-focus.md). Spec: [chapter 5, AI building blocks](../../spec/05-ai.md).

### 0002: syntax and types

**Chosen.** C# syntax where C# has a good answer (braces, return type before the name, `record`, `interface`, `async`/`await`, `$"..."`, `=>`, `foreach`, attributes), and Rust's types where C# is weaker: enums that carry data, `match` as an exhaustive expression, no `null` (`Option<T>`, written `T?`), no exceptions (`Result<T, E>` and `?`; a bug traps), `let` immutable and `var` mutable, interfaces with trait semantics and `extend`. `int` is 32-bit and `long` 64-bit; overflow traps.

**Left out of v0.** Class inheritance, operator overloading beyond interfaces, implicit conversions, reflection, `goto`, `unsafe`.

**Rejected.** Rust syntax (less familiar to the audience; lifetimes are pointless with a GC). TypeScript syntax (structural types and unions don't map onto Wasm GC's nominal types). Exceptions beside `Result` (two error models, which agents mix up).

**Why.** C# is what the largest group of typed-language developers reads and what coding agents produce reliably; Rust's enums and `Option` remove classes of bugs and map onto JSON schemas for model output; one model per concept keeps the language small enough for one person to build.

Record: [0002](../decisions/0002-syntax-and-types.md). Spec: [chapter 1](../../spec/01-syntax.md) (and its [differences from C#](../../spec/01-syntax.md#differences-from-c)), [chapter 2](../../spec/02-types.md). The habits it rules out have their own errors with fixes: C0112 (`new`), C0113 (`null`) in [errors.md](../errors.md).

### 0003: memory

**Chosen.** Cairn objects are WebAssembly GC structs and arrays, collected by the host. No collector shipped, no borrow checker, no lifetimes. A second, narrow model for bytes that must be shared without a copy: `Buffer<T>` and `Bytes` in linear memory, `T` a primitive number type.

**Cost.** Browsers older than Chrome and Edge 119, Firefox 120 and Safari 18.2 can't run Cairn and there is no fallback. GC references can't live in linear memory, so Rust interop passes buffers or handles. Wasmtime's Wasm GC support needs checking before it is promised.

Record: [0003](../decisions/0003-memory-wasm-gc.md). Spec: [chapter 7](../../spec/07-runtime.md#mapping-to-webassembly). The buffers were designed later: [0022](#0022-bytes-and-buffers) and [0023](#0023-buffers-freed-by-scope).

### 0004: generics across modules

**Chosen.** Monomorphisation everywhere: generic code is compiled once per concrete type, in the unit that needs it, deduplicated by a hash of the item and its type arguments. `cairn build` is whole-program, which works because packages ship as source ([0008](#0008-packages)).

**Rejected.** Dictionary passing (slower, boxed, a second compilation model), and a mix of the two (two models, two sets of bugs).

**Rules that make duplicate instances harmless.** No mutable statics inside generic items; functions are not comparable with `==`; type identity is structural at the Wasm level. An interface value is the object and a vtable, generated by the unit that declares the implementation.

**Status.** Accepted for v0. Modules across files don't exist yet, so only the single-file case is built ([Phase 2 M2](#phase-2-heap-data-on-wasm-gc)).

Record: [0004](../decisions/0004-generics-across-modules.md). Spec: [generics](../../spec/02-types.md#generics).

### 0005: permissions

**Chosen.** A function that reaches outside the program declares it: `uses Net`, `Llm`, `Fs`, `Env`, `Clock`, `Random`, `Dom`, `Spawn`, `Ffi`. A function with no clause is pure. Six rules: the compiler checks calls; lambdas infer and function types carry their capabilities; the entry point declares the program's maximum and a host that grants less refuses to load it; capabilities become Wasm imports, so a module without `Net` imports no network function; packages declare theirs in the manifest; tools report theirs to the agent loop.

**Why.** Running code an agent wrote, or a dependency nobody reviewed, is normal; a compiler-checked list of what code can touch, enforced by the sandbox, is the strongest protection a language can offer. `Clock` and `Random` are capabilities so that record and replay is exact.

**Open.** Scoped capabilities (`Net("api.example.com")`) and capability polymorphism. [0033](#0033-the-roadmap-after-phase-3) settles the direction of both for Phase 5.

**Status today.** The parser reads `uses` clauses and that is all: the checker has no rule about them yet (a function without `uses` can call one with it), and nothing enforces them at run time. Both are Phase 5. The security review of December 2026 confirmed it by running such a program, and asked that the compile-time rule land no later than the first host function that does I/O. [0032](#0032-the-line) requires every page that shows the line to say so.

Record: [0005](../decisions/0005-permissions.md). Spec: [chapter 3](../../spec/03-permissions.md).

### 0006: strings

**Chosen.** UTF-16 semantics, as in C#, Java and JavaScript. The representation depends on the host: a JS string held as `externref` where JS String Builtins exist, a GC `i16` array elsewhere. No integer indexing of a string.

**Rejected.** UTF-8 everywhere (a transcode on every JavaScript call; `.Length` would surprise the audience). Different semantics per host.

**Still open.** What `Length` and `Slice` count on a non-JavaScript host ([0018](#0018-the-first-standard-library) restates it; it is in the spec's [open questions](../../spec/README.md#open-questions-for-v0)).

Record: [0006](../decisions/0006-strings.md).

### 0007: size budget

**Chosen.** Hello world with its loader: 20 KB compressed, 50 KB not. A typical AI example: 60 KB and 150 KB. The compiler as Wasm: 3 MB and 10 MB. CI fails over budget; raising one needs a new record.

**Why.** "No runtime to ship" is half true: the library, the glue and the compiler still ship, and without a number size grows quietly.

**Enforced since.** [0026](#0026-the-playground): the site's build checks the first and third on every push. The compiler is about 360 KB compressed. The AI example can't be checked until Phase 6 compiles one. The budget is why the compiler has two dependencies and no `salsa`, `serde`, `wasm-bindgen` or LSP library ([0013](#0013-code-generation), [0014](#0014-the-query-database-and-the-corpus), [0026](#0026-the-playground), [0028](#0028-the-language-server)).

Record: [0007](../decisions/0007-size-budget.md).

### 0008: packages

**Chosen.** Packages come from git as source at a tagged commit, as Go modules do. `cairn.toml` names dependencies and capabilities; `cairn.lock` pins commits and records capabilities, and an upgrade that adds one fails until approved. No registry for v0.1. `cairn publish --npm` produces Wasm, glue and `.d.ts`.

**Why.** npm and Cargo understand neither Cairn's types nor its capabilities; a registry means security, squatting and uptime; npm is the fastest route to TypeScript developers.

**Status.** Not built (Phase 8). [0033](#0033-the-roadmap-after-phase-3) pulls the npm route forward to Phase 4.

Record: [0008](../decisions/0008-packages.md). Spec: [chapter 6](../../spec/06-modules-and-packages.md).

### 0009: file extension

**Chosen.** `.crn`. Rejected: `.cairn` (long) and `.cn` (a country's internet domain). GitHub highlights `.crn` as C# until Linguist has a Cairn grammar.

Record: [0009](../decisions/0009-file-extension.md).

### 0010: platform targets

**Chosen.** Browser natively; desktop through Node, Deno or Bun; phones through a web view at v0.1 and, in Phase 13, Cairn modules inside SwiftUI and Jetpack Compose apps run by an embedded Wasm runtime. No second compiler backend. Apple TV and watches are not planned.

**Rejected for native apps.** A native backend through LLVM (a second compiler to keep in step) and web view only (already available).

**Risks recorded.** Wasm GC in embeddable runtimes is still maturing; iOS forbids JIT.

Record: [0010](../decisions/0010-platform-targets.md).

### 0011: target and optimisation

**Chosen.** WebAssembly GC is the only target for v0.1. Every build runs Binaryen's `wasm-opt` after Cairn's own code generation. A benchmark suite runs in CI from Phase 3; a result more than 10% slower than the previous release fails.

**Rejected.** Native code through LLVM (a very large compiler, no browser, no sandbox). Compiling to JavaScript (no real integers, permissions can't be enforced as strongly); kept as a possible second backend. An own bytecode VM (slow, and a VM to ship).

**Why.** The sandbox is what makes `uses` enforceable: a module without network imports can't reach the network. One backend covers browser, server and edge. AI workloads wait on models and networks, so the gap to native rarely matters.

**As built.** [0027](#0027-benchmarks): three languages, not four, and the guard compares side by side.

Record: [0011](../decisions/0011-target-and-optimisation.md).

### 0012: editor support

**Chosen.** One language server (`cairn lsp`) and two grammars (TextMate and tree-sitter), with a thin package per editor, for nine editors.

**As built.** [0028](#0028-the-language-server) and [0029](#0029-editor-packages); [0033](#0033-the-roadmap-after-phase-3) changes Phase 3's goal from nine editors to five tested ones.

Record: [0012](../decisions/0012-editor-support.md).

## Phase 1: the language core

Four milestones on the `phase-1` branch, 28 to 29 November, merged into `main` on 30 November (`6122f1c`). Plan and gaps: [phase-1.md](../phase-1.md).

| Milestone | Delivered |
|---|---|
| M1 | Lexer, parser and syntax tree for the whole v0 grammar; diagnostics as text and JSON; `cairn check` |
| M2 | Name resolution, type checking, exhaustiveness with a fix that inserts the missing cases |
| M3 | Wasm for numbers, booleans, functions, locals and control flow; `cairn build` and `cairn run`; `wasm-opt` when installed |
| M4 | The query database, `cairn check --watch`, and a test corpus of more than 80 programs |

**A scope correction.** The roadmap said Phase 1 was done when Two Sum ran. Two Sum needs `List` and `Map`, which are heap data, so the target moved to Phase 2 and Phase 1 ran scalar programs ([phase-1.md](../phase-1.md#a-scope-correction)).

### 0013: code generation

**Chosen.** The compiler encodes Wasm itself with `wasm-encoder`, straight from the syntax tree and the types the checker recorded (`check::Analysis`); no intermediate representation. Every module is validated with `wasmparser` before it is written; invalid output is an internal error (C0399), never a file that fails later. Strings are JS strings through JS String Builtins, with JavaScript fallbacks in the loader. `cairn build` writes `<name>.wasm` and a loader `<name>.mjs`. A panic prints the Cairn functions on the stack and exits with 101. Code that needs a later phase is error C0301, once per piece of code, not a crash.

**Rejected.** Binaryen as the backend (a large C++ dependency against a 3 MB budget; it stays the optional optimiser). Writing WAT text and assembling it.

**Overflow.** `int` arithmetic is done in 64 bits and checked to fit; `long` addition and subtraction check sign bits; `long` multiplication checks `(a * b) / b == a`.

**Expected an IR in Phase 2.** It didn't arrive: Phase 2 kept reading the checker's types and compiles generics by substituting type arguments ([phase-2.md](../phase-2.md#how-its-built)).

Record: [0013](../decisions/0013-code-generation.md). Spec: [chapter 7](../../spec/07-runtime.md).

### 0014: the query database and the corpus

**Chosen.** Every caller goes through `cairn_compiler::db::Database`: set a file's text, ask for `parse`, `analysis`, `diagnostics`, `outline` or `build`. Results are keyed by the file's content, not its path; the 16 most recent texts are kept, so undoing an edit costs nothing. `cairn check --watch` polls four times a second.

**Rejected.** `salsa` (nothing for it to track with one input per file, a dozen dependencies, an API still changing). A disk cache (saves milliseconds, adds invalidation bugs). No cache (the language server would re-check on every keystroke).

**The corpus.** `tests/corpus/`, after rustc's `tests/ui`: `errors/` (at least one program per error code, named after it), `run/` (programs with expected output), `valid/` (no errors, waits for a later phase), `perf/`. Expected files are `.stderr`, `.stdout` and `.fixed`; `CAIRN_BLESS=1` rewrites them and the diff is reviewed like code.

**What writing it found.** Seven compiler problems, listed in the record, among them "`Area` takes 2 arguments, found 2" for a misspelt named argument.

Record: [0014](../decisions/0014-query-database.md). Guide: [tests/corpus/README.md](../../tests/corpus/README.md).

### Independent reviews

From M2 on, every milestone ends with a review by an agent that has no context from the work ([AGENTS.md](../../AGENTS.md#workflow)). M2 was reviewed three times (`08cb4d7`, `b14879a`, `4af467f`), M3 twice. What each found and what was left on purpose is in each phase note's "Known gaps" sections. The reviews are the reason for most `fix:` commits in the history, and their recurring finding is the reason for [0034](#0034-a-fuzzer-and-lines-in-panics).

## Process: how the work is governed

The rules changed several times in three days, and the commit subjects record each change:

| Date | Rule | Commit |
|---|---|---|
| 28 Nov | A branch per phase and a release policy; CI on every branch, CodeQL, Dependabot; code owner review for `main` | `d7a6306`, `72787f9`, `a1b78b3` |
| 29 Nov | Every pull request needs the code owner's approval, phase branches included | `e1ce6d1` |
| 29 Nov | Agents open pull requests as the `cairn-claude-agent` GitHub App, since GitHub lets nobody approve their own | `60906ef` |
| 29 Nov | Milestone pull requests into phase branches merge without the approval | `584bd16` |
| 30 Nov | GitHub enforces no rules while Cairn is being built out | `c06b068` |
| 30 Nov | The site is published to Cloudflare at cairnlang.ing, and `main` needs an approved pull request (pull request 9) | `e1ddbcb` |

The last is the rule today: nothing reaches `main` except a pull request the maintainer approves with CI passing, nobody can bypass it, phase branches are free, and every merge into `main` cuts a release and deploys the site ([AGENTS.md](../../AGENTS.md#workflow)). The commit subjects say what changed and not why; the reasons for the two loosenings are not recorded.

**The website** grew beside the compiler: an interactive home page with Two Sum in C#, Rust and Cairn (`ff36b03`, 30 Nov); an independent review against bun.com the same day, whose first five items were done at once ([site-review.md](../site-review.md)); a landscape computed by a Cairn program running in the visitor's browser (pull requests 10 and 11); the logo on every page (12). Everything the page shows about the compiler comes from running it during the build.

## Phase 2: heap data on Wasm GC

Five milestones on `phase-2`, 30 November to 1 December, pull requests 13 to 17. The goal: Two Sum, BFS on a grid and a linked list run, and bytes reach JavaScript without a copy. Plan and gaps: [phase-2.md](../phase-2.md).

| Milestone | Delivered | Decisions |
|---|---|---|
| M1 | Records, classes, enums with data and tuples as GC structs; patterns; `==` and printing | 0015, 0017 |
| M2 | Generics compiled per type, `where` bounds, interfaces with default methods, `extend`, interface values | 0004 as built |
| M3 | `Option`, `Result`, `?`, `??`, `?.`; `List<T>`; string methods; number formats | 0018 |
| M4 | Lambdas, functions as values, list methods that take a function, `Map`, `Set`, `Deque` | 0019, 0020 |
| after M4 | Known gaps closed: `Math`, parsing, `Main` beside top-level `let`s (pull request 15) | 0021 |
| M5 | `Bytes` and `Buffer<T>` in linear memory, viewed from JavaScript without a copy | 0022, 0023 |

### 0015: printing and equality

**Chosen.** A value prints as the Cairn code that would make it, with field names: `Point(X: 1, Y: 2)`, `Some(9)`, `[1, 2, 3]`. Strings are quoted inside a value and bare on their own. `==` compares data by value (records, enum cases, tuples, `Option`, `Result`, `List`, `Map`, `Set`) and classes by identity. Functions can't be compared.

**Rejected.** Positional printing (which value is which?). C# style `Point { X = 1 }` (not valid Cairn; strings unquoted). Value equality for everything (two objects that change independently could be equal now and not later).

**Why.** Output that can be pasted back is the easiest to read for people and agents; it is also what later makes expect tests cheap ([0033](#0033-the-roadmap-after-phase-3)).

**Gap accepted later.** `Set[1, 2]`, `Deque[1, 2]` and `Bytes[1, 2]` print as something that isn't a literal ([0020](#0020-map-set-and-deque), [0022](#0022-bytes-and-buffers)).

Record: [0015](../decisions/0015-printing-and-equality.md). Spec: [equality and printing](../../spec/02-types.md#equality-and-printing).

### 0016: AI-first tooling

Dated 30 November, in the middle of Phase 2. It is the first record that designs for coding agents as users of the toolchain, on four observations: an agent plans first and fills in second; it can't see the editor; an AI program spends money on every model call; and it gives a different answer each run.

**Chosen, four features.**

1. **Typed holes** (Phase 3): `todo()` fits anywhere, and the compiler says what type is needed and what in scope has it.
2. **`cairn mcp`** (Phase 3): a Model Context Protocol server answering from the same database as the language server.
3. **Budgets on capabilities** (Phase 5): the grant carries the limit; going past it returns a typed `BudgetExceeded`, not a crash. Functions still declare only what they use.
4. **Record and replay** (Phase 5): every source of difference between runs already goes through a capability, so the host can record each call and replay the run exactly, at no cost.

**Considered and not chosen then.** Contracts with generated property tests, `cairn explain` as a command, snapshot assertions, doc examples as tests. Two came back: doc examples are tests in [0024](#0024-cairn-test), and `explain` is a tool of the MCP server in [0031](#0031-typed-holes-and-cairn-mcp-as-built).

**As built.** [0031](#0031-typed-holes-and-cairn-mcp-as-built) differs from this record's example in one way: a `let` with an untyped hole is accepted without inferring its type from later use.

Record: [0016](../decisions/0016-ai-first-tooling.md). Spec: [budgets](../../spec/03-permissions.md#budgets), [record and replay](../../spec/03-permissions.md#record-and-replay), [for coding agents](../../spec/05-ai.md#for-coding-agents).

### 0017: setting class fields

**Chosen.** A constructor sets every field without an initialiser by an assignment written directly in its body (not inside an `if`, loop, `match`, lambda or block), before any `return` and before `this` is used for anything else. One constructor per class. Breaking the rule is C0232.

**Rejected.** The every-path rule of C# structs and Swift (needs flow analysis; errors are harder to act on). Requiring an initialiser on every field (no sensible placeholder for some types).

**Why.** It closes the only way a Cairn program could see a null, with a rule that fits in a sentence. `if` is an expression, so `label = if (vip) "VIP" else name;` covers the main case the stricter rule gives up.

Record: [0017](../decisions/0017-setting-class-fields.md).

### 0018: the first standard library

**Chosen.** The members of `List<T>` and `string` written down, with C#'s names where C# has one. Number formats `F2`, `N2`, `D5`, `X` (others are C0233). Out of range is a panic: `list[i]` returns a `T`. `First()`, `Last()`, `RemoveLast()` and `IndexOf()` return an Option because "nothing there" is an ordinary answer. An unknown member is C0203, with a fix for near misses and for the other collection's word (`xs.Length` to `xs.Count`).

**Why.** Before this the checker accepted any member name on a list or a string. `check/stdlib.rs` is now the one list the checker and the compiler share.

**Known weakness.** Indexing panics and `Get` returns an option with no rule stated; [0033](#0033-the-roadmap-after-phase-3) asks for one naming rule for what can fail.

Record: [0018](../decisions/0018-standard-library-core.md). Spec: [lists and strings](../../spec/02-types.md#lists-and-strings).

### 0019: closures

**Chosen.** A lambda and the code around it share a captured `var`, as in C#, JavaScript, Kotlin and Swift. Only a `var` some lambda mentions is boxed. The list methods that take a function: `Where`, `Select`, `Any`, `All`, `Find`, `Fold`, `Sort` and others; a program that writes `Map`, `Filter` or `Reduce` gets a fix.

**Rejected.** Captured variables that can't be assigned, as in Java (`items.ForEach(x => total += x)` would be an error). Capture by copy, as in C++ `[=]` and Rust `move` (silently different from C#).

Record: [0019](../decisions/0019-closures.md). Example: [tests/corpus/run/closures.crn](../../tests/corpus/run/closures.crn).

### 0020: Map, Set and Deque

**Chosen.** Keys are any type `==` compares by value all the way down; the compiler generates the hash to match, and nothing has to be declared. A class, a list, a map, a set or a function as a key is C0229. Maps and sets keep insertion order (an array of entries plus an index, as Python and V8 do). `map[key]` panics on a missing key; `Get` returns an option.

**Why.** A hand-written hash that disagrees with `==` is a classic bug that an agent can't see in review. Insertion order makes output and tests repeatable, which record and replay needs.

**With this, Phase 2's goal is met:** Two Sum and the BFS example run (`7bede4c`).

Record: [0020](../decisions/0020-hashed-collections.md). Spec: [maps, sets and deques](../../spec/02-types.md#maps-sets-and-deques). Examples: [02-two-sum.crn](../../examples/02-two-sum.crn), [04-bfs-grid.crn](../../examples/04-bfs-grid.crn).

### 0021: Math, parsing and Main

**Chosen.** `Math` has two constants and eight functions. `int.Parse`, `long.Parse` and `double.Parse` return an Option and are strict (`int.Parse(" 1")` is `None`). When a file has a `Main` and its top-level statements are all `let`s and `var`s, those are globals and `Main` runs after them; otherwise the statements are the program, with warning C0235. A statement that calls a function reading a `let` further down gets warning C0236.

**Why an Option.** Cairn has neither exceptions nor `out`, so neither of C#'s forms fits.

Record: [0021](../decisions/0021-math-parsing-and-main.md).

### 0022: Bytes and buffers

**Chosen.** `Buffer<T>` is a fixed number of `T`s in linear memory; `Bytes` is `Buffer<byte>`. Released by the collector (through a `FinalizationRegistry` in the loader), or now by `Free()`. A freed buffer has length 0, so every access fails its bounds check: no dangling pointer. The loader exports `view` (a typed array on the same memory) and `newBytes`.

**Rejected.** Automatic only (a 100 MB buffer looks like a 12-byte object to the collector). `Free()` only, as in C (the forgotten `Free()` is the mistake people and agents make).

Record: [0022](../decisions/0022-buffers.md). Spec: [bytes and buffers](../../spec/02-types.md#bytes-and-buffers).

### 0023: buffers freed by scope

Dated the same day as 0022, and written because 0022 "shipped with three limits, all found on the first day".

**Chosen.** The compiler frees a buffer at the end of its block where it can see that is safe (the `let` makes a new buffer and the block only indexes, measures, loops over, compares or prints it). `using let` says so for the rest (C0237 polices its form). A view stays attached when memory grows, where the engine supports resizable buffers; `live()` is the fallback. Blocks over 64 KB are exact size, and a buffer can be just under 4 GB.

**Why.** Scope is the only prompt release there is: finalizers can't run inside a loop, and reference counting would cost every assignment. A wrong `using` is safe here, because a freed buffer panics and doesn't corrupt.

Record: [0023](../decisions/0023-scoped-buffers.md). Notes: [phase-2.md](../phase-2.md#buffers-after-m5).

## Phase 3: tooling

Planned as seven milestones on 1 December (`758820d`); [0033](#0033-the-roadmap-after-phase-3) added two. Pull requests 18 to 25, 28, 29 and 37. Plan and gaps: [phase-3.md](../phase-3.md).

| Milestone | Delivered | Decision | Pull request |
|---|---|---|---|
| M1 | `cairn test`, `Assert`, doc examples as tests | 0024 | 18 |
| M2 | `cairn fmt` | 0025 | 19 |
| M3 | The playground; size budgets checked | 0026 | 20 |
| M7 | Benchmarks and the 10% guard | 0027 | 22 |
| M4 | `cairn lsp` | 0028 | 23 |
| M5 | Two grammars and editor packages; the code font | 0029, 0030 | 24 |
| M6 | Typed holes and `cairn mcp` | 0031 | 25 |
| M8 | The fuzzer; lines in panics | 0034 | 28, 29 |
| M9 | A benchmark of models writing Cairn | 0033 | 37 |

### 0024: cairn test

**Chosen.** Each test gets a fresh instance of the program: its top-level `let`s run, then the test. The program's own statements and `Main` don't run. `Assert` has six members (`Equal`, `NotEqual`, `True`, `False`, `Near`, `Fail`). Code fenced in a `///` comment runs as a test. A failure shows both values, printed as [0015](#0015-printing-and-equality) prints them, with the place; `--format json` gives the same as data.

**Why.** Shared state is the commonest cause of tests that pass alone and fail together, and instantiating a module costs under a millisecond. The reader of a test report is often a coding agent.

**What the review found.** The runner trusting what tests said: separator characters in a panic message moved results onto the wrong tests, so two failing tests were reported as passed ([phase-3.md](../phase-3.md#what-m1-adds)).

Record: [0024](../decisions/0024-tests.md).

### 0025: cairn fmt

**Chosen.** The formatter works on tokens: it keeps every token and comment and decides the white space between them. It keeps the author's line breaks. No options. It checks its own work: the output's tokens must be the input's, or the file is left alone with an internal error.

**Rejected.** Printing from the syntax tree, as Prettier, rustfmt and Gleam do (the best result, but a mistake changes or loses code; "worth doing later, behind the same command"). Indentation only.

**Why.** A formatter's first job is to be safe on everything, every time, and one that changes only white space can't change meaning by construction. It also formats code that doesn't parse, which is what format-on-save meets most.

Record: [0025](../decisions/0025-formatter.md).

### 0026: the playground

**Chosen.** The compiler is built to `compiler.wasm` (`crates/cairn-wasm`, plain exported functions, hand-written JavaScript) and runs in a worker in the visitor's browser. No server; nothing is sent anywhere. A program that runs past five seconds or prints past 200,000 characters is stopped by ending the worker.

**Rejected.** A server that compiles and runs (cost, sandboxing, and the visitor's code leaves their computer). The page's own thread (a loop freezes the tab). `wasm-bindgen` (two more tools for an interface of four functions).

**Consequence.** The browser's stack is smaller, so the nesting limits are lower there (about 90 brackets against about 500): the one place the playground and `cairn check` can disagree.

Record: [0026](../decisions/0026-playground.md). Code: `site/play/`, tested by `scripts/test-playground.mjs`.

### 0027: benchmarks

**Chosen.** Four benchmarks (grid search, JSON parsing, prompt handling, start-up), each in Cairn, TypeScript and Rust, all run in one Node. Answers have to agree before anything is timed. The guard builds the benchmarks with the new compiler and with the newest release's and times both in the same run; more than 10% slower, three times in a row, fails. A commit line `Bench-slower(<benchmark>): <why>` turns one failure into a warning.

**Rejected.** Stored times (CI machines differ by more than 10% run to run). A stored ratio to TypeScript (still moves with the CPU).

**Changed from 0011.** Kotlin/Wasm is left for later (the maintainer's choice, 1 December).

**First numbers** (an Intel laptop, Node 24, no `wasm-opt`): against TypeScript, Cairn takes about 1.1 times as long on the grid search, 1.2 on prompts and 2.4 on parsing, where each character is a host call for a one-character string. Current numbers are on <https://cairnlang.ing/bench/>, measured again every time the site is built.

Record: [0027](../decisions/0027-benchmarks.md). Code: `bench/`, `scripts/bench.mjs`.

### 0028: the language server

**Chosen.** The checker records, as it checks, where each local is declared and what each bare name means; `ide.rs` in the compiler answers from that. `cairn lsp` is a thin layer with hand-written JSON (about 350 lines) and whole-document sync. A rename is applied to a copy, re-checked, and refused if any name changed meaning.

**Rejected.** A second name-resolution pass for the editor (two sets of scoping rules that would drift). `tower-lsp` or `lsp-server` with `serde` (dozens of dependencies for a compiler with two). Incremental document sync (an off-by-one corrupts every later answer).

**Why `ide.rs` is in the compiler.** So the MCP server and the playground can ask the same questions.

Record: [0028](../decisions/0028-language-server.md).

### 0029: editor packages

**Chosen.** Everything in `editors/` in the main repository; two grammars each kept in one place, with generated copies checked in CI; thin packages. "Tested" means the real editor was started and asked what it shows. The website's recordings are made from the real editors. Packages that couldn't be run are marked untested in the files and in the table people read first.

**Outcome against 0012.** Five editors verified (VS Code, Neovim, Emacs, Vim, Helix), not nine. Zed and Sublime Text are untested drafts; JetBrains has instructions; Visual Studio has highlighting only.

**What running real editors found.** Emacs was showing hovers as raw Markdown, because the server sent Markdown to an editor that had asked for plain text.

Record: [0029](../decisions/0029-editor-packages.md). Table: [editors/README.md](../../editors/README.md).

### 0030: the code font

**Chosen.** Code on everything Cairn publishes is set in JetBrains Mono, with ligatures off so that what a reader copies is what they saw. The licence was read first (SIL Open Font License 1.1), with a look-alike as the fallback if it had been restricted.

Record: [0030](../decisions/0030-code-font.md).

### 0031: typed holes and cairn mcp, as built

**Holes.** `todo()` takes the type wanted where it stands, so the code around it is checked and compiled as ordinary code. Warning C0231 names the type, the names in scope that could stand there, what is one step away (`Some(item)`, `item.Price`) and the functions that return one; in JSON the same facts are a `hole` field. An untyped hole is still accepted (`let path = todo();`); three places need the type written (C0234). A program with holes builds and runs; reaching one panics with "not written yet".

**A change of design inside the milestone.** The first version treated a hole as `panic` is treated, a value that never arrives. The review found a dozen everyday shapes (`Some(todo())`, `[todo(), 1]`, `-todo()`) that then checked but didn't build.

**The server.** Eight tools (`check`, `type_at`, `definition`, `references`, `outline`, `docs`, `test`, `explain`). A position is a line with a column or a name, because agents count columns badly. Only `.crn` files are read. `explain` is built from [errors.md](../errors.md) and the corpus, so it can't describe an error the compiler no longer gives. Both forms of the protocol are spoken (the `initialize` form and revision 2026-07-28).

**Open.** No published MCP client has been run against it; M9 will.

Record: [0031](../decisions/0031-holes-and-mcp-server.md). Guide: [agents.md](../agents.md).

## The line, and the roadmap after Phase 3

### 0032: the line

**Chosen.** Cairn's positioning is one line: *the language your model writes and your product can safely run*. The two aims of [0001](#0001-focus) are one aim seen from two sides. Each phase is weighed against it. The line is never shown without what runs today, because its second half is a promise the language doesn't keep until permissions are enforced in Phase 5.

**The reasoning.** A language can't aim at being noticed; it can aim at being depended on. Go, Swift and Kotlin each solved a problem their sponsor had. The problems AI companies have that Python and TypeScript handle badly are three: running model-written code safely, reproducing what an agent did, and code a model writes correctly the first time. A library can offer typed model calls; it can't retrofit safe execution or exact replay, because both need every side effect to go through one place.

Record: [0032](../decisions/0032-positioning.md).

### 0033: the roadmap after Phase 3

Read against the line, the roadmap had three weaknesses: nothing measured "your model writes"; everything that makes Cairn different arrived in Phases 5 to 7; and speed had outrun validation. An independent agent proposed about sixty additions; the maintainer accepted nine changes. No phase was removed or reordered.

**The changes.**

- Phase 3 gains M8 (a fuzzer, lines in panics) and M9 (a public benchmark of models writing Cairn, run by hand before each release).
- Phase 3's goal is five editors, not nine.
- Phase 4 starts with multi-file modules, and takes two practices from OCaml: a type that hides what it is made of, and a generated public interface per module. It also gains a written v0.1 standard library with one naming rule for what can fail, and the compiler on npm.
- The `.d.ts` importer moves to after v0.1.
- An application is built in Cairn (first choice: the maintainer's film recommendation engine), and the first library is a typed client for a payments API, run against test mode only.
- Phase 5 is designed as one layer (grants, budgets, recording, tracing) with `Secret<T>`, and ends with an AI preview whose first demonstration is an agent that cannot delete production: a grant names what may be done, not only where.
- Clients come from Cairn's own generator: GitHub, Postgres and email next.
- Phases 6 and 7 gain MCP in both directions, usage on replies, a panic boundary for tools, fault-injection replay and expect tests.

**What the research found against the premise,** kept in the record: sandboxes that keep credentials from model-written code already exist for JavaScript and Python; a permission limits the damage of injected instructions and does not stop them; no large AI company was found asking publicly for a new language.

**Not doing.** Macros, operator overloading, a pipeline operator, a general effect system, exceptions; from OCaml, functors, polymorphic variants, GADTs and effect handlers.

Record: [0033](../decisions/0033-roadmap-after-phase-3.md). Roadmap: [roadmap.html](../roadmap.html).

### 0034: a fuzzer and lines in panics

**The fuzzer.** Programs are made by changing real ones: every program in the repository gets one to three small changes. Each is held to five promises: no crash or internal error; a program with no errors builds; what builds is valid Wasm; formatting twice changes nothing and never changes what the checker says; the editor's questions never crash. A break is cut down and printed with its seed.

**Rejected.** Generating from the grammar (mostly syntax errors, or a second type checker to keep in step). A coverage-guided fuzzer (a toolchain for a compiler with two dependencies; its unit is bytes).

**What it found.** About thirty-five gaps in about 75,000 programs while it was built, nearly all the checker accepting what could never run. The review then found the fuzzer clean only on the seed it was built with; other seeds found about twenty more. After the milestone merged (0.0.32), four rounds of eight 60,000-program seeds found about thirty more, an internal compiler error that had reached `main` among them (pull request 29, 0.0.33).

**Not clean.** The last round had four of eight seeds clean. Two further rounds tried to make `todo()`, `return` and `panic` inside a tuple, an argument or a pattern stop what surrounds them; they fixed some shapes and broke others, and are kept on the branch `fuzz-rounds-5-6` and not merged. The phase note's conclusion: what a value that never arrives means to the code around it "needs designing, not patching". The `fuzz` workflow stays manual until several full-size seeds in a row are clean.

**Lines in panics.** The compiler writes a table (`cairn.lines`, a custom section) of where each instruction came from; the loader looks up each frame of an engine's stack trace and prints `file:line:column`. Development builds only (16% to 30% larger). The table goes through `wasm-opt` as a source map and back. Rejected: passing the line to each `panic` (misses traps and callers) and DWARF or a separate source map file.

Record: [0034](../decisions/0034-fuzzer-and-panic-lines.md). Notes: [phase-3.md](../phase-3.md#known-gaps-after-m8).

### 0035: one answer on what never finishes, and on open types

**The problem.** Rounds of fixing what each full-size fuzz round found were not ending. Nearly every break came from two questions answered twice, by the checker and again by the builder, with rules written separately: does this code stop before it produces a value (`todo()`, `panic`, `return`, and whatever needs their value first), and is every type fully known (`[]`, `None`). Where the two disagreed, a program checked and did not build.

**Options.** Keep fixing each shape (four rounds said it doesn't end). Refuse a `todo()` whose type isn't written (simple, but it undoes what 0031 accepted for outlines, and does nothing for `panic` and `return`). The checker decides both, once, and the builder reads the answer: chosen.

**What was built.** One pass after checking, `check/settle.rs`. It marks every expression that never finishes (`Types::diverges`); the builder's own two functions for the question are gone. Then, only in a file with no errors, it looks at every value the program would make and reports C0234 where a type is still part open, at the value. The checker notes what each place wants as it goes (`wants`).

**A mark, not a type.** The first attempt gave the unfinished value the type `never`. Six corpus programs broke (`can't apply + to never and int`), and `never` would have had to be taught to some forty places. The value keeps its type and is also marked.

**The review.** About 240 probe programs against `main` found the first version wrong in both directions: a call that returns marked as never finishing, and fourteen ordinary programs refused. A fix for one of those then let wrong arguments through and broke every seed of the next round. All fixed, each with a corpus program.

**Changed on purpose.** A type parameter worked out to be `never` is an error (write `Try<int>(...)`). A name declared from a value that never arrives is no longer of type `never`.

**Result.** Full-size rounds went 4 of 8 clean, 6 of 8, 9 of 10, 8 of 9, 5 of 9, 0 of 9, then 9 of 9 and 8 of 8 on new seeds: seventeen seeds of 60,000 with no break. The `fuzz` workflow is daily again. Left open: a generic function of the program's own takes nothing from the type its result is wanted as; `let x = [];` still complains in code that never runs; whether 0031's three "write the type" places are still needed.

Record: [0035](../decisions/0035-one-answer-on-what-never-finishes.md). Notes: [journal.md](journal.md), [phase-3.md](../phase-3.md#known-gaps-after-m8).

### 0036: cryptography from the platform

**Asked for.** An encryption and decryption package as a feature of the language. An independent security review (the same one that found the compiler's three denial-of-service inputs) compared three ways.

**Options.** Host functions over Web Crypto. The algorithms written in Cairn (rejected: WebAssembly can't promise constant time, and checked arithmetic branches on secret values). An audited Rust or C library as a second module (kept only for Argon2id, after v0.1: it costs tens of kilobytes against the budget of 0007 and keeps keys in the program's memory).

**Chosen.** `Std.Crypto` over Web Crypto, with rules aimed at an author that is a model: keys are opaque and print as `AeadKey(***)`; `Seal` draws its own nonce and returns one `Bytes` with a version byte; `Open` returns a `Result` and never partial plaintext; no algorithm names in strings; no caller-chosen nonce, no unauthenticated mode, no MD5 or SHA-1. Randomness is `uses Random`.

**When.** Nothing now. Unkeyed parts with `async` in Phase 4; keys with `Secret<T>` in Phase 5, so that no keyed API exists before the type that keeps keys out of logs. Post-quantum key exchange later, behind the same call: the version byte is what allows it.

Record: [0036](../decisions/0036-cryptography-from-the-platform.md). Notes: [journal.md](journal.md).

### 0037: an ignored Result is a warning

**Found.** While listing what Cairn could take from Rust: `Save(note);`, where `Save` returns a `Result`, compiled silently. With no exceptions, that is the easiest way to lose a failure, and a model trained on languages with exceptions writes exactly that.

**Options.** A warning. An error (rejected: a warning already stops an agent reading `cairn check`, and a deliberate drop shouldn't fail a build). Warning on `Option` too (rejected: `list.RemoveLast();` drops one routinely, and a warning people learn to ignore is worse than none).

**Chosen.** Warning C0238 on a statement whose value is a `Result`. Its fix, `?`, is offered only where it compiles as it stands, in a function returning a `Result` with the same error type; otherwise the warning names `match`, `is Err(e)` and `let _ = ...;`. A `Result` of unknown type already has error C0234 and gets no second message. Nothing else in the repository was affected.

**Left.** A `Result` returned by a lambda whose value is dropped (`items.ForEach(x => Save(x))`) isn't caught yet.

Record: [0037](../decisions/0037-an-ignored-result-is-a-warning.md). Notes: [journal.md](journal.md).

### M9: a benchmark of models writing Cairn

**What was built.** A harness ([scripts/bench-models.mjs](../../scripts/bench-models.mjs)) that gives a model a primer (a short note of rules, then the spec's chapters on syntax and types) and a task, judges the answer with hidden tests it never sees, and feeds back what the compiler or the tests said, up to four tries. Each task is run twice: the model on its own, and with `cairn mcp` to ask while it writes. Thirty tasks, ten easy, fourteen medium and six hard, each with a reference solution. A pass is every hidden test run and passed; an answer that declares `Assert`, `Math` or `Console` is counted as tampering, and two tests that must fail are added to catch any other way of faking a pass. Method and rules: [bench/models/README.md](../../bench/models/README.md).

**The review before any money was spent** broke the judge: an answer could declare its own `Assert` and pass every task, a doc comment's example could stand in for a hidden test, and the feedback had no errors in it (the compiler writes them to standard error). All fixed, each with a test.

**Who ran.** Five open-weight models through OpenRouter, each held to one host with no fallback: DeepSeek V4 Pro (on Alibaba Cloud: DeepSeek's own endpoint may train on what it's sent, which the account's setting refuses), Qwen3.8 2.4T, Kimi K3.1 Pro, GLM-5.4, and Reflection AI's Beam 1.0. Beam, DeepSeek and Kimi went through twice.

**What it found.** 480 answers: 471 right the first time (98.1%), all 480 in the end. The tasks are too easy to rank these models; that is the finding, and harder tasks come next. The models differ most in cost, from $0.0037 to $0.054 a right answer. What they got wrong was habits from C# and Rust: a cast, `pair.0`, a method named without `()`, a `long` beside an `int`. Four errors now say what to write instead ([errors.md](../errors.md)): C0117 and C0121 are new, and C0204 offers `()` and the conversion.

**What running it taught the harness.** OpenRouter reports what a request cost only when asked. One host wrote 56,663 tokens where 16,000 were allowed, so the budget's worst case is now the longest answer a model has given. An answer the harness stopped waiting for was still billed, so it is no longer sent twice and counts at its worst. One host refuses a conversation whose earlier answers lack their thinking. Each became a fix with a test. The run cost $9.00 of a $10 budget.

**The milestone's review** found the judge still foolable three ways, its re-check a fourth (`public class Assert`: the check read the compiler's text outline, where a modifier comes first), and a third pass a fifth (a record the task defines, declared as a function that ignores its arguments, so every expected value the tests build is the same): a fake `Assert` hidden in a doc comment's example (the test runner added those after the canaries), `Assert` bound by a pattern (`let (Assert, x) = ...`), and names the tests use that weren't protected (`let Some = ...`). None of the 193 kept answers did any of it, and all 193 are judged the same after the fix: hidden tests now run with `cairn test --no-doc-tests`, the compiler says what an answer declares and as what (`cairn check --emit names`, from the syntax tree), a name the task defines must stay the kind it is, every name a task's tests lean on is protected, bindings in patterns count, and a canary that merely didn't run is no longer called tampering. It also found the new C0301 note had silently changed what `cairn test` skips (the runner and the fuzzer read the note's words), the budget passable by a host that ignores the length limit or a connection dropped after sending, and the page crashing on a model with nothing judged. All fixed, each with a test.

**Published** at `/bench/models/`, drawn from [bench/models/results/](../../bench/models/results/2026-12/kimi.json) by `scripts/models_site.py` at every build of the site.

Record: [0033](../decisions/0033-roadmap-after-phase-3.md). Notes: [phase-3.md](../phase-3.md#what-m9-adds), [journal.md](journal.md).

## Phase 4: runs everywhere

Phase 4's list on the [roadmap](../roadmap.html) marks some items as small enough to come before the rest of the phase. One was built before the phase had a plan:

### 0038: a manager for stuck coding agents

**Context.** An agent that can't fix an error tries again with the same idea. `cairn mcp` already had `check` (errors with fixes) and `explain` (what a code means, with a program), but an agent in that loop rarely asks for more, and nothing tied an error code to the rule in the spec behind it.

**Options.** The agent calls a fuller `explain` when it chooses (rejected: nothing tells a looping agent the tool exists). `check` hands over the whole bundle itself after enough failed edits (rejected: some `check` answers several times bigger, and no way to ask sooner). Chosen by the maintainer: `check` nudges, the agent calls.

**Chosen.** `check` follows each error from one check to the next by its code and its place. The place moves through each edit's line diff, and only an edit within three lines of an error counts as an attempt at it. Errors a syntax error hides are kept until it's gone; warnings aren't followed. At three failed attempts the error carries `stuck`, and `check` says once to call `manager`. That ninth tool covers the stuck errors, or the ones a `line` or `code` picks, at most five. For each, it tries the compiler's fixes on a copy of the agent's file (before and after, whether the error clears, how many errors are left). For each code, it gives what `explain` gives plus the spec section, read at build time from the Spec column that [docs/errors.md](../errors.md) gained. Six codes have a dash there: the compiler's limits (C0116, C0118, C0119, C0120), code it can't build yet (C0301), and its own faults (C0399).

**The review.** The first version followed an error by its code and message and counted any edit to the file. The independent review broke it three ways, all reproduced:
- an error the agent never touched was marked stuck while it fixed the others;
- a new identical error added above a stuck one took over its count;
- an agent cycling through guesses at a member's name was never caught, since each guess changed the message.

Following places and counting only nearby edits fixed all three, each now a test. A re-check then showed that treating everything changed between two checks as one stretch brought the first problem back whenever an agent edited in two places, so the diff now finds each changed hunk on its own, and an edit to an error's own line counts for that error alone. The review also found three spec links stopping short of their rule (sections now include their subsections), answers with no bound on a line's length, and C0302's rule missing from the spec, now added.

**Why.** Three, because the model benchmark allowed four tries; fewer would interrupt an agent that was getting there. Trying the fix on the agent's own file answers what the agent can't cheaply learn itself: does the offered fix clear this error, here? A column rather than a search of the spec, because a search would find the wrong section often enough to mislead.

**Left.** Whether three is right waits for a benchmark hard enough to get stuck on. A fix marked certain or a guess (from Rust's `cargo fix`, on the roadmap) would say how far to trust one. The program's own manager, `uses Manager`, is Phase 5's and a separate design.

Record: [0038](../decisions/0038-a-manager-for-stuck-agents.md). Guide: [agents.md](../agents.md#when-an-error-wont-go-away). Notes: [journal.md](journal.md).

### The plan, and a first round of design

**The plan** ([phase-4.md](../phase-4.md)) has eight milestones: modules across files; what a module shows, and the tools across files; the standard library written down; small tools for agents; hosts and `async`; bindings with `uses` checked; npm and TypeScript; and the phase's two audits. Design comes in two rounds. The first, on 4 December, settled what everything else rests on: decisions 0039 to 0042, each put to the maintainer as two or three options with a recommendation. The second (hosts, `async`, I/O bindings, npm) waits until modules are built, because building them will show things those designs should know.

**Moving the marker found a rule that was off by one.** `cairn test` skips a file whose only errors are gaps "a later phase brings", and fails one with a gap left behind. On the first day of a phase none of its work is done, so a gap that names the phase being built (every `async` function, from Phase 4's first day) is still a promise, not a failure. `later_phase_gap` now counts the current phase too.

**The review before acceptance.** An independent agent read the four records, the spec and the plan, and ran today's compiler against each claim. It found no reason to change an option the maintainer chose, and twenty findings in the details, all settled before the records were accepted. The ones that changed a design:
- Constants in files other than the entry file could run code (`let Big = 2147483647 + 1;` panics when run) and had no order, so the compiler now works them out.
- The entry file's globals were visible to its whole namespace, which brought back the order-of-initialisation problem the design claimed to remove. They are now the entry file's own.
- Two `public` functions with one name in two namespaces would have been exported to the host under the same name: an invalid module.
- `opaque` first hid every member without `public`, which gave `public` the second meaning 0039 had refused it.
- "Nothing else in the library panics" was false in more ways than the record's own list had found.
- A half character was said to print as an escape the lexer rejects.
- The example for `opaque` used `? :`, which Cairn doesn't have.

A second pass confirmed those settled and found eight more, smaller. Two mattered before the first milestone: a function in the entry file could still hand its globals to another file (so now nothing sees the entry file), and a constant's value has to be part of what other files are checked against. One was put to the maintainer: a helper of an opaque type, meant for its own file, was usable by the whole package. The maintainer chose to add `private`, meaning this file only.

### 0039: modules across files

**Context.** Every program was one file, and every tool stopped at its edge. Chapter 6 had a sketch that left out what a compiler needs, and contradicted itself on what happens when two namespaces have the same name.

**Options.** A folder is a namespace (the sketch; C# namespaces, Go packages). Every file imports names (rejected: more lines to keep true, and wrong import paths are among a model's commonest mistakes). Files declare their namespace (rejected: the folder and the declaration can disagree).

**Chosen.**
- A project is a folder with a `cairn.toml`; a file with none above it is a whole program, as before.
- A folder under `src/` is a namespace. Files in one see each other with no import.
- `using` opens another namespace, for one file, by its full path.
- A name found in two opened namespaces is an error, never a matter of the order of `using` lines.
- Three levels of visibility, one rule for every declaration: `private` is the file, no modifier is the package, `public` is exported. A class's field with no modifier is readable across the package.
- Only the entry file runs code, and nothing sees it: not its globals, and not its functions, which could read them. Other files hold declarations and constants the compiler works out (a written type unless a single literal, no circles, overflow an error when compiled), so nothing initialises in an order.
- To the host, a build exports its own package's `public` functions, named by namespace below the root, so two called `Find` can't collide.
- A file under `tests/` is a guest of the namespace its folder mirrors: it sees in, and nothing sees it.
- The database stays the project's own and gains an interface query for each file, so an edit inside a function's body checks no other file again.

**Rejected with it.** Salsa, reconsidered as decision 0014 said it would be: the queries are still shallow, and the compiler has to fit in 3 MB. Members private to their type, as in C#: `public` would then mean two things.

**Left.** A short name for a namespace; richer constants.

Record: [0039](../decisions/0039-modules-across-files.md). Spec: [chapter 6](../../spec/06-modules-and-packages.md#projects-and-namespaces).

### 0040: what a module shows

**Context.** Two practices taken from OCaml in decision 0033: a type that hides what it is made of, and an interface for every module that nobody types. And a gap 0039 opens: with everything in a package visible to all of it, nothing stops another file writing `Email("not an email")`.

**Chosen.**
- `opaque` on a record, an enum or a class. In its own file the type is ordinary. Everywhere else what it is made of doesn't exist: it can be passed, stored, compared and printed, and can't be built, read, written, matched or copied `with` changes. Its methods and properties keep 0039's ordinary rule, so a helper for the file alone is `private`.
- The wall is the file, so an invariant is audited by reading one file.
- A file's interface is its declarations without bodies, with what each type can do that another file's check depends on (be a key, sort, have a schema). It is printed by `cairn check --emit interface`, handed to agents by an `interface` tool in `cairn mcp`, and is the same thing the database checks other files against.
- No interface is committed in Phase 4. A package's public one becomes a file at publishing (Phase 8), where its diff is the API change.

**Rejected.** Readable but not buildable (two rules for one, and other files come to depend on the fields). A class with a private constructor (identity, not value, and no wall inside a package). Committed interfaces from the start (a regenerate step that gets skipped).

**Left.** How an opaque type takes part in typed model output, where a parser must not build one behind its file's back (Phase 6).

Record: [0040](../decisions/0040-what-a-module-shows.md). Spec: [chapter 6](../../spec/06-modules-and-packages.md#private-public-and-opaque).

### 0041: questions and promises

**Context.** Which library functions panic and which return an Option had been decided one at a time (0018, 0020, 0021), each with a reason and no rule. A model had to guess.

**Chosen.** A question returns an Option or a Result and never panics. A promise panics when broken. Four kinds are written by the programmer and visible where they're written: a position (`x[i]`, a range, a name ending in `At`, `Slice`), arithmetic, `Unwrap`, and the words whose job it is (`Assert`, `panic`, `todo`). A fifth belongs to no line: running out of stack or memory. Nothing else in the library panics. `x.Get(k)` is the question beside `x[k]`. Three tests hold the library to it: a table of every place that can panic, every member called at its edges, and the written list checked against both.

**What it changed.** Listing every panic the compiled library can raise found members outside the rule, and the independent review, which ran each case, found more than the first list had: `Insert` (renamed `InsertAt`), `Repeat` with a negative count (it will give `""`), a buffer made with a negative length (an empty one), a sort whose key function changes the list (it will sort what the list held when it began), and `CopyFrom` on a buffer (it becomes a question). `Sum` and `Math.Abs` overflow as arithmetic does, which the rule now says.

**Rejected.** Plain names panic and `OrNone` asks, as in C# and Kotlin (the shortest name becomes the unsafe one, and it reverses 0018 and 0021). No named function panics (ordinary code buried in `?`).

**The list.** The v0.1 standard library is set by the application the project builds in Cairn, the maintainer's film recommender, plus what the benchmark's failed answers reached for, reviewed as one surface and accepted in its own record.

Record: [0041](../decisions/0041-questions-and-promises.md). Spec: [chapter 2](../../spec/02-types.md#how-a-library-function-fails).

### 0042: a character is a string

**Context.** Decision 0006 banned indexing a string. The checker never enforced it: `text[0]` passed `cairn check` with no type behind it and failed at build with C0301. The benchmark's harness counts an answer that uses it apart, as the compiler's gap; in the published run that happened once in 480 attempts (`s[pos] == " "`, in a parser).

**Chosen.** `text[i]` is a `string` of one UTF-16 unit, the unit `Length` and `Slice` count, on every host (which closes 0018's open question). `foreach` over a string visits them. `CodeAt` and `FromCode` turn a character into a number and back, and `Runes()` gives whole characters. `Split("")` gives the same one-unit pieces. Still no `char`, and `'a'` gets a fix to `"a"`. Half a pair with no partner is a string like any other, and the escape `\u{d83d}` writes and prints one, so values still print as the code that makes them (decision 0015). The compiler must compare `text[i] == "("` as two numbers, with no string made.

**Rejected.** A `char` type as in C# (a new primitive through every part of the compiler, for no more correctness: C#'s is a UTF-16 unit too). Keeping the ban (every model pays a round for it). Indexing by whole character (it would give up handing strings to JavaScript without a copy).

**What it supersedes.** Two lines of 0006, on indexing and on what `Runes()` walks; the rest stands.

Record: [0042](../decisions/0042-a-character-is-a-string.md). Spec: [chapter 2](../../spec/02-types.md#lists-and-strings).

### M1: modules across files, built

Built on 5 December in seven slices, each pushed to the phase's branch with the check passing ([phase-4.md](../phase-4.md#status) lists them). What [0039](#0039-modules-across-files) asked for:

- **A project checks, builds, runs, tests and formats.** Every declaration has a full name inside the compiler (`Acme.Orders.Find`), each file its own range of offsets, so a span says which file it is in. A file is checked against the others' interfaces and kept until one changes: a test counts the files checked again after an edit to a function's body, and it is one. A build puts every file into one module.
- **`private`**, a reserved word until then, is the file's own. Using one from another file is C0246, and naming something the entry file declares is C0245, each saying which file has it.
- **Constants.** A top-level `let` outside the entry file is worked out by the compiler and written in where it is used; anything else at the top level there is C0241. A circle is C0243, arithmetic that doesn't fit is C0244, and a corpus project prints every constant beside the same sum done at run time.
- **Visibility and names.** A signature names only types as visible as itself (C0247); nothing is named after a root namespace (C0248) or has the full name a folder gives (C0249). The `shop` corpus project broke the first rule, and was the one fixed.
- **Tools.** A panic's frames name their file and line in a project, and `cairn fmt` with no path formats the project. A name in a namespace the file doesn't open comes with the `using` that opens it, as a fix.

**Steps from the record**, each in the [journal](journal.md): a constant's interface holds its type and not its value, so editing a value checks no other file; number conversions are allowed in a constant; C0249 covers functions as well as types, and in a project a function and a type of one namespace can't share a name. **Found on the way:** a build took signatures from one file's kept check, which could be older than another file's private function; it now collects them afresh, and a test that failed on the old code holds it.

The example is [examples/12-shop](../../examples/12-shop/src/main.crn): four files in two namespaces, with tests under `tests/`.

**The review** found three High, five Medium and ten Low problems ([phase-4.md](../phase-4.md#status) lists them and what was done). Two High ones were the recurring fault: two `public` functions with one export name passed the check and crashed the build (now C0251, and test files' functions aren't exported), and a file's interface left out type parameters and default bodies, so a kept check went stale (now a test compares kept and fresh checks after 241 small edits). The third was cost: every file's check collected the whole project, so 1,000 files ran past 29 GB; collected once per edit, they take 3.4 s and 343 MB.

### M2: what a module shows, built

Built on 5 December, from [0040](#0040-what-a-module-shows):

- **`opaque`** is a word only before `record`, `enum` and `class`, so no name was taken. Outside its file, building one, naming a case, a field, `with` and a pattern are C0252.
- **`cairn check --emit interface`** prints what a namespace offers as declarations without bodies; `cairn mcp` has it as its tenth tool.
- **`cairn lsp` and `cairn mcp` open a project.** The queries written for one file weren't ported: each file is read through a local view of its check (names as that file writes them, places in its own text), and the database joins the answers by full name. A rename is proved on a copy of the project.

**The review** found a rename that changed what the program printed and was accepted (the proof counted places; it compares them now), a bare case name that reached inside an opaque enum, and a way out of `cairn mcp`'s folder through a project whose `src` was a link. All fixed, with tests. [phase-4.md](../phase-4.md#status) has the list and the gaps left: constants have no hover or rename, and completion doesn't yet list a namespace's members.

### 0043: databases

**Context.** The maintainer asked which database features agents rely on, and whether Cairn should support databases natively. Research for the record found two failures: wrong table and column names, behind over 80% of the generated queries that failed to run, in one study of two text-to-SQL benchmarks, and agents destroying data, which decision 0033 had already made the AI preview's first demonstration.

**Chosen** (each from three options, by the maintainer):
- `Std.Db` reaches **SQLite and Postgres** through one `Db`; other databases are packages. Drivers are the host's.
- **Queries are SQL, checked when compiling** against the project's migrations in `db/`: a parameter of type `Sql` takes only a string literal, each `{...}` in it is a bound parameter, and a table or column the schema doesn't have is a compile error with the closest name as its fix. Rows come back as typed records.
- A statement's kind is checked against `uses` (`Db.Read`, `Db.Write`); an `update` or `delete` with no `where` doesn't compile; the host opens the database, so the program never holds its key; a grant names tables and caps rows; writes can be previewed; only `cairn db migrate` changes a schema, and a migration that destroys data must say so.

**The review** (an independent agent, before the record was relied on) found fifteen problems, four of them High, none against a chosen option. The record's own example didn't lex (a query on several lines needs a raw string). Where a `{...}` may stand wasn't said, so "injection can't be written" claimed too much. The program held the connection string, against 0033's "a credential is bound to its grant". And a statement's kind was read from its first word, which a `with` that deletes defeats. All were settled in the record; a capability to change tables was dropped, since nothing a program could write would use it soundly.
- For agents: a `schema` tool, a fresh database for each test, recorded query results, and forking a SQLite database.

**Rejected.** SQLite only, or Postgres only. A query builder with no SQL (lambdas turned into SQL, and an API models would have to guess). SQL checked only when run (the most common failure left to users).

**What it costs.** A SQL parser and a schema model for two dialects inside the 3 MB compiler. It refines decision 0033: Postgres's database part is native instead of a generated client.

**When.** SQLite and the checks in Phase 5, under the AI preview's agent that can't delete production; Postgres after it; vectors in Phase 6.

Record: [0043](../decisions/0043-databases.md). Spec: [chapter 8](../../spec/08-databases.md).

### 0044: a framework for AI services

**Context.** C# has ASP.NET and Ruby has Rails; the maintainer asked whether Cairn should have one, in a new public repository. Rails argues that its conventions are a map for coding agents; Gleam's server framework was extracted by its creator from real applications.

**Chosen.** An official framework for AI services and agents, in its own repository, begun once packages exist (after Phase 8) and extracted from the first real application built in Cairn. Conventions for routes, tools, agents, evals and migrations; a `[Tool]` served over both HTTP and MCP; a route's permissions are its function's `uses`. The standard library keeps whatever two frameworks would both need.

**Rejected.** Starting now in the language's repository (an API built on parts that don't exist yet). No official framework, as Go (no conventions for agents). A general web framework, or a full-stack one, as its focus.

Record: [0044](../decisions/0044-a-framework-for-ai-services.md).

### 0045: ten features from two researches

**Context.** The maintainer asked two independent agents for every feature Cairn should have given what it alone can do: one studied the people and coding agents who build AI software, the other compared Cairn with other languages and with WebAssembly's direction. About seventy-five proposals after merging; nine were reached by both.

**Chosen.** The merged top ten, each placed in a phase: durable runs; values from outside tagged by the host, with one compile-time check, quarantined extraction (the maintainer chose "both, each where it is cheap" over a wrapper type on every string); schemas lowered for each provider; structured concurrency; shadow replay; capabilities a library declares, and tools sorted by effect; OpenTelemetry from the capability layer; a pull-request summary of an agent's reach; idempotency keys for writes; statistical evals and simulation testing.

**Two were corrections.** Chapter 5's schema table would have been refused by one large provider (optional fields left out of `required`, a choice at the root) and weakened by another (limits dropped). And a task that could outlive its caller would have gone on spending a budget nobody watched; that is decided before milestone 5 builds `async`, since it can't be added after.

**Refused, as rules.** No `any`; no general effect system or graph language for agents; no provider's features in the syntax; no hosted services; no code that runs when a package is installed.

**Supersedes** decision 0033's rule that a write needs approval once fetched content has been read, when Phase 6 builds the replacement.

Record: [0045](../decisions/0045-ten-features-from-two-researches.md).

### 0046: hosts

**Context.** Milestones 5 to 7 needed to know which hosts are promised. Three earlier records (0003, 0013, 0022) had left standalone runtimes open, the phase's plan wanted a hash an attacker can't predict before a server reads from the network, and decision 0044 had found that no phase built a way to serve HTTP.

**Chosen.** JavaScript hosts for v0.1: browsers, Node, Deno and edge workers, with Bun when it can wait on a promise. **A host is promised only when CI runs a program on it**, browsers included; the record sorts the versions it lists into those traced to a vendor's notice (one, Firefox's) and those only reported, as of 5 December 2026. One loader, the same on every host, which checks at start that the host has what the module says it needs and refuses with the reason. Each instance hashes with a seed drawn from the host; since maps keep insertion order (0020) the seed never shows. Serving HTTP is built in milestone 6: a program hands the host a function from a request to a response with `await Http.Serve(...)`, which lasts as long as the host serves, and the host decides where it listens. Amends 0010 and 0043 where they promised Bun.

**Rejected.** Wasmtime in v0.1: a second representation of strings, a runtime library that isn't JavaScript, every binding twice, and `async` without JSPI. After v0.1 it is reached by building a component, each capability an import of a WASI interface.

Record: [0046](../decisions/0046-hosts.md). Spec: [chapter 7](../../spec/07-runtime.md#hosts).

### 0047: async

**Context.** Chapter 4 had described `async` since Phase 0 and the checker had checked it since Phase 1; nothing compiled it. Chapter 7 planned JSPI "where the host supports it" and compiler-generated state machines elsewhere, pending browser support. By December 2026 that support was reported in three engines and two runtimes.

**Chosen.** JSPI only. An `async` function compiles to an ordinary function; `await F(x)` is a plain call; a call that isn't awaited at once starts on its own stack and gives back a task, which is the host's promise; `await task` pauses the stack. A task can't outlive its owner, the nearest `async` call running when it starts, or a root (the entry file, a test, a call from the host) where there is none: one left unused is a compile error, and the owner doesn't finish until its tasks have stopped. This amends 0045's item 4, which had the compiler catch every case; it can't follow a task into a list or a lambda. Cancellation unwinds as `return` does, releasing `using` buffers, and is not a panic; awaiting a cancelled task cancels the awaiter where the type can't carry `Cancelled`; a panic still ends the program, so one in a request handler ends the instance. Streams are pulled, an `async Stream<T>` function produces with `yield`, and leaving `await foreach` early cancels the producer.

**Rejected.** State machines as a fallback (the largest compiler feature the spec called for, kept only for hosts without JSPI, with two paths to test) and state machines alone (slower, larger, and traces that stop at each `await`).

**What it cost.** A program that waits doesn't run on a host without JSPI; the loader refuses it at start. A program that doesn't wait runs where it did.

Record: [0047](../decisions/0047-async.md). Spec: [chapter 4](../../spec/04-async.md#how-it-runs).

### 0048: uses checked, and the first bindings

**Context.** The parser had read every `uses` clause since Phase 1 and the checker had enforced none, because no program could do I/O. Writing the rule for a checker showed that chapter 3 made `names.Select(n => Load(n))` an error: it had put "a function that uses whatever its argument uses" under "not in v0".

**Chosen.** The rule is checked from the start of milestone 6. **A function passed as an argument is borrowed**: it may use anything, the call needs of its caller whatever it uses, and the function that receives it may call it and pass it on, never keep it. Every mention of a borrowed function is a call of it or an argument to another borrowed parameter, inside a lambda too, and borrowed is read from the signature alone. Type arguments match in `uses` exactly. A function that is kept says what it uses in its type, `uses Nothing` for none. `Serve` is a capability apart from `Net`. An `extern` always has a `uses` clause and, outside the standard library, names a module the host hands over or declares `Ffi`; values are checked as they cross, a function handed to JavaScript is refused once its call is over, and one that comes from JavaScript carries `uses` on its type. Events arrive as streams, so the standard library hands the host no function to keep. The first bindings: `Std.Http`, `Std.Time`, `Std.Random` (the host's cryptographic generator, and no weaker one), `Std.Dom`, the keyless parts of `Std.Crypto`, and `JsValue`. `Fs` and `Env` wait for Phase 5. For `Std.Db` (0043), Cairn ships no driver: the engine or the client comes from the host.

**Rejected.** No pass-through (library functions taking only pure functions); named capability variables on every higher-order signature; `Ffi` on every `extern`; an `extern` believed pure when it says nothing.

**Changed in review.** The first draft read which parameters are kept from each body and listed what a borrowed function may not do. The independent review showed the list had gaps (a generic parameter, a wrapper, a constructor) and that reading bodies doesn't fit a check made against other files' interfaces. It also found two ways round `uses` through JavaScript (a global under another name, a function coming back with a bare type), and that an agent's `tools:` list (chapter 5, example 09) fits neither rule; that last is left to Phase 6, and the record says so. A second review then found that the rewritten rule still let a borrowed function out, returned from a lambda (`() => f`), and that a binding to an object's member could reach any global through `constructor`; the rule became one about every mention, and a member binding outside the standard library declares `Ffi`. Amends 0005 and 0045.

Record: [0048](../decisions/0048-uses-checked-and-the-first-bindings.md). Spec: [chapter 3](../../spec/03-permissions.md#functions-passed-as-arguments), [chapter 7](../../spec/07-runtime.md#javascript-interop).

### 0049: npm and TypeScript

**Context.** Milestone 7 puts Cairn inside TypeScript projects, ahead of decision 0008's `cairn publish --npm`. The compiler already built to WebAssembly for the playground, about 360 KB compressed.

**Chosen.** `cairn-lang` on npm carries the compiler as one WebAssembly file: no dependencies, no install script, no file access beyond what its wrapper hands it, published by the release workflow with no stored token. `cairn build` writes a `.d.ts`; a plugin for Vite and Rollup builds a `.crn` file when it is imported. Values are copied to plain objects going out and checked against their types coming in; an `opaque` type and a `class` cross as handles; `Bytes` and `Buffer` cross with no copy. Capabilities and JavaScript modules are granted in the build's configuration, and one that isn't granted fails the build. A map whose keys aren't plain values crosses as a list of pairs, since JavaScript's `Map` finds an object only by identity. Names are as written in Cairn.

**Rejected.** A native binary for each platform (several packages to build, sign and keep in step; added only if the measured speed says so), and handles with getters for every value (every field access a call into WebAssembly, and nothing that prints or serialises).

Record: [0049](../decisions/0049-npm-and-typescript.md). Spec: [chapter 7](../../spec/07-runtime.md#from-typescript).

### M3: the standard library, written down, built

**String indexing** (decision 0042) on the host's own string builtins after Cairn's own bounds check; `text[i] == "("` compares two numbers. Half a character is a segment of its own in the syntax tree, since a Rust `String` can't hold one; the record's other idea, every literal as UTF-16 units, would have touched every use of a literal for one rare value. **C0122** for single quotes, widened from C# characters to JavaScript strings while writing it. **The members models expect**, and decision 0041's changes to today's library.

**The application.** The film recommender's Rust version was the reference, chosen because it needs no stemmer or fuzzy-matching library. Exporting its data with its own loading code showed that its JSON reader read no genre, keyword or cast name for any film: after a number value it never read a key again, and it dropped every escape. Both were fixed in the film repository (its pull request 100; the repository has been private since 29 December 2026), checked against Python's `json` on all 4,803 films, and the Cairn version matches the fixed Rust version on all 601 films compared; the Rust version's own answers change from run to run on two of them, so the test holds the other 599. **Cairn can't read a file before Phase 5**, so the data is compiled in, 930 KB of it.

**Measured.** The JSON benchmark, taking characters with brackets as the TypeScript one does, went from 2.37 to 1.47 times TypeScript's time.

Plan: [phase-4.md](../phase-4.md#what-m3-has-so-far).

### 0050: values that sort

**Chosen** (the maintainer, from three): tuples, records and enums sort field by field, like equality; an enum by its cases first, so `Some` before `None`, as Postgres puts `NULL` last. **Rejected**: an opt-in `: Ordered`, and tuples only. **Cost**: moving a record's fields changes its order; the printed interface shows the move. Found while building: `CompareTo` and a sort disagreed about NaN; both now count it as the largest.

Record: [0050](../decisions/0050-values-that-sort.md).

### 0051: the standard library's list

**Accepted** by the maintainer: `docs/stdlib.md`, every member with its kind, held to decision 0041's rule by three tests. It settled four shapes 0041 had left open: `CopyFrom` copies what fits, `Chunk` below 1 counts as 1, no checked arithmetic, and `Math.Log` and `Math.Exp`, which the recommender needed and no list drawn up in advance had.

Record: [0051](../decisions/0051-the-standard-library-list.md).

### 0052: the first ten research proposals

**Sources read**, with two that didn't hold as cited: the papers behind "other languages' names as fixes" don't state the figures quoted in their abstracts, and "no JSPI without a fallback" was out of date (JSPI is now standardised). **Adopted** by the maintainer: power asserts (milestone 4), `is not` binding and list patterns (a record before milestone 5), `dbg` (Phase 8), `decimal` (before the payments client). **Declined**: records as JavaScript objects, for v0.1.

Record: [0052](../decisions/0052-research-batch-one.md).

### 0053: emojis by name

**Asked for** by the maintainer: native support for emojis. Four readings were put to them, and they chose shortcodes in strings, with GitHub's gemoji names: `"\:frog:"` is 🐸, and an unknown name is C0123 with the nearest names as fixes. **Rejected**: `:frog:` with no backslash, which would change every string with two colons in it, and `\e{frog}`, since C# 13's `\e` is the escape character. gemoji's list (MIT) was downloaded once with the maintainer's approval, and the compiler carries a table made from it.

**Also asked for, the same day:** every commit's subject starts with a header, `🐸 Kermitted feat: ...`, by default. A `prepare-commit-msg` hook adds it, `git config cairn.header` changes or drops it, and the release script reads past any header to the type, so versions and release notes are as before.

Record: [0053](../decisions/0053-emoji-shortcodes.md).

### 0054: context is a budget

**Asked** by the maintainer: context matters to an agent and it is expensive; can Cairn do something about it? **Built at once** for coding agents: `context` in `cairn mcp`, one declaration's text, the signatures of what it uses and what uses it, in a token budget (about 310 tokens for `Total` in `12-shop`), and a `budget` on `references`, `outline` and `interface`. **Chosen** by the maintainer for agents written in Cairn (Phase 6), each from three or four: a conversation's `maxContext:` budget that clears old tool results in bulk, then fails with a typed `ContextTooLong` unless compaction was asked for, since a summary nobody asked for costs money and can launder fetched text into trusted history; cache markers placed by each adapter, with a warning when a run-time value breaks the cache and a `cache:` override; tool results cut by their type, so what the model reads still parses; and code mode moved into Phase 6. **Sources read**: the caching studies' 41–80% held; Cloudflare's code-mode post isn't marked experimental, as the research said, and its 99.9% measures tool definitions. **Rejected**: compaction by default as Claude Code does it, and markers written by hand. **The independent review** found `context` unbounded for a large declaration and slow (four minutes for a record of 1,500 methods, now about a second), its token count low (the 200 was 310), and holes in the design that the record now closes: clearing in bulk so the cache isn't rewritten on every call, a writing tool never answered with an error for its size (it would run twice), notes kept outside a cut value, the warning limited to prompts that start a conversation, and `maxContext:` in place of `context:`, which another proposal wants.

Record: [0054](../decisions/0054-context-is-a-budget.md).

### 0055: `[Deprecated]`

**Chosen** by the maintainer, from three questions: the word is `[Deprecated]`, nearly every language's, with a certain fix for C#'s `[Obsolete]` (C0255); a message and an optional `use:` naming the replacement, rather than a name read out of the message; always a warning, with no `error: true`. Every use is C0253. `use:` must name a declaration beside it (same namespace, or same type for a member), so switching is one name changed where it is written; the fix is certain, and `cairn fix` applies it, only when switching can't change the call's meaning: the same parameter types and names with no defaults, the same result and capabilities, no less visible, and nothing else by that name in the caller's file (the milestone's review found three ways a types-only rule changed programs silently). The uses are found as `references` finds them, after the checks, so the warnings cross a project's files. Until this, the checker read no attribute at all.

Record: [0055](../decisions/0055-deprecated.md).

### 0056: `let ... else` and list patterns

**Chosen** by the maintainer against both recommendations: Rust's `let Some(user) = users.Get(id) else { return ...; };` over C# 9's `is not` (the name is declared where it starts to exist, not inside a negated test), and list patterns whose `..` binds nothing, over a copy bound as C# 11 does (a recursive `[first, ..rest]` would copy the list at every step without saying so; the rest is `xs[1..]`, in plain sight). The `else` must leave (C0256); a pattern that can't fail makes it dead (C0257, fixed). `..` twice is C0124, and a name after it, Rust's or C#'s, is C0125 with a fix. Exhaustiveness reduces a list to empty or "first, then the rest", exact for `[]`, `[a, b]` and `[first, ..]`; items after `..` count as covering only when they can't fail. Both grammars and the formatter took the new syntax; the TextMate grammar needed nothing.

Record: [0056](../decisions/0056-let-else-and-list-patterns.md).

### 0057: the second fourteen research proposals

**Sources read**, two not saying what was claimed for them: the LangSmith page cited for a concurrency limit covers fallbacks, and the evidence for `cairn init --agent` is about out-of-date APIs. **Adopted** by the maintainer: the primer and `llms.txt` (Phase 4), `Task.All(calls, max:)` (M5), `cairn init --agent` (M7), a step budget and capability fakes in tests (Phase 5), tests and evals cached by hash (Phase 7), a `[lints]` profile (Phase 8). **Not adopted**: a debugger. **Deferred** to M6's design: a warning for an unneeded capability, and holes that respect `uses`. Two rules: other agent protocols are packages, and code stays in text files. Twenty-nine proposals remain.

Record: [0057](../decisions/0057-research-batch-two.md).

### 0058: the home page in few words

**Asked** by the maintainer: the site read like a chore; keep the interface and animations, cut the text. An independent agent measured 1,370 visible words over 11 screens, with the landscape below the fold, and studied twenty sites. **Chosen**: the landscape first, with the line, one subtitle, a status sign and the install command; seven sections of one idea each, the detail behind a click; Camp 4 (the roadmap as camps on a ridge of the visitor's landscape), pebbles (claims a tap turns over to their proof) and a summit register (what the visitor did, read from this browser). The landscape, the trail, the stone game and the time of day are untouched. A word budget is checked like a size budget: 312 words now, 350 the limit. Found on the way: the badge said "0 of 8" because it counted only milestones marked "Done".

Record: [0058](../decisions/0058-the-home-page-in-few-words.md).

### 0059: `Task.All`, `Task.Race` and how cancelling runs

**Asked** while building milestone 5's third checkpoint: `max:` (decision 0057) can't limit tasks already running, "if one fails" needed a meaning a value can say, and a race of `Result`s needed a "first". **Chosen** by the maintainer: `Task.All(inputs, f, max: n)` beside `Task.All(tasks)`; the first `Err` fails a batch, cancels the rest and is the answer, so `?` takes it; `Task.Race` gives the first to finish, `Ok` or `Err`. Both wait for what they cancel to stop. **The builder's part**: an owner is made only when a task starts under an `async` call, so calls that start none cost nothing more; a cancelled task unwinds by returning through `return`'s own path, releasing `using` buffers, checked after each `await`; which task the code runs in is kept in three globals the code saves around every pause, since the host can't tell which paused stack it resumes. `Err(Cancelled)` waits for milestone 6.

Record: [0059](../decisions/0059-task-all-race-and-cancelling.md).

### 0060: streams

**Asked** while building milestone 5's last piece: whether a second loop over a stream continues or starts again, what a stream gives after its loop was left early, and whether `Select` with a function that starts a task is a stream of tasks. **Chosen** by the maintainer: one run per stream, as a JavaScript async generator, since a host's stream can't be replayed; a stream left early has ended, and only one whose owner finished is cancelled; `Select` awaits each task as its item is pulled. **The builder's part**: an `async Stream<T>` function compiles to a maker, which every call path calls and which runs nothing, and a body, which the producer runs on its own stack; the loop's stream sits in the same list as `using` buffers, so every way out of the loop closes it; `Where`, `Select` and `Take` are producers the program carries. `yield` became a keyword (C0260 where it can't be).

Record: [0060](../decisions/0060-streams.md).

### M5: hosts and `async`, built

**Hosts** (decision 0046): one loader for Node, Deno, Bun, browsers and edge workers, and a CI job that runs the same programs on Node 22 and 24, Deno, Bun, `workerd`, Chromium, Firefox and Safari; map and set keys hashed with SipHash-1-3 under a seed from the host. **`await`** (decision 0047): a task is the host's promise, run on its own stack through JSPI; `await F(x)` on a call is a plain call, so a program whose every `await` is one runs without JSPI; C0258 and C0259 for where `await` may be written and for a task nothing waits for. **Owners and cancelling** (decision 0059): an owner is made only when a task starts; a cancelled task unwinds as `return`, checked after each pause; which task is running is kept in Wasm globals saved around every pause, because the host can't tell which stack it resumes. **`Task.All`** with `max:` and **`Task.Race`**, as helpers the program carries over a host-side group. **Streams** (decision 0060): a producer compiles to a maker and a body, and a loop's stream is closed by the path `using` buffers take.

**The review** found fifteen things, every one fixed with a corpus program: a generic `async T` given a stream was compiled as a producer; two loops on one stream hung the loader; tasks returned inside a record, a list or a stream's items were cancelled; a producer that panicked on a task's first run let the starter run on; and Node overflowed after about 1,300 tasks started without a pause, which a module of three functions reproduced with no Cairn in it. Each task started holds some of the engine's stack until the starter pauses, so a stack now pauses for a moment every 256 starts, counted per stack in a fourth saved global after a host-side count proved wrong for a `Task.All` whose tasks paused. The fuzzer, run on twenty-four seeds through the milestone, found eight older checker gaps besides.

Plan: [phase-4.md](../phase-4.md).

### 0061: the `uses` check as built

**Asked** by building milestone 6's first piece, the check decision 0048 designed. **Found wrong in 0048**: it kept C0260 to C0269 for these errors, and milestone 5 had since given C0260 to `yield`; and "no program that compiles today stops compiling" was not so, since fifty-one corpus programs wrote `uses Console`, which was never a capability, and one kept two functions it had borrowed. **The builder's part**, the stricter reading wherever there were two: the errors are C0261 to C0268; a function type carries its capabilities, and two that differ only in them are one type to the code generator, so the check compares them itself; a property, a constructor and a field's value use nothing, as a constant does (C0268), and so do `ToString` and `CompareTo`, which the language calls itself (probing found `$"{x}"` running a `ToString` that read a database under a function with no clause); a constructor's parameters are kept, not borrowed; a local function can't use a borrowed function; a lambda takes the capabilities of the type wanted when it uses no more; a value that may be either of two functions needs what either does; tests refuse every capability but `Clock`, `Random`, `Llm` and `Db`; the compiler holds a table of what the standard library's namespaces use until the library is written in Cairn (Phase 5), and a call it can't see into is charged nothing. **Left open**: whether a constructor may declare `uses`. **Not built by it**: the module's own list of capabilities and what a host grants, which come with `extern`.

Record: [0061](../decisions/0061-the-uses-check-as-built.md). Spec: [chapter 3](../../spec/03-permissions.md#code-that-declares-nothing).

### 0062: `extend` on a type the program didn't declare

**Asked** by the fuzzer, on the `uses` check's first full run (seed 28). Decision 0061 had recorded one gap, held by a corpus program: a method that `extend int` adds wasn't resolved by the checker, so a call to one was charged nothing, and the build refused it. From that program the fuzzer deleted the method and kept the call, and the check still passed: since Phase 2, one such block anywhere had made the checker stop asking whether any member of any standard type existed. **Options**: refuse `extend` on these types, list the break as known, or build what the grammar had always allowed. **Chosen**: build it. The block's methods and properties are added to exactly the type written (`extend List<int>` says nothing of `List<string>`), checked like any call, held to their `uses` clauses, and compiled, static, generic and `async` ones included; a block can't replace a member the language gives the type (C0211); every other unknown member is C0203 again. **Left open**: a block's interfaces for such a type, and a sibling's bare name inside the block, which `this.` reaches (C0202 writes it).

Record: [0062](../decisions/0062-extending-a-type-the-program-did-not-declare.md). Spec: [chapter 1](../../spec/01-syntax.md#declarations).

### 0063: what a run is granted

**Asked** before the first binding could run: chapter 3 said a host grants capabilities and refuses a program that declares more, and decision 0048 that a program reaches only the JavaScript modules its host hands it, but neither said what `cairn run` at a terminal grants, or where it finds a module an `extern` names. **Options**: grant nothing unless asked; grant whatever the program declares, as Node or Python run a script; or the second and print what was granted. For modules: a list in `cairn.toml`, or Node's own resolution. **Chosen by the maintainer**: the first of each. `cairn run` grants nothing; `--grant Net` or `[run] grant = ["Net"]` grants, a wider grant covers a narrower one, and a program not granted enough is refused before it starts with exit code 2. The module lists what it declares in a `cairn.uses` section and the loader holds every host to it (`instantiate({ grant })`, `node app.mjs --grant Net`). `cairn test` gives the four stand-ins always; a test's `[Allow(Net)]` needs a grant too, and one that isn't granted isn't run, is named and counted, and doesn't fail. A `[modules]` table names each JavaScript module and where it comes from, and an `extern` naming another is an error when the project is checked. **Why**: the `uses` line is the program's word and a grant is the host's; otherwise an agent writing `uses Net` and a person typing `cairn run` give a program the network with nobody deciding to. **Built so far**: grants, for `cairn run`, `cairn test`, the loader and every host CI runs; `[modules]` comes with `extern`. **Left open**: grants narrower than a capability (Phase 5), and whether `cairn build` should compare a project's `[run]` list with the program.

Record: [0063](../decisions/0063-what-a-run-is-granted.md). Spec: [chapter 3](../../spec/03-permissions.md#at-run-time).

### 0064: memory at scale

**Asked** by the maintainer: Rust has no garbage collector, and services move to it for what a collector costs at scale, the slowest requests and the heap's headroom; should Cairn line up with it? Cairn can't tune the collector, which is the host's (decision 0003); it decides only how much a program allocates and in which of its two kinds of memory. **Options**: measure, then allocate less; memory freed per request, designed now; value records that skip the collector, now; or ownership and lifetimes. **Chosen by the maintainer**: the first, and a bar of 2× over 1.5× after weighing both. The collector stays; bulk data stays in buffers freed at the end of their block (0023); milestone 6 builds a server benchmark against the same service in native Rust, under load, with a stand-in model that answers at once; Cairn's slowest 1% of requests and peak memory must each stay within twice Rust's; a miss is traced to its cause first, and only one that is the collector's opens the choice between per-request memory and value records. **Why 2×**: on computation Cairn already takes 1.7 to 4 times Rust's time in the same engine for reasons that have nothing to do with the collector, and a JavaScript engine starts with a heap a native binary doesn't have, so a stricter bar could send the work to the wrong fix. **Left open**: the benchmark's load shape, and hosts other than Node.

**Measured**, 12 December 2026, once `Http.Serve` existed ([bench/serve](../../bench/serve/README.md)): one service that reads a question and a conversation as JSON, builds a prompt, asks a stand-in model and answers, in Cairn on Node, in TypeScript on `node:http`, and in Rust on axum and tokio, built natively. At 500 requests a second on a timetable, five rounds taking turns: the slowest 1% took 0.81 ms in Cairn, 0.48 in TypeScript and 0.34 in Rust; the processes held 204 MB, 93 MB and 3.9 MB; sent as fast as each answers they did 3,120, 6,716 and 19,109 a second. **Both halves of the bar miss**: 2.3× Rust on the slowest 1%, 53× on memory. **Neither is the collector's pauses**, which came to 77 ms in 25 seconds and never more than 4.3 ms at once. The time is the standard library's JavaScript side: a JSON reader written by hand (30% of the handler's work on the largest request), every record and list read made as a fresh array with each item defined (23%), text encoded to UTF-8 twice (12%), and a log record for each request. The memory is Node's own 53 MB before the first request, 13 times Rust's peak, and then allocation: 73 KB a request against TypeScript's 18, all of it freed (8 MB live after a full collection), under which the engine keeps a heap of 148 MB where TypeScript's is 21. **Ruled out by measuring**: running a handler on a stack of its own costs 20 ns a host call. **Not opened**: memory freed per request and value records, which the record reserves for a miss that is the collector's; this garbage is the loader's strings and arrays, which neither would touch. What the misses do open is left to the maintainer. **Dead ends in the measuring**: a load whose threads slept until each request was due woke 2 ms late; a load that reused its last connection left the others idle until Node closed them, and lost two requests in ten thousand; and Cairn's log written to a file stalled for 18 ms a write while the disk was busy, which first looked like the collector. **Measured again the same day**, after the three costs were cut (strings cut whole from the JSON text and paths built only for a document of the wrong shape; arrays made with their items in place and then assigned; UTF-8 encoded once) and after a fourth was found that the profile had hidden: `prompt.ToBytes().Count` made a buffer nothing could reach, which waited for the collector while the module's memory grew, 65 µs where a `let` cost 10. A buffer made in the middle of an expression is now freed where it has been read. The slowest 1% came to 0.70 ms against Rust's 0.36, **1.96×, inside the bar**; a request allocates 42 KB, from 73. **The memory did not move** (197 MB), and an independent research, [report M](../research/2026-12-12-server-memory.md), said why before it was measured: 128 MB is V8's young generation, sized by the machine and not by need. Started with `--max-semi-space-size=8` the service held 101 MB and was no slower; set from inside the running program the cap did nothing. What the memory bar is for a program on a JavaScript engine, where Node holds 53 MB before the first request, is the maintainer's to decide.

Record: [0064](../decisions/0064-memory-at-scale.md). Spec: [chapter 7](../../spec/07-runtime.md#compilation-model).

### 0065: lessons from Rust's adoption

**Asked** by the maintainer, pointing to a video on Laravel being rebuilt in Rust with coding agents, whose argument is that once agents write the code, Rust's difficulty stops mattering. That is Cairn's premise turned around. **Chosen by the maintainer**, all five lessons drawn from it: the model benchmark runs its tasks in Rust as well as Cairn, with the same models and hidden tests, before Phase 5's AI preview release, and publishes the result whichever way it goes; the server benchmark of 0064 also reports peak throughput, median latency at a normal load, CPU, deployed size and cold build time; the cost of values crossing an `extern` (milestone 6) and into TypeScript (milestone 7) is timed as each is built, after a project in the video moved its engine off Rust over that cost; the framework of 0044 refuses an endpoint that doesn't say who may call it; and the site says what memory safety leaves, with a figure read at its source. The video was read from an automatic transcript, and its numbers are recorded as its claims, not as facts. **Left open**: whether Cairn's primer makes the Rust comparison unfair, and whether Go joins it.

Record: [0065](../decisions/0065-lessons-from-rusts-adoption.md).

### 0066: twelve ideas from C++

**Asked** by the maintainer, of an independent research agent: what can Cairn take from C++, beyond what it already had (default comparisons, `[Deprecated]`, `std::expected`'s members, scoped buffers, contracts on the roadmap)? It proposed twelve, declined about twenty with reasons, and found five places where Cairn repeats a mistake C++ learned from. Three of its claims were confirmed against the compiler: misspelt attributes such as `[MaxLenght(3)]` passed silently, `s.Trim();` as a statement said nothing, and a list grew inside its own `foreach`. **Chosen by the maintainer**: all twelve. Built now in Phase 4: an unknown attribute is an error with the nearest name; a thrown-away result of a member that changes nothing warns, and `[MustUse("why")]` extends that to a program's own types; evaluation order is written into chapter 1 (left to right; in `x += f()`, `x` is read first, confirmed by a probe); `MapErr`; warnings for a list changed in its own loop and for `"n = " + 5`, which settles an open question in favour of interpolation. Later: `Std.Time` with typed durations and clocks (milestone 6), contracts always checked at a `[Tool]` or `public` boundary (Phase 7, after C++26's own argument over switching checks off), swapped-argument warnings, quantities like `Tokens`, list chains as one loop, `using` for any resource, suppressions with a reason, constants of records. **Left open**: the codes, and whether a thrown-away pure result should become an error.

Record: [0066](../decisions/0066-ideas-from-cpp.md). Research: [report C](../research/2026-12-07-cpp.md). Spec: [chapter 1](../../spec/01-syntax.md#expressions).

### 0067: fourteen ideas from PHP and Laravel

**Asked** by the maintainer after the Laravel video (0065), of a second independent agent: what can Cairn take from PHP and Laravel? It ran the compiler and found three of PHP's old mistakes in Cairn. The worst was confirmed again: an implementation may rename its interface's parameters, and since any call may name its arguments, `p.Price(cents: 5, qty: 2)` gave 25 through the interface and 52 on the record, with no error. **Chosen by the maintainer**, all fourteen, as recommended: built now, an implementation keeps its interface's parameter names (an error with a certain fix), and `+` between a string and a non-string becomes an error, changing 0066's warning, because `1 + 2 + "x"` is `"3x"` while `"x" + 1 + 2` is `"x12"`, which PHP 8 had to fix. Later: request handlers that share nothing between requests, designed with `Http.Serve` (Laravel Octane's documented failure), capability ceilings per namespace, configuration as a typed record checked at load, a warning for a query in a loop, Laravel's lessons for "who may call", warning baselines, agent guidelines shipped by packages (after Laravel Boost), `cairn dev`, upgrade guides as data, decoding through a type's own check, jobs as durable functions, one validation-error shape. **Left open**: where a handler's "changes" ends for collections, and catching a renamed parameter across packages before Phase 8.

Record: [0067](../decisions/0067-ideas-from-php-and-laravel.md). Research: [report D](../research/2026-12-07-php-laravel.md).

### 0068: what JavaScript's and Python's security history teaches

**Asked** by the maintainer, after C++ and PHP: which languages to study for their vulnerabilities. Two independent agents went, one to JavaScript, Node and npm, one to Python, PyPI and the AI-agent frameworks. Four of their findings were confirmed against the compiler: a polluted `Object.prototype.grant` made the loader run a program nothing granted (decision 0063's rule, built that day); the loader's pattern for `double.Parse` took 1.8 s on 20,000 digits and a letter; three lambdas made in a `for` loop all saw 3 (decision 0019's rule); and doubling string constants made `cairn check` use memory that doubled with each line, 24 GB at thirty. **Chosen by the maintainer**, everything, as recommended. Fixed now: the loader reads only its own options and builds imports with no prototype; the pattern can't backtrack; a constant's text is capped at 64 KB (C0244); each turn of a `for` loop has its own variable; CI runs only two named install scripts. Decided for milestone 6's `extern` boundary: no coercion and one read for each value crossing, own properties only, `Bytes` copied, an import namespace per capability, decoding limits with no panics, `[modules]` pinned by hash. Later: sealed traces and no approvals replayed into live runs, `Net` kept from private addresses, file confinement, secret scrubbing (Phase 5); model-written SQL only through the checker, templates by name, a lethal-trifecta warning, pinned MCP tools (Phase 6); contracts checked everywhere (Phase 7); lockfile and package checks (Phase 8).

Record: [0068](../decisions/0068-lessons-from-javascript-and-python-security.md). Research: [report E](../research/2026-12-07-javascript-npm.md), [report F](../research/2026-12-07-python-ai.md).

### 0069: `extern`, first cut

**Asked** by building milestone 6's second piece, the bindings decision 0048 designed, under 0063's rule for modules and 0068's for crossing. Until then an `extern` was parsed and ignored. **The builder's calls**: an `extern` is a function to the checker, so calls are checked and its `uses` clause charged like any other; `[Js(...)]` gives the JavaScript name (the Cairn one when left out), `module:` and the flags; errors C0270 to C0276 cover a missing or wrong attribute, a missing `uses` clause, a global or member without `Ffi`, types that can't cross, functions from JavaScript without a `uses` clause, and in a project a module `cairn.toml` doesn't list. Each binding is an import in its module's own namespace (`js:shapes`), so the engine refuses one the host didn't hand over. The first cut crosses numbers, `bool`, `string` and `void`, checked and never converted: `parseInt("x")` bound as an `int` stops the program, naming the binding, where a conversion would have made it 0. `cairn run` hands over files listed in `[modules]`, or `--module` for a file on its own. **Left for the next cut**: records, lists, options and `Result<T, JsError>` crossing, functions handed over, `async extern`, `extern class`, `JsValue`, npm packages.

Record: [0069](../decisions/0069-bindings-checked.md). Spec: [chapter 7](../../spec/07-runtime.md#javascript-interop).

### 0070: `extern`, second cut

**Asked** by building on 0069: records, lists, options and `Result`s had to cross, and a Wasm GC value can't be read from JavaScript, nor a JavaScript object from Wasm. **The builder's calls**: between the module and the loader a value travels as plain arrays and numbers (a record as its fields in order, an enum case as its number, `None` as `undefined`, a `Result` as `[tag, value]`), taken apart and built back by two functions the code generator makes for each type from fourteen small imports; the loader turns that form into chapter 7's shapes and back from descriptors in `cairn.externs`, and is the one place a value from JavaScript is checked: never converted, read once, own properties only, 64 deep and a million items at most, copied fresh going out. `Result<T, JsError>` makes an exception or a wrong value an `Err` naming where; `JsError` is a record the language declares. A polluted `Object.prototype` and a getter that changes between reads were tried against it and held. **Left**: maps, enums with data, `Bytes`, functions, `async extern`, `extern class`, `JsValue`, npm.

Record: [0070](../decisions/0070-extern-compound-values.md).

### 0071: `extern`, third cut

**Asked** by the rest of chapter 7's table: maps, sets, enums with data, generic records and `Bytes`, the values left after 0070 (functions, `async extern`, `extern class` and `JsValue` are handles, and go to a fourth cut). **The builder's calls**: a map or a set whose key JavaScript compares as Cairn does (a string, a whole number, a `bool`, an enum with no data) is a `Map` or a `Set`, any other an array of pairs or items, and a key given twice coming in is refused, found by writing each checked key as text in the loader; an enum with data is `{ kind, ...fields }`; `Bytes` is copied each way, through the buffer functions the module already exports, and may be 256 MB. The loader knows a `Map`, a `Set` or a `Uint8Array` by the engine's own getters taken at load (`Map.prototype`'s `size` throws on anything else) and reads them with the built-ins it took then, by index, never through an iterator. **Tried against it**: a binding returning a `Map` subclass that lies about its size and entries, replacing `Map.prototype.entries`, `Set.prototype.values` and the array iterator before it returns, defining `length` on a `Uint8Array`, and keeping a `Bytes` it was handed. Cairn got what each held, nothing replaced was called, and what JavaScript kept was a copy. The test's first count of calls was Node's own crypto code, loaded when the program drew its hash seed. **Left**: functions handed over, `async extern`, `extern class`, `JsValue`; `Buffer<T>` other than `Bytes`, and `Deque<T>`.

Record: [0071](../decisions/0071-extern-collections-and-bytes.md).

### 0072: serving, state and caches

**Asked** by the maintainer: what GraphQL, and Redis and Memcached, should teach Cairn. Two independent agents (reports G and H). **Found and checked**: a function with no `uses` kept answers in a top-level `Map` and gave Bob the answer written for Alice, though chapter 3 called it pure; a misspelt `"dryRun": true` decoded as `DryRun: None`, and of two equal keys the last won; one panic ends every request in flight. **Chosen** (everything, as recommended): before anything serves, the checker finds functions that keep state and a handler, durable function or tool refuses them; request bodies are JSON sent on purpose, decoded strictly, with a browser's cross-site write refused; a panic ends its own request, and no response shows a stack; loopback and `no-store` by default, with limits before the caller is known; a cancelled call never leaves its connection to the next caller; `Patch<T>`; `[Deprecated]` on fields, parameters and cases; `--emit wire`. Phase 5: `Std.Kv`, a store the host holds, with typed keys, lifetimes, `GetOrAdd` and no locks. Phase 6: code mode priced before it runs, the viewer from the host through `context:`, reuse that keeps provenance. **Not taken**: a GraphQL server or schema language, runtime field selection, introspection, Redlock, `EVAL`, a semantic cache in the library.

Record: [0072](../decisions/0072-serving-state-and-caches.md).

### 0073: logging

**Asked** by the maintainer: logging, Datadog included, very easy to set up and of the best industry standard. One independent agent (report I). **Found**: no single standard for a line, but OpenTelemetry's data model, OTLP for export, its attribute names, and the keys Datadog, the Collector and Elastic read from JSON without setup; and, checked, a newline in a printed value forges a second line. **Chosen** (everything): `Log.Info($"...")` in the prelude, using nothing, its message a template the compiler splits into named, typed attributes; records that are OpenTelemetry's; pretty on a terminal, JSON lines on stderr otherwise; request ids and W3C trace context carried on the task tree; nothing in a value read for directives and every control character escaped; never blocking, bounded, a disabled level costing nothing; one line per request; a catalogue of events for review. Phase 5: a `Secret` can't be logged, `[Personal]` on a type, and Datadog or OTLP export owned by the host, one line in `cairn.toml` with the key in the host's environment. **Not taken**: `uses Log`, appenders written in Cairn, lookups, more than four levels, a Datadog-specific API.

Record: [0073](../decisions/0073-logging.md).

### 0074: what Lean teaches

**Asked** by the maintainer: how much of Lean is useful. One independent agent (report J). **Found**: models write correct code 61 to 73% of the time and proofs under 5% (VERINA); a hole's full context in a small new language roughly tripled test performance; Cedar found 21 bugs with property and differential tests against 4 with proofs; and, checked, `[Range(1, 5)]` let a 9-star review build. **Chosen** (everything): little of Lean the language and much of its workbench. Holes show their whole goal; the spec's code blocks are checked; `cairn why todo` and what each public function rests on; a weakened test or schema limit reported in review; a `fill` tool; an outline-then-fill condition in the benchmark; `fuzz` blocks moved to Phase 5; record invariants in Phase 6; contracts checked at run time and decided when constant, never by an SMT solver. **Not taken**: dependent types, tactics, SMT, termination checking, macros, coercions, reference counting (on Wasm GC it would free nothing).

Record: [0074](../decisions/0074-what-lean-teaches.md).

### 0075: crash trails and checked proofs

**Asked** by the maintainer, mid-way through `Log`: breadcrumbs like Angular's, or better; and whether zero-knowledge proofs belong in Cairn at all. Two independent agents (reports K and L). **Found**: "breadcrumbs" is a navigation trail and also a crash reporter's trail of recent events, and Cairn had neither (the `DEBUG` record before a panic was never made, and nothing joined a record to the panic); proving needs GPUs and gigabytes, replay already verifies a Cairn program's own run, and every identity format signs with P-256, which Cairn didn't plan; StarkWare's Cairo, a ZK language, is one letter away. **Checked and held**: a field named after its own type hides the constructor (C0207), `Some(record)` as an interface option is C0301 when built, `uses Nothing` on an `extern` says C0262 twice. **Chosen** (as recommended): a crash trail the host keeps for each request (every `Log` call, written or not, and every capability call, names and numbers only) carried by the panic's record, a 5xx, a failed test and an agent's failure (milestone 7); `agent.Steps`, typed and without content (Phase 6); error traces from the call that failed (Phase 5); P-256 verification, the algorithm set by the key's type (milestone 6); rules for any proof verifier; pure WebAssembly modules bound with no capability; signed run receipts that `cairn replay --verify` checks; a provider's evidence on a model's reply; and "not StarkWare's Cairo" in the FAQ. **Deferred**: keeping failed requests' recordings (Phase 5 has to settle its privacy), navigation crumbs (the framework), credentials and ZK age proofs (after v0.1). **Not taken**: a breadcrumb API, hooks on crumbs, values in crumbs, a proving API, Cairn as a circuit language, a zkVM backend, ZK in the positioning.

Record: [0075](../decisions/0075-crash-trails-receipts-and-checked-proofs.md).

### 0076: names from stone

**Asked** by the maintainer: what the framework of decision 0044 would be called, a synonym of stone or rock, since a cairn is a pile of stones; and, as stones stack into a cairn, several frameworks could stand on Cairn. **Set aside**: names AI or developer tools already own (Bedrock, Granite, Keystone, Slate, Pebble, Flint, Tor, Rock, Basecamp, Trailhead), and stone words that read badly for something one builds on (Scree, Talus, Cobble, Menhir). **Chosen**: Dolmen, standing stones with a capstone, a shelter built of stone, for the framework; Lintel (a framework for interfaces), Quarry (where packages come from) and Basalt (a host outside JavaScript) kept for Cairn, each use settled when its work begins. Nothing registered or published.

Record: [0076](../decisions/0076-names-from-stone.md).

### 0077: time and randomness

**Built** for milestone 6, the design chosen by the maintainer: `Std.Time` (`Duration` in whole nanoseconds printed as Go prints one, `Instant` in UTC written and read as RFC 3339, `Stopwatch` on the clock that never goes backwards, `Time.Now`, `Time.Sleep`, `task.WithTimeout`) and `Std.Random` (`Random.Int` with C#'s bounds, `Double`, `Bool`, `Pick` as a question, `Shuffle`, `Bytes`, `Id`), the first namespaces written in Cairn. Each is a file carried in the compiler with a file number past any project's, joined to a program that opens it with `using`, its bodies checked once by the compiler's tests; only its code reaches the loader, through `Host.X(...)`, checked as ordinary signatures so `await` and `uses` hold. A file that doesn't open a namespace doesn't see its types, and C0202's certain fix adds the line. `cairn test` gets a virtual clock that moves only when every task waits (a 30-second timeout is tested in four milliseconds) and a seeded generator. **Found on the way**: a sibling static method can't be called by its bare name in a static method, which C# allows; to be fixed. **Not in it**: time zones and dates, a seeded generator as a value, ticks.

Record: [0077](../decisions/0077-time-and-randomness.md).

### 0078: requests and serving

**Asked** of the maintainer, after a design round: what decisions 0046, 0048, 0064 and 0072 left open for `Std.Http`. **Found by trying the compiler**: chapter 7's own `Http.Serve(request => Response.Text(...))` couldn't check, a plain lambda being refused for a `Func<Request, Task<Response>>`; example 07 decodes `full_name` into `FullName` with nothing saying how; `async extern` checks but doesn't build. **Chosen**: requests out that carry a 30-second timeout, a 10 MB cap and at most 5 redirects the loader follows hop by hop, with any status `Ok`; `Request` and `Response` types, a handler being a function a test calls directly; JSON written in camelCase, read exactly by a server and tolerantly by a client (case, `_` and `-` ignored), `[Name]` brought forward from Phase 6; a plain function accepted wherever a task-returning one is wanted. **Order**: `async extern` first, so `Std.Http` is Cairn over the loader's own functions; then JSON, the client, serving, the benchmark against Rust; streamed bodies in a second cut. **Left**: WebSockets, cookies, forms, `--emit wire`.

**Built**, in the record's order (`async extern`, a plain function where a task-returning one is wanted, JSON, requests out, `Http.Serve`), `Std.Http` being a file of Cairn over two modules of the loader's own. **Serving as built**: each request in flight has an instance of the program to itself, from a pool of 16 with a bounded queue of 256 behind it, both provisional until the benchmark; an instance runs the entry file up to `Http.Serve`, then asks the host for one request after another. Before the handler: a `431` for too many headers, a `403` for a `POST` a page on another site could send unasked, a `413`, a `400` for a body that isn't UTF-8. Going out: `no-store` unless `Public` and neither `Authorization` nor `Cookie` was read, `Vary` from the headers read, a header that would start another dropped. A panic ends its request with a `500` that carries a request id and nothing else, and its instance, which is replaced. An interrupt stops the listening, answers what is in flight with a `503`, and lets the program finish. A handler that keeps state is C0295, a lambda's variable from outside itself included. **Found by running it on every host**: `workerd` cancels what one request started when another request wakes it, so an instance waiting there for its next request failed every second one; and an instance let go while paused is never freed, about 45 KB a request and a hang near the 16,000th. So in a worker each request has an instance made for it, which finishes the program before its answer goes out. **Found on the way**: `?` converting through `From`, specified since Phase 2, had never been compiled (built, with C0214); `opaque` didn't hold for the standard library's own types (fixed). **Not built**: streamed and binary bodies, an address off the machine, the benchmark against Rust.

**The pool and the queue, sized** by the benchmark of 0064 ([bench/serve](../../bench/serve/README.md)): an instance costs about 110 KB at rest and 0.6 ms to make; a process with 256 requests in flight, each waiting a second on its model, held 162 MB, and with 1,024 held 347 MB. Behind a pool of 16, a queue of 256 refused nothing and had half its requests wait 4.4 seconds; a queue of 16 answered every request it kept within 2.0 seconds and told the rest `503` at once. So the defaults went from 16 and 256 to **256 instances and a queue as long**: a request that waits for a place waits about as long again as one takes.

Record: [0078](../decisions/0078-http-requests-and-serving.md).

### 0079: the server's bars, by kind of host

**Asked** by the maintainer, of the benchmark's memory: 204 MB against Rust's 3.9 is unacceptable; research how to bring it down; and then, before choosing, whether a bar of 1.5× Rust on speed and twice on memory is unreasonable or not possible. **What the numbers said** ([0064](#0064-memory-at-scale), measured): after the loader's costs were cut the slowest 1% was 1.96× Rust's, inside 0064's bar, and the memory 51×, which nothing Cairn does can bring inside it on Node, where the engine holds 53 MB before the first request. An independent research ([report M](../research/2026-12-12-server-memory.md)) inferred from V8's source that most of the growth was the young generation at the size the machine allows; measured the same day, 128 MB of the 197 was, and a cap of 8 MB (`--max-semi-space-size=8`) gave 101 MB with no time lost. **Chosen**, of four: on a JavaScript engine Cairn is held to the same service in TypeScript on the same host, the slowest 1% within 1.25× and peak memory no more; `cairn run` starts Node with the young generation capped; Rust stays on the page as a fact; and the maintainer's numbers, 1.5× Rust on the slowest 1% and twice its memory, become the target of a native host, which a spike on Wasmtime has to measure before anything is promised or built. **Rejected**: twice Rust for every host (a bar every program on that host misses says nothing about Cairn); TypeScript alone, with no bar against Rust (it gives up why 0064 measured against Rust at all); a native host built now, on an estimate of 10 to 20 MB that nobody has measured and that is already over twice 3.9. **Both halves of the new bar miss on the day it was set**: 1.43× TypeScript on the slowest 1%, and 2.1× on memory, or 1.1× capped. **Kept from 0064**: the collector, no lifetimes, a miss naming its cause first, and a change to the memory model opened only by a miss that is the collector's. **Open**: the two numbers, proposed as an example and accepted with the option; how an owner overrides the cap; the spike's length; bars on Bun, Deno and `workerd`. **Not built** when the record was accepted: the cap in `cairn run`, and the spike. **The cap was built the next day**: `cairn run` passes `--max-semi-space-size=8` unless `NODE_OPTIONS` already names a size, tested by a program that asks its host what it was started with, and the benchmark starts Cairn the same way. A full run held 100.7 MB against TypeScript's 92.6 (1.09×) and 199.3 MB uncapped; its times were not kept, a browser's graphics process having had a core of the machine to itself throughout. The run that evening, on a quiet machine, is the record (`bench/serve/results/2026-12-13.json`): 101 MB against 92, and the slowest 1% at 0.67 ms against TypeScript's 0.49, 1.38× where uncapped was 1.43×. Both halves still miss. **Then the next cut was measured before it was built**: a request held the server's thread for 168 µs against TypeScript's 90, and of the difference about 35 µs went before the handler ran, 13 to 21 on the log record, and 30 on the handler's own work, JSON reading being 13 of a request's 168. `Json.Read` was made one pass all the same (4.3 µs for 7.5), with the old reader kept for every text out of its type's order and for every error, and the loader's array of blank items made quick (0.8 µs to 0.02 at twelve items): 158 µs a request, and 96 MB for 101. **The 35 µs went next**, timed piece by piece: the request's log record is written once its answer has been handed to the connection, a list from JavaScript is checked without `defineProperty` on every item or a path built for every place, and a body is decoded by Node's own check. 130 µs a request, the server that only answers `ok` under what TypeScript's whole service takes, and the slowest 1% at 1.20× TypeScript's with Low Power Mode off, inside the bar for the first time. **The record followed that evening**, Low Power Mode on (`bench/serve/results/2026-12-13b.json`): 0.59 ms in every round against TypeScript's 0.49, 1.22×, inside the bar of 1.25×; 98.3 MB against 93.0, 1.06×, the half that still missed. **The memory followed that night** (`bench/serve/results/2026-12-13c.json`): 82.8 MB against 91.9, 0.90×, and the slowest 1% 0.57 ms against 0.49, 1.17×, inside both bars for the first time. Two causes, found by measuring from inside the engine. The loader wrote a function for each wait straight onto a property (`task.wake = () => ...`), which V8 allocates in the old generation: 43 bytes of garbage there for every awaited promise, handed through a variable now. And `Http.Serve` called its handler through a function value, which started a task for every call, on a stack of its own, the engine leaving 110 to 257 bytes of each stack in the old generation until a full collection. A function value that gives a task now carries a second way in, which runs it on the caller's stack, and `await f(x)` calls that; the spec's chapter 4 had said a function value always starts a task, and decision 0047's rule, that a call awaited where it is made is a plain call, now holds for it too. The first fix alone changed nothing in the server; the second took its peak from 96 MB to 85. Of the path to a handler: the test written for the list found a fault older than the change: a record's fields, and a map's and a set's items, were written to an empty array, so a setter a binding had put on `Array.prototype` took them and the program read what its getter gave. Fixed, and held by a test.

Record: [0079](../decisions/0079-the-servers-bars-by-host.md).

### 0080: the TypeScript the server's bar is against

**Found** by an independent review on 14 December 2026, the day after the record put Cairn inside both halves of [0079](#0079-the-servers-bars-by-kind-of-host)'s bar (1.17× on the slowest 1%, 0.90× on memory): the benchmark started TypeScript as `node service.ts`, as 0079's words have it, and Node's type stripper is about 25 MB of that process for as long as it runs. **Measured** the same day: TypeScript from its source 92.1 MB at peak, the same file with its types taken out first 67.1 MB, Cairn 81.8 MB. Against TypeScript as it is deployed Cairn was 1.22× on memory, over the bar, and about 1.18× on the slowest 1%, inside it; the record taken after the decision (`bench/serve/results/2026-12-14.json`, a noisier run) has 1.25× (84 MB against 67) and 1.22× (0.59 ms against 0.49). **Chosen** by the maintainer, of three (keep `node service.ts`; the compiled version; both as two bars): the yardstick is the same service **compiled to JavaScript before it runs**. The two numbers stay, 1.25× and no more memory. The memory half is a miss again and the record says so; TypeScript run from its source is still measured in every run and shown, as a fact and no bar. **Why**: a bar is for the comparison a reader takes it to be, and one met by a margin that is the other side's tooling says nothing about Cairn. The same review, and two beside it on the loader and the compiler, found fifteen confirmed defects, ten in the loader and five in the compiler, all fixed and fourteen with a test ([journal](journal.md), 14 December). **Put off**, by the maintainer the same day: closing the memory gap waits for Phase 8, with `Split` and `Trim` in the module and a cheaper log record. **Open**: where the 13 MB more that Cairn grows by under load is.

Record: [0080](../decisions/0080-the-typescript-the-bar-is-against.md).

### 0081: a namespace written in full still needs its `using`

**Found** while going through milestone 6's gaps on 14 December 2026: `Std.Json.Json.Write(order)` passed `cairn check` and then failed to build with C0301, a message about something else; `Std.Time.Duration` as a type and `Std.Http.HttpError.TimedOut` as a pattern were "unknown type". **Why it fell between two rules**: chapter 6 says any declaration can be named in full with no `using`, which is how a project's own namespaces work; [0077](#0077-time-and-randomness) says a file sees a standard namespace's types only if it opens it, because a `using` line is what joins that namespace's code to the program. **Chosen** by the maintainer, of three (keep chapter 6's rule for the library too, by joining a namespace on any use of its full name; require the `using`, with the full spelling then meaning the short one; refuse the full spelling for the library): the second. Written in full, a standard name means what the short name means in a file that opens the namespace, in an expression, a type and a pattern alike; without the `using` it is C0202 or C0201 naming the namespace, with the line to add as a certain fix. **Why**: a check that passes and a build that fails is the one thing the compiler promises not to do; and making the full spelling join the code would move the list of namespaces a program carries out of the `using` lines and into every expression, to buy a spelling that says `Json` twice. **Open**: what a call into the library is charged is still read off the names it is written with, so `Std.Time.Duration.Milliseconds(1500)`, which is arithmetic, is charged `Clock`.

Record: [0081](../decisions/0081-a-namespace-in-full-still-needs-its-using.md).

### 0082: bodies of bytes

**Owed** since [0078](#0078-requests-and-serving), which named `Body.Bytes`, `Response.Bytes`, `request.Bytes()` and `response.Bytes()` and put them off to streamed bodies; none was built, and a client read a response of bytes "one character a byte". **In the way**: chapter 7 refused any request body that isn't UTF-8 with a `400` before the handler, so `request.Bytes()` could never have held an image. **Chosen** by the maintainer, of three (the content type decides; every body bytes, decoded on demand, with the `400` gone; the `400` kept for all): the first. A body sent as text (a `text/` type, JSON, a URL-encoded form, or no type) is refused when it isn't UTF-8, as before; any other type reaches the handler as its bytes, `multipart/form-data` among them. `Text()` of bytes reads what isn't UTF-8 as U+FFFD, as a browser's `text()` does, on the server and now on the client too, where the one-character-a-byte stand-in went; `Json<T>()` of bytes that aren't UTF-8 is an `Err`. A buffer handed to `Body.Bytes` or `Response.Bytes` is copied, and `Bytes()` gives a buffer of the caller's own, because a Cairn buffer can be freed by its owner between a handler's return and its bytes going out. A request of text carries no buffer: the loader marks one of bytes and hands its bytes over apart, so the path the benchmark measured is unchanged. **Why**: uploads (a picture, a recording, a PDF) are what an AI service takes in, and the content type is what the caller said the body is. **Open**: streamed bodies, 0078's second cut, which needs its own decision; reading back the bytes of a `Response` a handler made, which can't be an instance `Bytes()` beside the static `Response.Bytes`.

Record: [0082](../decisions/0082-bodies-of-bytes.md).

### 0083: streamed answers

**Designed and built** on 14 December 2026: the second cut [0078](#0078-requests-and-serving) gave one line to. **Tried first**, on the compiler as it stood: a record carries a stream out of the handler that made it, the caller pulls it after the handler has returned, and leaving the loop cancels the producer where it stands; and a stream of `Result`s fed by an `async extern` reads with `item?`. So nothing in the language changes. **Chosen** by the maintainer, the first of each of four questions. *Shape*: a handler returns `Response.Stream`, `Response.Lines` or `Response.Events` and the host pulls it, over a writer handed to the handler, which would stop a handler being a function a test can call. *Failure*: a stream that can fail is a stream of `Result`s whose failure is its last item, over a stream that ends and is asked afterwards (forgotten, a cut-off reply is taken for a whole one) and over a panic; chapter 5's `Llm.Stream` becomes `Stream<Result<string, ModelError>>` with it. *Directions*: answers on both sides, a client reading one with `Http.Stream` as bytes, lines or server-sent events; streamed request bodies stay open, a client's being impossible on two of the engines promised. *Limits*: 30 seconds of nothing moving, on either side, and none on length. **What the host owns**, so that generated code can't forget it: it asks for the next item when the last has been taken ([0072](#0072-serving-state-and-caches)'s "waits for its reader"), a reader who leaves cancels the producer and the model call behind it as leaving a loop does ([0060](#0060-streams)), and a panic halfway cuts the connection so the answer never ends cleanly. Events can't have a field forged by their data, are never `Public`, and get a comment line after 15 quiet seconds. **For tests**: `response.Received()` is the client's view of a handler's answer with no network, which also reads the bytes [0082](#0082-bodies-of-bytes) left unread. **Built the same day**, on Node, Deno, Bun and `workerd`. Two things found while building it that the record didn't foresee: reading a streamed body needs no capability, because the readings are made inside `Http.Stream`, which has `Net`, and pulling one is taking the next item of work already asked for ([0048](#0048-uses-checked-and-the-first-bindings)); and a reader that leaves a loop at a `yield` never calls into the loader again, so each reading holds its request with a task it never awaits, which the language cancels when the reading ends, however it ends. An answer nobody starts to read is ended after `idle`. **Open**: streamed request bodies, WebSockets, reconnecting to events, and whether the language should know a failing stream.

Record: [0083](../decisions/0083-streamed-answers.md).

### 0084: a stop lets the requests in flight finish

**Found** on 14 December 2026, writing the guide to deploying: chapter 7 said that on a stop "a request in flight gets a `503`, `Http.Serve` returns in each instance, and the statements after it run", and the second half didn't hold where the first did, because cancelling an instance's tasks cancels the call of its `main` waiting in `Http.Serve`. **Chosen** by the maintainer, of two (let the requests in flight finish, with a limit; keep cancelling at once and correct the spec): the first. A stop takes no new request, answers what hasn't begun with a `503`, lets each request in flight finish and a streamed answer run on, for up to 10 seconds the host sets (`serve.drain`), and then cuts off what is left as before; every instance's `Http.Serve` returns and the statements after it run. **Why**: it is what `Shutdown` in Go, `close()` in Node and every orchestrator's grace period mean by a stop; a model's answer is the slow request, and cancelling it at a deploy throws away tokens already paid for; the limit keeps a stop a stop. **Built the same day.** Closing the listener had to be split from dropping its last connections: Node's server was told to close every connection 250 ms after the stop, and Bun's was stopped with `stop(true)`, each of which would have cut what the stop now lets finish. With it, `cairn run` hands `SIGINT` and `SIGTERM` sent to it alone on to the program, and the loader takes the same signal twice within a second for one, since a terminal's Ctrl-C reaches both.

Record: [0084](../decisions/0084-a-stop-lets-requests-finish.md).

### 0085: the bindings' fourth cut

**Designed, not built**, on 14 December 2026: what [0048](#0048-uses-checked-and-the-first-bindings) named for `extern`'s last cut and three cuts hadn't reached. **As the compiler stood**: `extern class` didn't parse, a function type or a `JsValue` in an `extern` checked and wouldn't build, and the loader refused every entry into a program while it was calling JavaScript, so a borrowed function is the one way in that [0068](#0068-what-javascripts-and-pythons-security-history-teaches) had named. **Chosen** by the maintainer, the first of each of four questions. *A host object's members* are `extern` methods in its class's body, `picture.Rotate(90.0)`, over 0048's free functions that take the object first: this amends 0048's wording and none of its rules (a handle with no fields; `Ffi` for a member outside the standard library). *A `JsValue`* is held, passed back, and converted with `value.As<T>()`, which checks it and gives a `Result`; no reading by property and no calling by name, which would be checks made at run time on names nobody checked. *Functions*: borrowed only, for the length of the binding's call, with what happens later arriving as a stream from an async iterable; a function JavaScript keeps stays allowed by 0048 and unbuilt. *The page*: a small kit, enough for a form or a chat page, over the canvas as well or nothing in this milestone. **Decided with them**: what JavaScript passes a borrowed function is checked as any value coming in; one handed to a plain `extern` can't wait; a member binds the method of its own name in camelCase; a value coming in must be an instance of the constructor the class names, where it names one; a host stream fails as its type says ([0083](#0083-streamed-answers)); and the page kit takes text and never markup, refusing a `script`, an `on...` attribute and a `javascript:` address, so a model's output put on the page is text. 0048's open question about an event sometimes let through is settled by the event's key for now. `Std.Crypto`'s keyless part ([0036](#0036-cryptography-from-the-platform)) is built with the cut as already listed. **Open**: kept functions and functions from JavaScript, a page in a test, the canvas, and markup through a type that says it was made safe.

**Built** on 14 and 15 December 2026, in the order the record set, each piece pushed with its tests before the next. *`extern class`*: a class to the checker with no constructor and only `extern` members (C0277 for anything else, C0207 for making one), the JavaScript object itself to the code generator, members bound by kind (`get:`, `set:`, `new:`, static), and a value coming in checked with the language's own `instanceof` against the constructor named. *Borrowed functions*: the function value passed as itself, a way in exported per function type, and the loader's wrapper checking what JavaScript passes and revoking it when the call ends; a panic in one is kept and thrown again by every binding it passes through, so JavaScript can't catch it and carry on. A function that waits, handed to an `async extern`, is still refused by name. *`JsValue`* had been a name with no rules, which fitted anything; it is now a class the language declares, and `As<T>()` is compiled as a binding of the loader's own, so its checks are a result's (C0278 for the rest). *Host streams*: four imports and a producer the code generator writes; leaving the loop calls `return()`. *`Std.Crypto`'s keyless part*, over the loader's `cairn:crypto`: `Equal` compares HMACs under a key made for the call, and a host lacking an algorithm panics rather than call a good signature forged. *`Std.Dom`*, over `cairn:dom`: `Element` an `extern class` with its kit in an `extend` block; what reads the page is a method (`Text()`, `Body()`), since a property can't say what it uses; driven in each browser by `tests/host/dom.crn`. And the example the record asked for: [13-chat-server.crn](../../examples/13-chat-server.crn) and [14-chat-page.crn](../../examples/14-chat-page.crn), run together in Chromium.

Record: [0085](../decisions/0085-bindings-fourth-cut.md).

### 0086: milestone 7's scope and order

**Decided** on 15 December 2026, the day milestone 6 was merged. Milestone 7's plan was [0049](#0049-npm-and-typescript)'s, the compiler on npm and a `.crn` file imported into TypeScript; seven later decisions had each put more into it, and none of it was built. **Chosen** by the maintainer: one milestone in three parts, in order, with one pull request: npm and TypeScript first (0049, with [0068](#0068-what-javascripts-and-pythons-security-history-teaches)'s pinned npm modules), then logs and tracing (`Log.With`, request ids and `traceparent`, the panic's record, the crash trail of [0075](#0075-crash-trails-and-checked-proofs), `--emit logs` and `--emit wire`), then agent tooling (`cairn init --agent`, the ledger of what code rests on and the `fill` tool of [0074](#0074-what-lean-teaches)). `cairn dev` goes to Phase 8. Two of 0049's open questions are settled: a module imported into TypeScript stays finished after a panic, and a `long` is always a `bigint`. **The first part's order**: checked exports, then the `.d.ts` and `cairn types`, the package, the plugin for Vite and Rollup, pinned npm modules, the starter and a worked example, the measurements, and publishing, whose first run waits for the maintainer.

Record: [0086](../decisions/0086-milestone-7-scope-and-order.md).

### 0087: logs and tracing, milestone 7's second part

**Decided** on 17 December 2026 and built the next day, after the npm part. Four questions 0073 hadn't settled were put to the maintainer, who **chose** the recommended answer each time. `Log.With` names its attributes as a message's holes are named (`Log.With(order.Id)` gives `order.id`), not by named arguments. It is one of its function's own statements (C0300) and lasts until the function returns by any way out. A served request takes a valid incoming `traceparent`, as the standard does by default, but its request id stays the server's. A request going out sends `traceparent` only to hosts listed in `CAIRN_TRACE_TO`, none by default, which **amends** 0073's "every request but a model provider's". A release build keeps `Debug` unless `[log] release` says otherwise. **Also built:** the panic as one `FATAL` record carrying [0075](#0075-crash-trails-and-checked-proofs)'s crash trail, which holds names and numbers only; and `cairn check --emit logs` and `--emit wire`, both also in `--emit reach`, so the pull-request Action reports changes to either. The loader reads the running task from the module's own `cairn.task` global, so no call into the host changed shape. **Found on the way:** in an `async` function `?` returned without cancelling the tasks the function had started, which `return` did; fixed. **Weighed and kept:** research O suggested this part could wait behind code mode, and the maintainer chose to finish it first.

Record: [0087](../decisions/0087-logs-and-tracing-as-built.md).

### 0088: agent tooling, milestone 7's third part

**Decided and built** on 18 December 2026, the last part of milestone 7. Three questions went to the maintainer, who **chose** the recommended answer each time. `cairn init --agent` owns one marked block of `AGENTS.md` and touches nothing else, in place of a file of its own; `--check` holds the block to the code. Only the project's own `agents/*.md` are composed in: text a dependency ships would become instructions to the agent, so that waits for Phase 8's packages. And it writes no file that starts a program. **Also built:** the ledger of [0074](#0074-what-lean-teaches), where `cairn why todo` (and `panic`, `Unwrap`, `extern`) answers as `cairn why Net` does, `--emit reach` says what each public or `[Tool]` declaration rests on, and hover and the `interface` tool mark what reaches a hole; and `fill` in `cairn mcp`, which tries up to ten candidates in a hole's place, checks each in the server's own copy of the text, and runs the tests on those that check with nothing granted. The file on disk is never written. **Rejected:** reading guidance from pinned npm packages now, and writing a `.mcp.json`.

Record: [0088](../decisions/0088-agent-tooling-as-built.md).

### 0089: the last thirty-five research proposals but the wedge's

**Validated** on 18 December 2026, the day milestone 7 merged, as the first work of milestone 8. Fifty rows of [the research index](../research/README.md) were still owed a verdict; this record takes the thirty-five from reports A, B, C and N, and leaves report O's fifteen for a record of their own. Agents that only fetched the cited addresses held each claim against its page: of the sources behind these rows eight held, eight held in part and four could not be read. Two figures were not in the paper cited for them (a lint for tool descriptions rested on "97.1% of 856 tools"; the paper studies 10,831 servers and has neither), one survey did not say what was claimed of it, and one finding was sharper than the report read it: a grammar that constrains a model helps only when it is complete. The maintainer **accepted every recommendation**: twenty-one **adopted** (three in part), four found **already adopted** by [0068](#0068-what-javascripts-and-pythons-security-history-teaches) and [0086](#0086-milestone-7s-scope-and-order), nine **deferred** with the example, measurement, benchmark or spike that decides each, and one **declined** (a page for labelling traces, a product of its own). The rule that sorted them: what the compiler knows exactly is adopted (whether a tool has a doc comment, what a recording answered, whether a grant is within another), and what would be a guess is not (whether a description is vague). **Built in milestone 8:** a warning for a `using` buffer that leaves its block, [0023](#0023-buffers-freed-by-scope)'s open item, still true when the compiler was run on it that day. **Found on the way:** Cloudflare's workers instantiate only pre-compiled Wasm, so a program compiled inside one may not run there, which report O's runner has to settle by a spike.

Record: [0089](../decisions/0089-research-batch-three.md).

### 0090: the wedge

**Decided** on 18 December 2026, from research O, whose sources were opened the same day. What held: code mode is mainstream (Cloudflare, Anthropic, Vercel, LangChain, Pydantic), and no product named checks, before running, what a model's program can reach; Monty checks types against stubs, optionally, and reports no reach. What didn't: Cloudflare's code mode already replays, EPFL's TACIT has capability budgets and records runs, and Kotlin/Wasm is stable. Found besides: Cloudflare's workers instantiate only pre-compiled Wasm, so a runner that compiles inside one may not work there. The maintainer **chose**, on four questions: Phase 5 **opens with "code mode, first cut"**, and the first cut opens with a **benchmark** of what it rests on (whether models write Cairn that uses `uses` and typed tools as well as today's tasks, which use neither); the rest of Phase 5 (`Std.Db`, `Std.Kv`, Datadog export, durable runs, receipts, the Manager chain) **keeps its place in v0.1**, after it; the runner runs on **Node and browsers first**, workers after a spike; and the comparison against TypeScript and Monty executors, with an injection suite, is **published whatever the result**, as [0065](#0065-lessons-from-rusts-adoption)'s is. He accepted five recommendations with it: the pitch is "the check before the sandbox", corrected to what only Cairn ships (refusal before running, a reach report a person approves, a step count the same every run); positioning leads with permissions; the AI preview shows the first cut; competitors are named; outreach waits for numbers. With it, every research proposal had its verdict.

Record: [0090](../decisions/0090-the-wedge.md).

### 0091: what Phase 4's security audit changed

**Fixed** on 18 December 2026, from the [audit](../audits/phase-4-security.md) of release v0.0.59 by a fresh agent, which found two High findings, five Medium, five Low and four Info. Every High and Medium is fixed, with three Lows, and each fix that changes what a program, a host or a tool may do is written down as a rule. The two High: a pinned npm package replaced at run time, because `cairn run` ran programs from `node_modules/.cairn/` and Node looked in `node_modules/.cairn/node_modules` first, which a lock could fill; and a loopback server answering any `Host`, so a page whose name was pointed at the machine (DNS rebinding) reached it as its own origin. **Found while fixing:** Node's ES-module resolution, unlike `require`, also looks in `node_modules/node_modules`, which the first fix missed and its test caught. A server now answers only this machine's names at its own port and those `CAIRN_HOSTS` lists, bringing forward a check [0072](#0072-serving-state-and-caches) had left to Phase 6. The Medium: the MCP `test` tool read a project above its folder and ran under the project's grant; a function value inside a top-level record escaped C0295; a redirect kept `x-api-key`; `Ffi` globals were given on the module's own word; and a `Dom`-only page sent data anywhere through an image's address. The maintainer **chose** that `Dom` without `Net` points the page only at its own site, over saying `Dom` includes the network. Every fix is an allowlist, the lesson both reviews of milestone 7 had taught.

Record: [0091](../decisions/0091-phase-4-audit-fixes.md).

### 0092: Phase 5's plan

**Decided** on 18 December 2026, the day Phase 4's last pull request merged (#63). [0090](#0090-the-wedge) had opened Phase 5 with code mode's first cut, "measured first", and left the measure's bar and the rest's order to the plan. The maintainer **chose**: the bar is TypeScript, the same code-mode tasks written by the same models in both languages, and the wedge holds if Cairn's first-try rate is within 10 points; missed, the work stops and the numbers go to them. Which models and what it may spend they left **until the run is ready**. After the first cut the order is **by the readiness score**: secrets and scoped grants, one layer that records, replays and traces every call, files and arguments, a typed model call with the AI preview, and then the database, the store and the Manager chain, which the roadmap had earlier. **Tried before asking:** a code-mode task builds and tests with the released compiler, and a function that declares only reading and calls a writing tool is refused (C0261), so the gate needs no compiler work. **The builder's part:** twelve places where `cairn build` still named Phase 4, all in bindings, `async` and JSON, name Phase 5 now, since a finished phase promises nothing and a tool is an `async` binding. The plan is [docs/phase-5.md](../phase-5.md).

Record: [0092](../decisions/0092-phase-5-plan.md).

### 0093: code mode's runner

**Designed** on 20 December 2026, the day [0092](#0092-phase-5s-plan)'s gate was met: over Beam 1.0 and Claude Sonnet 5.5, Cairn's first-try rate on the 24 code-mode tasks was 96% against TypeScript's 100%, four points behind where the bar allowed ten, for 8.9 cents and a share of the maintainer's own subscription. Four questions went to the maintainer, who **chose** the recommended answer each time. A tool gets **a capability of its own**, over read and write classes sorted by a server's own hint: `capability Tracker.Search : Tool;`, which builds [0045](#0045-ten-features-from-two-researches)'s declared capabilities for a project's files and adds `Tool` to the language. Tool definitions are **generated once into a file and pinned by hash**, over reading them live, so a server that changes a tool after review is refused by name. A program that leaves out a `uses` is **refused with the line to add**, over the runner filling it in: there is one Cairn, and safety rests on the grant either way. A run hands back **what the program printed and how it ended**, over a typed value. **The builder's part:** a program is ordinary Cairn with no `extern`, granted tools and nothing else, so a run is decided by its text and its tools' answers; `run` ends as `errors`, `refused`, `finished`, `panicked` or `budget`, and in the first two nothing has run; steps count the program's own control flow (function entries and loop turns), so the count is the same on every run and every host, where a count of instructions or of the library's work would not be; arguments and answers cross as JSON, read strictly; it runs in a worker by default so that time and memory limits hold inside one library call; the trace is the first cut of Phase 5's. **Said plainly in the record:** it doesn't stop a granted tool being misused within its budget, follow data between tools, or bound calls before running.

Record: [0093](../decisions/0093-code-modes-runner.md).

### 0094: `?` ends the program

**Decided** on 20 December 2026, while building [0093](#0093-code-modes-runner)'s `cairn tools`. The spec's code-mode program, written as 0093's record wrote it, didn't check: `(await Tracker.Search("open"))?` in the entry file's statements was C0214, "there's no function to return from", and the example had to move its loop into a function and unwrap. The maintainer **chose** to allow it, over teaching the primer to avoid it: in the entry file's statements an `Err` or a `None` **ends the program**, reported as an error, not a panic (`error: a `?` ended the program:`, the value as `Console.Print` prints it, the line, exit code 1). **The builder's part:** any error type will do, since nothing is converted; only the entry file, so a test file's top-level `?` is still C0214; underneath it is a kind of panic, the loader's `CairnEnded`, so tests, tasks and servers stop on it as on any panic without new code; code mode's runner gains a sixth outcome, `ended`. **Found on the way:** `x?.y` is the optional-member operator, so `(await f())?.Total`, as Rust writes it, is refused, and C0222's fix said "use `.`", which was wrong for a `Result`; it now offers `(x?).y` and reads on as if it were written so.

Record: [0094](../decisions/0094-question-mark-ends-the-program.md).

### 0095: ten ideas from Rattle

**Decided** on 21 December 2026, four days after Anthropic open-sourced Rattle, a Rust-like language whose contracts are proved in a proof assistant, AnTT, before anything builds. The maintainer asked what Cairn could adopt; [Research P](../research/2026-12-21-rattle.md), written in the session working on Phase 5 rather than by an independent agent, read its guides, threat model and skill and a video about it. **The point taken:** checking, not writing, is now the bottleneck, and Rattle's threat model admits that "a contract can say less than it appears to", so an agent can cheat by weakening the claim rather than the proof. In code mode the host writes the grant and the model only the program, so **all ten proposals were adopted** to make that hold for a reader: a threat model for code mode with the count of every attack campaign; the adversary and the promise named in the spec; every reviewer's attack kept as a test; the promise held to the loader's per-call check, not the reach report; never pass by weakening a `uses`, a test or an `Assert`; a Cairn skill in the open Agent Skills format; invisible format characters refused in source and tool lists; a checked `[NoPanic]`; policies over the call log; reproducible builds compared in CI. **Found on the way:** the compiler accepted a right-to-left override in a comment without a word, the "Trojan Source" attack that Rust refuses by default. **Rejected:** dependent types and proofs, against the size budget and the gate's first-try rate (Rattle's own skill tells an agent to expect twenty runs of its prover a function), linear types by default, a Rust dialect and Bazel.

Record: [0095](../decisions/0095-ideas-from-rattle.md).

### 0096: v0.1 ends at Phase 5

**Decided** on 21 December 2026, when the maintainer asked whether a first version at the end of Phase 8 was too complicated. Two independent agents, neither shown the other's answer, both said yes, and for the same reason: research proposals had been adopted almost whole and each given a phase before v0.1, about a hundred of the research index's 266 rows among Phases 5 to 8. **Both cut** the database, the store, log export, `Manager`, evals, packages and the Rust comparison. **They differed** on whether v0.1 needs a typed model call and a recording layer for every capability; the maintainer **chose** the smaller answer, reversing their own of [0090](#0090-the-wedge). **What is left:** code mode (built), an npm preview, secrets and a `Net` that names its hosts, a small tool server that is dropped if it overruns, and the release with its two audits. **The test** is a person, not a feature: someone outside the project does it from the docs alone. **The cost, said in the record:** v0.1 is "run code a model wrote, safely", not yet a language for AI apps. **The rule that changes:** adopted now means a good idea, not a scheduled one.

Record: [0096](../decisions/0096-v0-1-ends-at-phase-5.md).

### 0097: a host can be asked before each call

**Decided** on 22 December 2026, the first piece of the npm preview. With `Manager` past v0.1, a person's approval had to live in the host's own call function, where the run's time ran out while they read, and a yes that came too late still made the call. **Chosen:** `approve`, given to a run and asked before each call; **over** a way for the host's function to stop the clock itself. Only `true` is a yes. **The builder's part:** the clock isn't simply stopped, since a program could ask in one task and loop in another for as long as the person took, so it goes on counting the time the worker's event loop is busy; without that rule the test's program ran 3.7 seconds on a budget of 0.6. The arguments are shown with every invisible character as its escape, following [0095](#0095-ten-ideas-from-rattle). **Got wrong first:** the person was shown the program's own text while the client sent what JavaScript read of it, so a property named twice, or a whole number past 2^53, showed one thing and sent another. The milestone's independent review found it the same day; now one text, written by the runner, is shown, recorded and sent, and a call whose arguments two readers could read differently isn't made.

Record: [0097](../decisions/0097-a-host-approves-a-call.md).

### 0098: fresh agents take the newcomer's test

**Decided** on 22 December 2026. [0096](#0096-v01-ends-at-phase-5)'s test for v0.1 needed someone outside the project, and the maintainer, who works alone, knows nobody to ask. **Chosen:** fresh agents of at least two makers' models take it, given an empty folder, the npm package and the public site, a new one after every fix; **over** waiting for a person, and over counting the agents as users. They can show that a newcomer gets it working. They can't show that anyone wants it, so that question stays open past v0.1, and the release says so.

Record: [0098](../decisions/0098-agents-take-the-newcomers-test.md).

### 0099: what a failed call tells

**Decided** on 22 December 2026, from a rehearsal of [0098](#0098-fresh-agents-take-the-newcomers-test) with three agents and three jobs. All got code mode working; one moved money and told the customer it had failed. Its refund tool declared no output, so Cairn read it as promising a text, and `{ ok: true }` wasn't one. **Chosen:** a tool that declares nothing may give anything; a run lists the calls that failed and whether each reached its tool; one function puts any result into words for the model; and what a schema says beyond a type (choices, limits, formats) is in the generated comments. **Left:** choices as real enums, which need enums that may gain cases.

Record: [0099](../decisions/0099-what-a-call-that-failed-tells.md).

### 0100: a key is used, not read

**Designed** on 22 December 2026, the day milestone 2 was released. The older design (0033) made a key print as `Secret(***)`. Asked if that was enough, the maintainer sent the story of HashiCorp's secrets, printed as hex past a log that masks what it recognises. **Chosen:** a program holds something that stands for the key; the host puts the text in as the request leaves, and only to the hosts named for that key. Reading the text is a capability of its own, `Reveal`. `Net` is granted by host, and a private address is refused as the connection is made, which one way does on Node, Bun and Deno. **Left aside:** the host adding keys by itself, which would need to know how each service takes one.

**Built** the same day. The first run of the attacks on it found a leak: a key whose variable ends in a line break is sent without the break, so the text looked for in the answer wasn't the text sent, and a server that repeats its headers handed the key over. It is trimmed before both now. Node's own `fetch` turned out to take the agent that connects, so only Deno and Bun make requests the other way.

**Reviewed** the same day, and broken: the whole key, in 2.5 seconds, from a server that never repeats it. A streamed answer was held back where its end looked like the start of the key, which told a program that wrote the text how much it had guessed. `Range` gave the key in halves, and on Deno and Bun one instance could read another's answer from a shared connection. **Changed:** nothing a program can observe depends on the key, short of the whole of it.

Record: [0100](../decisions/0100-a-key-is-used-not-read.md).

### 0101: the database comes first after v0.1

**Decided** on 22 December 2026. An idea for a showcase, an atlas of the human body, led the maintainer to ask whether the database should be in v0.1 after all, a day after [0096](#0096-v01-ends-at-phase-5) took it out. **Chosen:** first after v0.1, ahead of the typed model call, which 0096 had expected to lead; **over** before v0.1, several milestones that wouldn't help it pass its test. **Why it goes ahead:** a model can be called over HTTP today, and nothing in Cairn can remember anything.

Record: [0101](../decisions/0101-the-database-comes-first-after-v0-1.md).

### 0102: a key has no place in a body

**Decided and built** on 22 December 2026, from the newcomer's test of the published 0.0.64. Three fresh agents, of three models, each finished every step with only the npm package and the public pages. One found that a key written into a request's body was sent as `Secret(***)`, and the service said only that the key was wrong. **Chosen:** refuse it when compiling, in a body only (C0305); **over** refusing at run time, which a person's own words could set off, and **over** a warning wherever a secret becomes text, which is harmless in most places. The same day's fixes: `--help` for each command, replay without a server, the limit in the message about a spent budget, a page on writing a program of your own, and one sentence of the threat model that wasn't true. Two new agents then passed the test on 0.0.65, the version with those fixes, and what slowed them is fixed too: six errors for one `?.` before a call given a type, and a hint that said how to grant `Reveal` and not what it gives away.

Record: [0102](../decisions/0102-a-key-has-no-place-in-a-body.md).

### 0103: the tool server waits until after v0.1

**Decided** on 23 December 2026, once milestone 3 was done, as [0096](#0096-v01-ends-at-phase-5) had asked. **Chosen:** after v0.1; **over** building it now, for a better first line on the release and more for the security audit to cover. **Why:** five fresh agents had taken v0.1's test on published versions, and each wrote its tools in JavaScript without asking for another way. The release is next.

Record: [0103](../decisions/0103-the-tool-server-waits-until-after-v0-1.md).

### 0104: what v0.1 promises, and the Cairn a project is for

**Decided** on 23 December 2026. **The promise:** a program that builds with 0.1.0 builds with every `0.1.x` and means the same; messages' words, step counts, a build's bytes and traces may change in any release; `0.2` may change anything, listed. **Chosen** for `cairn.toml`: `cairn = "0.1"`, the oldest Cairn that works, checked by the older compiler; **over** a range, which claims to know versions not yet written, and an exact version, which `package.json` holds already. The same record answers `cairn build`'s gaps that named Phase 5: a `Deque` never crosses to JavaScript, and five kinds of binding wait until after v0.1.

Record: [0104](../decisions/0104-what-v0-1-promises.md).

### 0105: what Phase 5's security audit changed

**Decided** on 23 December 2026, from an audit of v0.0.66 that found five High findings, three Medium and three Low, and two reviews of the fixes, before any was released: the first broke them eleven ways, the second five, with a Critical each. **The checker** runs in a thread of its own with a limit of time, and does a bounded amount of work on names and types; **over** bounding the compiler alone, which leaves the next slow input to stop the host. **A program** runs in a process of its own, killed when its run is over, **over** a worker of the host's, which couldn't contain V8 running out of memory or a search it can't interrupt, and over counting strings in the loader. **A call** is held to its budget where the program runs, with a limit on what a run may send, **over** counting it in the host's thread, where the count comes after the cost. **Buffers** are held to `memoryMb` by the module's own maximum. **An answer** is decoded as its readers would decode it, and the key looked for in that, by every program that makes requests; **over** a list of the key's spellings, which had missed .NET's and Go's, and **over** one pattern built from its characters, which was the first fix: a pattern too long to compile was quoted, key first, in the engine's error, and the program could read it. An answer that costs too much to read ends there, **over** hiding the costly piece and reading on, which let a key cut by its end through. **Known limit:** a service that writes a key backwards, in halves or compressed gives it away.

Record: [0105](../decisions/0105-what-the-phase-5-audit-changed.md).

### 0106: "no errors" means it builds, and nothing is ignored

**Decided** on 23 December 2026, from an independent review of what v0.1.0 still needed. **`cairn check` runs the code generator** over what has no errors, a program and its tests, and reports what the build would refuse, **over** saying in the docs that "no errors" is about types, and over teaching the checker each gap, which is a list to keep. **`cairn.toml` may hold only what is read**: `uses = []` limited nothing and looked like a limit. **Exit codes** are 0 for done, 1 for something wrong with the program, 2 for a command that can't be carried out, in the native command and npm's. **A commit names a release** with `Release-As: 0.1.0`, **over** a tag by hand, which starts no build and can't be taken back. **Cost:** the examples that call a model don't check until the AI library is built.

Record: [0106](../decisions/0106-no-errors-means-it-builds.md).

### 0107: a stop stops, and a pin holds

**Decided** on 23 December 2026, from the same review. **`cairn run` ends a program that serves and has gone quiet**: no sign of life for ten seconds after a stop, or still there a second after the second. **Over** a check in every loop, which every program would pay for, and a watching thread in the loader, which can't tell that a stop was asked for. **The GitHub Action uses the release it is pinned to**, by tag or by commit, **over** the latest, which made a pin hold the scripts and not the compiler. **Cost:** a program that computes for ten seconds without pausing after a stop is cut off. **Open:** a loop still holds up every other request while it runs; a limit for each request comes after v0.1.

Record: [0107](../decisions/0107-a-stop-and-a-pin-are-kept.md).

### 0108: additions belong in 0.1.x

**Decided** on 23 December 2026, from an independent comparison with Rust, TypeScript and Bun. **What can't break a program goes into `0.1.x`**, and `0.2` is for what does, **over** 0104's rule that every feature makes a `0.2`, which with fixes for the latest release only would have left everyone on `0.1` without them, and over fixing two lines at once, which one maintainer can't. A member on a type that exists, a case in a library's enum, a field in its record and a reserved word count as breaking. **A security fix may change what a running program may do.** No `cairn` line means `0.1`, and Node 26 is tested. **Cost:** a useful new method on a list waits for a `0.2`.

Record: [0108](../decisions/0108-additions-belong-in-0-1-x.md).

### 0109: a limit that isn't held is refused

**Decided** on 23 December 2026. Eight attributes of the design (`[Tool]`, `[Range]`, `[MaxLength]`, `[Pattern]`, `[Example]`, `[Pass]`, `[Replay]`, `[Durable]`) were known to the checker and acted on by nothing, so a record limited to five stars took 99, and an `eval` block was never run. **The build refuses them, C0301**, **over** a warning, which would have let programs come to rely on the limit not being held, and over making them work in a release's last week. **Cost:** a program that wrote one as a note to its reader has to take it out.

Record: [0109](../decisions/0109-a-limit-that-isnt-held-is-refused.md).

### 0110: the library's errors may grow

**Decided** on 23 December 2026. A `match` names every case, so a case added to `HttpError` broke programs, and 0108 made it wait for 0.2. **Outside the library, a `match` on one of its errors now needs a catch-all**, and a new case is an addition to 0.1.x, **over** leaving the lists fixed, and over an attribute any package could use, which can wait for packages. It had to come before v0.1.0, since the rule itself breaks programs. **Cost:** the compiler no longer names a library error that a program forgot.

Record: [0110](../decisions/0110-the-librarys-errors-may-grow.md).

### 0111: every answer is cleared of the run's keys

**Decided** on 23 December 2026, after a review of the code that takes a host's key out of a service's answer. Base64 in lines with its `+` escaped gave a program the whole key, and the same service under another name wasn't cleared at all. **Every answer is now cleared of every key the run holds**, **over** clearing those from the hosts a key is named for, since the program picks the name it asks under. A line that ends in a character base64 could go on from waits for the next, and `idle` counts from the last piece a service sent. **Cost:** in a run with a key, every host's answers are read, and a streamed line that ends in a letter arrives one line late.

Record: [0111](../decisions/0111-every-answer-is-cleared.md).

### 0112: seven small things before v0.1

**Decided** on 24 December 2026, from what a review of v0.1's gaps had left open. A `double` that is `NaN` or infinite, given to a tool, was sent as `null`; the call isn't made now, **over** a panic, since a refused call is something a program already handles, and **over** changing `Json.Write`, where `null` is what every JavaScript program writes. A `namespace` line is one error, C0129. `chore:` alone makes no stable release, **over** a release for every dependency's weekly update. The rest is documentation: what a program can't do yet, where the downloads run, a source build that names its release, and how a security fix is announced.

Record: [0112](../decisions/0112-small-things-before-v0-1.md).

### 0113: the database's first release

**Decided** on 24 December 2026, from a plan that tried [0043](#0043-databases) against today's SQLite and Node. The first release is checked queries, transactions, migrations and a fresh database for each test, on **SQLite and Node 24.15 or later**, **over** waiting until Postgres, previews and row caps are ready too. A transaction hands its lambda a `Db`, **over** a type of its own, so a helper is written once. An authorizer holds `Db.Read`, since a read-only connection still wrote a copy of the whole database to a new file. **Cost:** a slow statement can't be stopped, and a `bool` and an `Instant` are stored as whole numbers for good.

Record: [0113](../decisions/0113-sqlite-first-and-smaller.md).

### 0114: asking a model

**Decided** on 24 December 2026. `Std.Ai` starts with `Llm.Ask<T>` and `Llm.Text` and one error, **over** everything chapter 5 sketched, because providers change theirs every few months and what is released is promised. A program names a model by its host's name for it, **over** a model's own name in the code, so the key, the address and the limits are the host's. Limits are calls and tokens, **over** money: prices have tiers and dates, and a sum would be wrong. **Cost:** no temperature, no streaming and no tools yet.

Record: [0114](../decisions/0114-asking-a-model.md).

### 0115: how a recorded answer is found

**Decided** on 24 December 2026. A test's `[Replay]` file answers a question by what it says: the model's name in the program, the system text, the prompt, the shape asked for and the longest answer, **over** by its place in the file, where one new question moves every answer after it. A line may leave parts out, so a person can write one, and no recording changes a line a person wrote. **Cost:** a changed prompt makes its line stale, and the test fails until it is recorded again. That is the point of it, and it costs a real question each time.

Record: [0115](../decisions/0115-recorded-answers.md).

### 0116: what can't be followed may keep state

**Decided** on 24 December 2026, after an independent review passed one caller's text to the next through a list that a lambda held. A handler or a tool that reaches a value the checker can't follow, a made function or an interface's value, is refused, **over** letting it pass in silence, which had been the rule's behaviour without anyone deciding it. The same review bounded what a server holds for half-sent requests, and replaced a list of headers by what the browser says of a request. **Cost:** `Http.Serve(Make())` is refused even where `Make` is innocent. Loosening that later breaks no one.

**Added to the same day.** A second attack came through a static method an `extend` adds and through a type of another file. Every call now goes through one place that records it by its declaration, one that nothing followed counts as state, and what the compiled program does is held against what the checker says. What never changes may be read.

Record: [0116](../decisions/0116-what-cant-be-followed-may-keep-state.md).

### 0117: one error for another language's habit

**Decided** on 24 December 2026, after a newcomer's twelve habits from TypeScript met one helpful message. Each is recognised whole and gets one error, C0130, naming what Cairn has, **over** letting the parser stumble on through and report each stumble. It is recognised only where the words can't be Cairn, so no name was taken away. **Cost:** 5,900 lines that only ever see wrong programs.

Record: [0117](../decisions/0117-one-error-for-anothers-habit.md).

### 0118: what a newcomer is told stays true

**Decided** on 24 December 2026, from the same newcomer's other stumbles. The Vite plugin writes a program's types again whenever it builds it, **over** leaving that to a command someone has to remember, because types that are behind let TypeScript pass a wrong call. The language got a page of its own for people who know TypeScript or C#, compiled on every change like the specification. **Cost:** a build writes a file into the source folder, and a program with `using Std.Collections;`, which never was a namespace, stops checking.

Record: [0118](../decisions/0118-what-the-package-tells-a-newcomer.md).

### 0119: a top-level value is never read before it is set

**The problem.** `let Rate = 300; public int Price(int h) => h * Rate;`, called from JavaScript through `instantiate()` or the Vite plugin, answered 0. The host had the functions before the program's statements had run, a Wasm global starts at zero, and nothing checked. The plugin was also at odds with 0049, which says an import is ready when the statements have finished. The tests passed because `cairn test` runs them first.

**Chosen.** The plugin runs the statements before it exports anything, unless the program serves. And after all code is generated, a walk from each offered function through its calls, function references and method tables lists the top-level values it can reach; the loader refuses the call until the program's own counter says they are set.

**Why not run the statements in `instantiate()`.** A program that serves never finishes them, and a host that runs `main` itself would run it twice.

**What it costs.** A few bytes where a module has both functions and top-level values, one comparison a call, and an error for callers that had been taking zeros for answers.

Record: [0119](../decisions/0119-a-value-is-never-read-before-it-is-set.md).

### 0120: the loader ships without its indentation

**Problem.** Decision 0007 lets a typical program that asks a model be 60 KB compressed and 150 KB unpacked. The first real one was 43 KB and 173 KB: fine to download, over once it was there. Nearly all of it is the loader beside the module.

**Options.** Raise the ceiling to what the program had reached; minify the loader; or leave out what each line starts with and raise the ceiling by the rest.

**Chosen.** The third. 18 KB went from that program and 5 KB from hello world, every line of code is still a line with its own names, and the unpacked ceiling is 160 KB. The compressed budgets stay where they were.

**Cost.** The loader is harder to read where it lands. A minifier would have saved more, and made every stack trace into it say line 1.

Record: [0120](../decisions/0120-the-loader-ships-without-indentation.md).

### 0121: what the database keeps of its tables

**Problem.** [0113](#0113-the-databases-first-release) kept one hash of the whole schema. An index added by a person, or a table added by a tool that copies the database, changed it, and the program wouldn't start. The same record promised Node 24.15, where SQLite's side was ready and a program that waits can't run: that came in 24.20.

**Options.** Keep the hash and list what may be added; look at nothing; or keep the list of what the migrations made and ask only that it is still so.

**Chosen.** The third. What the migrations made has to be there as they made it, and the message names what isn't. Anything else is let be, since the authorizer gives a program its migrations' tables only. A trigger is refused, because it changes rows no statement names. Node 24.20 is the oldest promised, and CI runs exactly that one.

**Cost.** The list takes more room than a hash, and an index added by hand goes when a migration makes its table again.

Record: [0121](../decisions/0121-what-the-database-keeps-of-its-tables.md).

### 0122: a fix is shown with the lines it would write

**Problem.** A message ended with the words of its fix, "write a field", and kept the edit for editors and JSON. Claude Haiku 5.5, told nothing of Cairn, was given each of the 260 broken programs of our tests three times: with our message it repaired 585 of 780, without it 96 of 260. Most of what it got wrong was what the words left open.

**Options.** Write each fix's result into its words by hand; show a patch with `+` and `-`; or show the lines as the fix would leave them.

**Chosen.** The third, made from the edit itself. Not where the words say it already, where it is long, or where the line would still hold a character nobody can see. Messages that led the model astray were rewritten in the same change.

**Cost.** Longer messages. Afterwards it repaired 624 of 780, on programs whose failures we had read first, so that measures the repair of the messages and not of programs nobody has seen.

Record: [0122](../decisions/0122-a-fix-shows-the-line-it-writes.md).

### 0123: a statement can be stopped

**Problem.** SQLite ran on the program's own thread, so one slow statement stopped every request, timer and Ctrl-C until it was done, and one that sorted a join wrote 4.7 GB to a temporary file in 8 seconds. `node:sqlite` has no way to interrupt a statement.

**Options.** Leave it and warn; a worker thread, which Node can't end while it is inside SQLite; another build of SQLite that can be interrupted; or a process, which the system can end at any moment.

**Chosen.** The last. Up to four processes for a program, each doing one statement or one transaction at a time. A second thread in each watches the first, and ends the process at 10 seconds (`seconds` in `cairn.toml`), at 512 MB of growth, or when the program is gone. Cancelling a task stops its statement. The code travels in the loader and goes to Node on its standard input, so there is no extra file to deploy. New databases use SQLite's WAL, without which one long read still kept everybody from saving.

**Cost.** One row by its key takes 0.06 ms and not 0.03; 20,000 writes in one transaction 800 ms and not 116; opening 122 ms and not 10; 50 to 60 MB for each process. Four slow statements at once still make a fifth wait.

**Review.** The first version could give one statement another's answer, and say "saved" of what wasn't, once a transaction inside another had given up; and it never noticed that a process it had told to close was gone, so after four of those the database answered nobody. SQLite's side had held. Both faults were in the program's half, in whose turn it is and in when a process is over, and `cairn test`, which uses no process, showed neither. All 95 tests had passed. A second review of the fixes found the answers right and a process's start and end still wrong: one that had been ended was lent to the next request, and a server with no file left to open ended when it needed another.

Record: [0123](../decisions/0123-a-statement-can-be-stopped.md).

### 0124: a mistake in the project is an error like any other

**Problem.** A mistake in `cairn.toml` or a migration was a line of text on standard error. `cairn check --format json` printed nothing on standard output, and `cairn mcp` and the language server checked the file as if it belonged to no project: one misspelt type in a migration gave an agent 11 errors in a file that had none.

**Options.** The same line as JSON; checking the files with as much of the project as could be read; or an error with a code and a place, and no file checked until it is gone.

**Chosen.** The last, C0315, from one type that both commands and both servers use. The error's `file` is the one to change. A line of the manifest is never quoted, since it may hold a key.

**Cost.** One mistake in a manifest hides every error in the programs until it is mended, and a manifest's reader stops at its first. `cairn test --format json` still says it as text.

Record: [0124](../decisions/0124-a-mistake-in-the-project-is-an-error.md).

### 0125: an agent, and when it asks first

**Problem.** An agent needs three answers: what makes a function a tool, who runs the loop, and when somebody is asked before a tool does what can't be undone. A tool's answer may hold a stranger's words, and a model can't be relied on to tell them from its instructions.

**Options for asking.** The grant is enough, as in code mode; a yes for every call that changes something; or free until text from outside has come in, and a yes for each such call from then on.

**Chosen.** The last, by the maintainer. `[Tool]` functions, whose names are `Tool` values where one is wanted and charge their `uses` there; `Agent.Run<T>`, a loop written in Cairn over one new host function; arguments read strictly before anyone is asked. What a tool can do is read from its `uses`, on the safe side, since `Net` is one word for reading a page and for paying.

**The first review broke it twice.** A tool kept in a top-level `let` hid what it used from `uses` and from `cairn why`. And an agent run inside a tool began a conversation of its own, so one yes to "hand this to the helper" was a yes to whatever the helper then did. Now a helper's conversation is its caller's, and a tool counts as all it comes to through what it calls.

**The other half was solved by asking for less.** To say what a tool in a value uses, the compiler first followed each value that might hold one. The second review found some it didn't follow, and so did the third. So it stopped following. Whoever has a model pick among tools declares a capability of its own, `Agent`, held by the rules every capability is held by, and whoever names a tool pays for what it uses, where it is named. `cairn why Net` finds the one and `cairn why Agent` the other.

**Cost.** After the first page, every changing call asks, which 0045 called blunt: its tags on values are to replace the rule. A tool that only reads can still tell, by the address it asks for. And the compiler doesn't say which tools are in a value.

Record: [0125](../decisions/0125-an-agent-and-when-it-asks.md).

### 0126: a conversation that remembers

**Problem.** An agent begins with nothing said. A person who asks "and the other order?" needs what came before, tomorrow too, and after a question that failed half way.

**Options.** The spec's sketch, a method that adds a person's words and one that replies; a list of turns the program keeps itself; or a class with one method that asks.

**Chosen.** The class. `chat.Text(...)` and `chat.Ask<T>(...)`, with the tools, the system text and the model fixed for its life, because some models sign their own thinking and refuse it back when anything before it has changed. What a tool did stays when a question fails, so asking again doesn't do it twice. `Save` gives text and `Chat.Open` goes on from it, with whether outside text is in, and every later `0.1.x` reads it.

**Found while writing it down.** Checking the record against the code turned up a way round the rule: a helper that read a letter, in a question that then failed, left its words in the conversation and no mark. The next question could close the shop and nobody was asked. The mark is made when the tool gives its answer now, not when the model is next asked.

**Cost.** A saved conversation has to stay in the program's own store, since whoever can change it can take the mark out. It only grows, until [0054](../decisions/0054-context-is-a-budget.md) is built.

Record: [0126](../decisions/0126-a-conversation-that-remembers.md).

### 0127: a program's tools, for other people's agents

**Problem.** A `[Tool]` could be called by the program's own agent only. Most agents are somebody else's, and speak the Model Context Protocol.

**Options.** A command that offers every tool a project has, `cairn serve --mcp`, as planned since 0033; a function that answers one message, called from the program's own server; or input and output only.

**Chosen.** The function. `Mcp.Answer(request, [GetOrder, Refund])` is a handler for `Http.Serve`, so its limits, its checks, its stop and its log are the server's, and the list of what is offered is written in the program, where naming a tool costs what the tool uses. An agent on the same machine starts the same program with `--listen stdio`. A call that was begun and not answered, by a panic or a stop, is told to the model as one that may have done its work.

**Not asked here.** The rule of [0125](../decisions/0125-an-agent-and-when-it-asks.md) goes by what the model has read, and this model is somewhere else. It is told which tools change something, and asking is up to whoever runs it. An agent that an offered tool runs starts as if a stranger's words had been read.

**Cost.** Whoever can reach the program can call every tool in the list, so the program checks who is calling. No signing in is built.

Record: [0127](../decisions/0127-a-programs-tools-for-other-agents.md).

### 0128: what a tool is given by the program

**Problem.** Every parameter of a `[Tool]` was the model's. A tool that works for one customer either let the model say which, or got it from nowhere, and a `Db` couldn't be handed to one at all.

**Options.** A `context:` on the agent, as 0072 planned; an attribute on the parameter; or `with`, where the tool is named.

**Chosen.** `with`. `tools: [CancelOrder with { db = db, me = me }]` gives the parameters that no model could make, which their types say: opaque types, classes, interfaces, secrets, and records that hold one. The model's schema doesn't mention them, an argument by such a name is refused, and a missing one is C0316, when compiling. `Agent.Run`, `Chat` and `Mcp.Answer` take the same thing.

**The trap.** A `long customerId` can be made by a model, so it stays the model's. What the model mustn't choose needs an opaque type.

**What the first version missed.** A tool given a stranger's letter with `with` still counted as bringing nothing from outside, so a model that read it could pay a bill with no yes asked for. What a tool is given counts now, unless it is written out in the program.

Record: [0128](../decisions/0128-what-a-tool-is-given-by-the-program.md).

### 0129: tables with an owner

**Problem.** `where id = {id}` compiles, runs, and gives any customer any order. No type said otherwise, and the threat model said it was the program's to check.

**Options.** Checks in the database, which SQLite has none of; a library of scoped queries, which one statement beside it goes round; or a line in the migration that the compiler holds every statement to.

**Chosen.** The line: `-- owned: orders.customer_id by Customer`, or `through` a table that has one, or `by everyone`. A statement has to compare the owner's column with a `Customer`, an opaque record that only one file can make, or C0319 says what to add. Joins, subqueries, `with`, `union`, new rows and `on conflict` are all held to it. `EveryOwner` lifts it for a function, shows in every caller, and has to be granted; it isn't called `Db.Everyone`, because every grant of `Db` would then have covered it.

**How we know.** Statements made at random are run in the real SQLite on two databases that differ only in other people's rows: one the compiler takes as Ana's has to read and change the same on both.

**What that missed.** A fresh reviewer reached another customer's rows in three ways the random statements never tried: a null where SQLite numbers the row itself, an index with a `collate` that takes `Ana` for `ana`, and `on delete cascade`. All three are refused now, and the test's tables have all three in them.

**Cost.** What the compiler can't follow is refused, though it may be right. A key can still tell that a row exists, and a table nobody gives an owner is as open as before, unless it refers to one that has.

Record: [0129](../decisions/0129-tables-with-an-owner.md).

### 0130: Phase 9 is Dolmen

**Problem.** Five phases stood after packages: a notebook, a UI framework, WebGPU, data tables and native phone apps. They were written before anything was built, and nobody had asked for one. The framework, designed in outline by [0044](../decisions/0044-a-framework-for-ai-services.md) and named by [0076](../decisions/0076-names-from-stone.md), was a line at the end of Phase 8.

**Options.** End the numbered phases at 8; make Phase 9 the check of whose rows a query means, for products already on Postgres; or make it Dolmen.

**Chosen.** Dolmen, by the maintainer. A real application comes first, written on the standard library alone, and the framework is what it turns out to repeat. The five others leave the plan, each with what would bring it back.

**How it was nearly lost.** Four reports by independent agents looked at what should follow packages. None gave the framework more than a line, and the advice drawn from them was to plan nothing after Phase 8. The maintainer asked where the framework had gone.

**Cost.** Phase 9 waits for an application that isn't chosen, and for packages. Phones stay with the web view.

Record: [0130](../decisions/0130-phase-9-is-dolmen.md).

### 0131: Phase 7's plan

**Problem.** Phase 7 had grown to fourteen items and fifteen undecided proposals, collected one research at a time. Files, a program's arguments and its input, which three readiness reports had listed as missing, were on nobody's list.

**Options.** The list as it stood; evals alone; or four milestones that each use the one before.

**Chosen.** The four, by the maintainer: files and arguments, a trace of every call with its cost, evals that CI runs from recordings, and a real application, the film recommender. Work that waits for a person or for later goes to Phase 9. Everything else waits until somebody asks.

**Cost.** Durable runs by replay, which [0045](../decisions/0045-ten-features-from-two-researches.md) called something only Cairn could do well, lose their date, and may lose to a plain table of jobs.

Record: [0131](../decisions/0131-phase-7-plan.md).

### 0132: files, arguments and input

**Problem.** A program could keep a database and serve the web, and couldn't open a text file. `Fs` was a capability with nothing behind it, and granted as it stood it meant the whole disk.

**Options.** For what a run is granted: all files, a list of them, or a folder by name. For links inside it: follow those that stay inside, as Go's `os.Root` does, or none. For the input: free, as printing is, or granted.

**Chosen.** A folder by name, `Fs.Read(./data)` or `Fs(./out)`, with no link followed in it, no name that starts with a dot reached, and nothing granted to write that holds the project's settings or the program. The host has hold of the folder that is open and not of its path: `/proc/self/fd` on Linux, `O_NOFOLLOW_ANY` and the folder's number on macOS. `args` is what follows `--`, as in C#, and needs nothing. Reading the input needs `Stdin`, since somebody else wrote it.

**Cost.** Windows has no such call. There the host compares what it opened with what the path names, so nothing outside is read or overwritten, and another program that swaps folders at that moment could have an empty file made elsewhere.

Record: [0132](../decisions/0132-files-arguments-and-input.md).

### 0133: traces and costs

**Problem.** An agent that ran overnight and stopped left no account of what it had done or spent. The log has what the program chose to say, and the tokens a model reported were counted against its limit and forgotten.

**Options.** What a line holds: everything, with some of it hidden on request, or names and numbers alone. Where it goes: the program's log, a tracing service, or a file. Prices: a table shipped with Cairn, asked for over the network, or written by the project. When it is written: as the run ends, or as each call does.

**Chosen.** `cairn run --trace calls.jsonl` adds a line for each call of a model, a tool, the database, an address or a file, as it ends, so a crash loses nothing. Each has the number of the call it was made for: a tool's is the question whose answer asked for it. It holds names, times, counts and how the call ended, and never what was asked, answered or saved. Costs come from `price` in `cairn.toml`, and one that can't be known is `null`. The host writes it, outside every folder the program was granted, so the program can't read or change it.

**Cost.** About 6,500 bytes in every program that has such a call, more than half of it paid for by leaving out loader functions the program never imports. The fields aren't promised within `0.1.x`, and OpenTelemetry's names for them wait until they settle.

Record: [0133](../decisions/0133-traces-and-costs.md).

### 0134: evals, and a model that was taken over

**Problem.** A changed prompt makes a program better or worse, and nothing could say which. A test passes or fails, and a model that is right 47 times of 50 does neither. The other question had no answer at all: what can the program be made to do, once its model has been talked round?

**Options.** For the answers: from the model each time, or from a recording. For a prompt that was changed: score its old answers, or refuse them. For whether a difference is real: settings for people to choose, or an exact test with nothing to set. For a hostile model: a list of known attacks on a real one, or a stand-in that has lost already.

**Chosen.** `cairn eval` scores a program over a file of examples from recorded answers, free of charge, and says that it measured the program and not the model. Answers to a question that has changed don't count, so a pull request that changes a prompt brings its new recording. `--live` asks the model, says first the most it can cost, and holds each row to what it was worth before with a sign test. Every average has its range. A score may come from the database as well as from a grading model. `[Hostile]` on a test has a stand-in call any tool with anything while the tools are really run, and cuts a run that breaks the test down to the fewest calls.

**Cost.** Decision 0045's stopping early and its settings are gone. A small dataset has a wide range, and the report shows it. The hostile stand-in only calls tools: it can't talk a person into a yes.

Record: [0134](../decisions/0134-evals.md).

### 0135: answers read as they are written

**Problem.** An answer of four sentences takes seconds, and one that looks things up first takes ten. A server could send a page an answer in parts since 0083, and the AI library had none to give it. Nor could a program ask what an answer had cost.

**Options.** For a part: the provider's own events, or text alone. For an answer that breaks off: a last call to ask how it went, which is easy to forget, or a `Result` in every item. For a type added to a namespace programs have open already: names nobody would write, or the program's own winning.

**Chosen.** `Llm.Stream` gives a `Stream<Result<string, ModelError>>` and `chat.Stream` a `Stream<Result<ChatPart, AgentError>>`, with the failure last: without one, the answer is whole. The question goes out when the first part is waited for, and leaving the loop ends it. A key written over two parts is held back until all of it can be taken out. `Llm.Used()` says what the request it is called in has used. A file that declares a `ChatPart` or an `LlmUsed` has its own, and can say `Std.Agents.ChatPart` for the library's.

**Cost.** `Ask<T>` and `Agent.Run` don't stream. The formats are tested against a stand-in for each provider, since real ones cost money.

Record: [0135](../decisions/0135-answers-as-they-are-written.md).

### 0136: the film recommender has a repository of its own

**Problem.** The application that proves the language had grown to a database, an agent and a page of a dozen files, inside the language's own repository. Nobody who installs Cairn is given it, but whoever clones Cairn was, and it couldn't be found or published as what it is.

**Options.** Leave it; keep a copy in each place; a git submodule; or a repository of its own, fetched by Cairn's checks at a commit written down here, as Rust does with `ripgrep` and others.

**Chosen.** The last. `scripts/fetch-films.sh` brings it by the whole of the commit's hash into `apps/films`, which git ignores, and CI checks, tests, scores and clicks through it as before.

**Cost.** A change that the app has to follow takes two steps. Cairn's history keeps the old files.

Record: [0136](../decisions/0136-the-film-app-has-its-own-repository.md).

### 0137: a copy of a database in use, and the queries that will be slow

**Problem.** Twelve proposals from the research on the database and the AI library were still owed a verdict. Two of them were things every program with a database needs: the guide had everybody write the same backup script, and told them to put an index on what they search by without saying which.

**Options.** For slow queries: a warning of `cairn check`, which would appear on every save and depend on the SQLite that is there; or a command that asks SQLite. The time limit of 0123 is there already, and says so once it is too late. For copies: a promise to work with Litestream, or a command that makes one. The script in the guide never ended on a database somebody saves to without a pause.

**Chosen.** Two commands. `cairn db backup` copies inside one read, checks the copy, and only then gives it its name, never another file's. `cairn db plans` makes the tables in memory from the migrations, asks SQLite how it would run each query, and names an index only after trying it. Trying means that SQLite no longer reads and sorts the whole table, not that it uses the index: a review found it naming one that was read from end to end. Of the other ten, three are adopted for later phases, five wait, and two are declined.

**Cost.** SQLite's words for a plan aren't a promise, so `plans` can only warn, and stops if it doesn't know them. It knows the shape of a query, and not how many rows there will be. A backup needs Node, and the project's `cairn.toml` in the folder it is run in.

Record: [0137](../decisions/0137-the-rest-of-research-q-and-r.md).

### 0138: the road to 1.0

**Problem.** Nothing written down said when Cairn is 1.0. What v0.1 promises ended at `0.2`, the roadmap at Phase 9, and what would have to break was spread over the records' open questions. Then the film recommender was wanted on phones and a TV, and put off until Cairn is "stable", which needed a meaning.

**Options.** To break things after packages, or before there are any. Six months without a breaking release before 1.0, as an independent report would have it, or two weeks. For the apps: a framework of Cairn's own, a web page in a wrapper, or Cairn inside apps with native screens.

**Chosen.** Phase 7, `0.2` with everything that has to break, packages, Dolmen and `0.3`, two weeks in which nothing breaks, 1.0, and the apps after it. There is no date. Six things are settled before 1.0, among them that the library can grow without breaking a program and that nothing is accepted and then ignored. No app framework, unless two real apps repeat the same screen code.

**Cost.** Two weeks shows that a release holds under the project's own checks, and little about what strangers would find, and 1.0 doesn't wait for any: the maintainer was asked, and said that two weeks is enough. The apps wait, though the recommender's module ran unchanged inside a Swift program on a Mac.

Record: [0138](../decisions/0138-the-road-to-1-0.md).

### 0139: a `ToString` that printing doesn't use

**Problem.** Only a `public string ToString()` is a type's text (0015). One without the word is called by name and passed over by `$"{p}"` and `Console.Print(p)`, and nothing said so. People write a `ToString` to leave a field out, so a password in a plain `string` was printed by a type whose author had seen `login.ToString()` hide it.

**Options.** Let one without `public` count, refuse it, or warn. The first two change or break programs that build, which waits for `0.2`.

**Chosen.** A warning, C0322, in records, enums, classes and interfaces, with a fix that writes `public`. One marked `private` gets none.

**Cost.** The two still differ until `0.2`, and a warning is only read by whoever reads warnings. The list for `0.2` gained two neighbours: a `CompareTo` counts without `public`, and a record that holds a function passes for printable if it has a `ToString` of either kind.

Record: [0139](../decisions/0139-a-tostring-that-printing-doesnt-use.md).

### 0140: a model's budget can be a day's

**Problem.** `calls` and `tokens` hold for a run (0114), and a server is one run for as long as it is up. Once the budget was spent, every request that asked the model failed until a restart. Phase 7's readiness report put it first among the behaviour that surprised its author.

**Options.** A budget large enough for months, which one bad night can spend. One that comes back a little at a time, which is smoother and hard to hold against a bill. One for each visitor, which needs a visitor who can't choose who they are. The whole budget again each day.

**Chosen.** `every = "day"` beside the two. The day begins at midnight, UTC, what is left over is gone, and a question belongs to the day it was sent on. The clock only counts forwards. Without the line nothing changes. A test and an eval have no day, since each is one run and an eval has said what it may cost at most.

**Cost.** The count is the process's own, so a restart begins a new budget and two copies have one each. One visitor can still spend everybody's day.

Record: [0140](../decisions/0140-a-budget-by-the-day.md).

### 0141: what 0.2 breaks

**Problem.** `0.2` is the one release before 1.0 that may break programs. The road's list had seven lines. Tried, most were worse than written, and a fresh reader found ten more, nearly all one fault: Cairn takes something and then doesn't do it.

**Options.** For each: make it work, refuse it, or leave it. What is refused can be allowed later, and what is allowed can't be taken back, so refusing comes first.

**Chosen.** Every break is loud, with the fix written out. `outside` is said each time, since an agent that trusted its prompt made 273 refunds in 200 hostile runs. `Json.Write` stops at a number JSON hasn't got. `Db.Write` leaves, for SQL can't be held to writing alone. Generic code asks for `Equatable` and `Hashable`, which a type has by what it is made of. A program's own member wins over the library's. One failure has one name. And a list of things that were accepted and ignored is refused, from an interface nothing calls to the value of an `if` that nobody reads.

**Cost.** Most programs with an agent, a database or a generic `==` change a line. Four changes can't be pointed at by a compiler, so they open the release's notes. A type still can't choose its own `==`.

Record: [0141](../decisions/0141-what-0-2-breaks.md).

### 0142: a method that two interfaces both write

**Problem.** Two interfaces can each give `Hi()` a body, and a type can be both without writing one. On the type, and in generic code whatever its bound, it was the first interface's; through an interface it was that one's own. With different parameters, generic code passed the checker and didn't build.

**Options.** Leave it to the order of two names after a `:`. As C#, reach what an interface gives through the interface alone. As Rust, refuse the call that could mean either. As Java, have the type write it.

**Chosen.** Java's. The type writes its own, and both interfaces use it (C0229). It goes by the name, properties included, and one generic interface with two arguments is two interfaces.

**Cost.** An interface that gains a method with a body can break a type that has the same from another. A type with its own can't yet call the one it was given.

Record: [0142](../decisions/0142-a-method-two-interfaces-write.md).

### 0143: five more things that were taken and did nothing

**Problem.** Five were left after 0141, found while it was built and when it was reviewed. `await Task.All(tasks);` in generic code ended at the first `Err` where nobody read the answer, and ran every task where somebody did. A field twice in one `with` had the last one count. A capability twice in one `uses`, a `--grant` of a name that is no capability, and an option the Vite plugin doesn't know all passed without a word.

**Options.** Leave each, warn, or refuse it. All five can break a program, so they go in `0.2` or wait for `0.3`.

**Chosen.** Refuse the four (C0206, C0262, exit code 2, a `TypeError`), and have `Task.All` run every task wherever the function's types say `T`. A capability the program declares and doesn't use may still be granted, so a built module lists all that the project declares.

**Cost.** One `--grant` list for many programs works only where each of them knows every name. A wrong name in `cairn.toml` still grants nothing in silence, which a warning can end in any `0.2.x`.

Record: [0143](../decisions/0143-what-else-0-2-refuses.md).

### 0144: packages, kept on npm and allowed nothing

**Problem.** Phase 8 had collected 35 ideas and no order. And a method that one folder adds to `string` was seen in every file, so two packages that both add `Slug()` would stop a build that nobody could mend.

**Options.** For where packages live: a git tag, as 0008 had it; npm's registry, holding source; a registry of our own. For what one may do: what its code says it uses, or nothing until the project's line for it says so.

**Chosen.** npm, and nothing. An agent that wasn't told of 0008 argued against git: a tag moves, and a renamed account's old name is anybody's. Elm's packages broke on GitHub twice. Cairn fetches a package itself, chooses its version, and runs nothing in it. The rules come before the commands: `using` for a stranger's methods, one version of a package, a week's wait for a new one.

**Cost.** An author needs an npm account. Twelve of the 35 ideas stay, and the plan says where each of the others went. A package that may do nothing can still loop, stop the program, or lie.

### 0145: two packages in one program

**Problem.** Each package adds what it likes to `string`, and may make another's type its interface. With two strangers' in one program, whose is meant?

**Options.** The first one read; an error wherever two meet; or what a file says it uses, as C# and Rust have it. For later changes: editions, or none.

**Chosen.** A package's additions are seen where a file says `using`. A file's own package wins, then the type, then what it opened, and two of those are an error at the call and not before. Through an interface, the block that made it one is meant. Only whoever has the type or the interface may join them. `[MayGrow]` lets an enum get another case. No editions: `cairn = "0.2"` in a package already says what it was written for.

**Cost.** A package's `public` method can make a name unclear for somebody who opens two. They're told where. A value of a stranger's type goes into a record of your own before it can be another stranger's interface.

### 0146: what a package may do

**Problem.** `uses Net` holds a program, and everything in it has `Net`. A host's name in a grant is checked when a request is made, and by then nobody knows whose request it is.

**Options.** Refuse to build a package that uses more than its line allows, or refuse only to use that part. At run: keep note of whose code is running; a module for each package; or copies of the library's functions for each package that is held to a name.

**Chosen.** The part that isn't allowed can't be used, and the rest can: you can take a client's reads and leave its refunds. A package may name permissions of its own for that. The run uses copies. Who is asking is settled by where the call is written, so a task, a stream or a function that was handed on can't lose it. JavaScript is allowed by its name, by the program and nobody else.

**Cost.** 7 KB for a package that makes requests, reads settings and reads files, and 2 KB of loader, for whoever holds one to a name. What you hand a package, it has: your own function still runs as yours.

### 0147: getting a package

**Problem.** Whoever takes "the newest that fits" takes a stolen one within hours of its publishing. A lockfile holds the archive, and the build reads the folder. No package manager we read about says that an update wants something new.

**Options.** The newest that everybody's ranges allow, with a solver, or the oldest that everybody can work with, without one. npm fetches, or Cairn does. A version that asks for more is taken with a remark, or refused.

**Chosen.** The oldest, as Go does it. Cairn fetches from npm's registry itself, runs nothing of it, and takes only what is a week old. `cairn.lock` has a hash of the unpacked files and what each package's code asks for, which the compiler works out. A version that asks for more is refused by name, until you say that name back.

**Cost.** A bad version that asks for nothing new gets through. A project needs `cairn fetch` after a clone. A registry that wants a sign-in can't be used yet.

### 0148: giving a package

**Problem.** What goes wrong when somebody publishes is mostly a slip. The settings file goes out with the rest. A small fix breaks a thousand builds. It works at home, where the package is the program, and for nobody else.

**Options.** `npm publish` with a page of advice, Cairn doing all of it with a token of its own, or Cairn doing what comes before and npm the sending. The author says how big a change is, or a file with the interface does, or the two sources are compared.

**Chosen.** npm sends, and keeps the sign-in. Before that the package is checked as a stranger's program has it, tested, and compared with the version that is out, by what each declares `public` and what each asks for. A number that says less than what changed is refused. What goes out is a list, and nothing off the list goes.

**Cost.** A function that keeps its shape and does something else gets through. A key pasted into a source file goes out with it. Every package carries about 20 KB of loader for TypeScript.

### 0149: the server's memory

**Problem.** A server in Cairn holds a quarter to a third more memory at its peak than the same one in TypeScript. The bar is no more. It had been put off to this phase, with nobody knowing where the memory was.

**Options.** Lower the bar. Switch the engine's good compilers off, which gets there and slows every program. Move the JSON reader and the log's record into the module, for a gain nobody could name. Or say what it is, and leave the miss on the page.

**Chosen.** The last. The program's own data is the same size in both. The difference is what the engine's compilers took while they made the program fast, and what the allocator then kept. No setting closes it alone.

**Cost.** Two bars missed in public, the time's as well. The only two changes that seemed to help were taken out again, because the full benchmark saw nothing of them.

### 0150: keys that the program can't read

**Problem.** A program couldn't check who sent a webhook, or keep a note that a stolen database doesn't give away. The design was four weeks old and had waited for a secret that can be used without being read. That exists. But if any secret can be a key, a program can have a password's tag made, and anybody may try passwords against a tag at home.

**Options.** Any secret, any long one, or only one whose host says what it is a key for.

**Chosen.** The host says it: `crypto:hmac`, `crypto:seal` or `crypto:sign`, in the place where it would name a host. Three keys, one job each. The nonce is never the caller's and never the tests' seeded one. The context has to be written. Hex and base64 come along, in one spelling each.

**Cost.** One more word in `cairn.toml`. Keys made by the program, keys from keys, sealing to a public key and password hashing are left for whoever needs them first.

### 0151: does your code call it?

**Problem.** Lists of known flaws are long, and most of what is on them never runs, so nobody reads them.

**Options.** Leave out what isn't called, ask for the function at fault, or say beside each flaw who calls the package.

**Chosen.** The last. Nothing is left out, the exit code is as it was, and what your code calls comes first. It says that a run may load JavaScript that nobody calls.

**Cost.** It speaks of packages and not of functions, because npm's advisories do.

### 0152: a test's web calls

**Problem.** A test's questions to a model came from a file, and its web requests from the web, or from nowhere. What a program does when a service fails was hardly tested.

**Options.** A stand-in that the test writes, a server for each test, or a line for a request in the recording that is there.

**Chosen.** The line. The answer takes the place of the connection only, so the loader's own checks run as they do in earnest. A recording goes where a run may go and writes no key. An answer is for the test that sent the request, since a service's answer depends on what came before: the first version shared them, and a review found it. Failures are written by hand.

**Cost.** The file is version 3 where it has a request, which older versions refuse. Streams come whole. A test in which each request fails in turn is left open.

## Where it stands

As of 5 December 2026, release 0.0.42:

- **Done.** Phases 0, 1 and 2. All nine milestones of Phase 3.
- **Now.** Phase 4, with its [plan](../phase-4.md) written and its first four decisions accepted (0039 to 0042). Its first milestone, modules across files ([M1](#m1-modules-across-files-built)), is built and released; databases and a framework are designed ([0043](#0043-databases), [0044](#0044-a-framework-for-ai-services)); so is M2, what a module shows and the tools across files ([M2](#m2-what-a-module-shows-built)); the second round of design, for hosts, `async`, bindings and npm, is done ([0046](#0046-hosts) to [0049](#0049-npm-and-typescript)); M3, the standard library written down, is built ([M3](#m3-the-standard-library-written-down-built)); next is M4, small tools for agents. One of the phase's small items was built first: the manager for stuck coding agents ([0038](#0038-a-manager-for-stuck-coding-agents)).
- **Measured.** The first readiness score, by an independent agent on release 0.0.37: 28 out of 100, "for early adopters and side projects", with LeetCode's hard sample at 44 of 50 ([phase-3-readiness.md](../audits/phase-3-readiness.md)). From Phase 4 on, every phase ends with a security audit and a new score ([the audits](../audits/README.md)). Running notes are in [journal.md](journal.md).
- **Known gaps.** Each phase note ends with them. The longest list is [after M8](../phase-3.md#known-gaps-after-m8): valid Cairn the checker accepts and this phase doesn't compile (a function inside a function, `foreach` over a string, and others), each answered with C0301; and [after M9](../phase-3.md#known-gaps-after-m9).

## Patterns across the decisions

For a reader deciding how to extend Cairn, the decisions repeat a small number of arguments:

- **One way to do things.** No exceptions beside `Result` (0002), no formatter options (0025), six assertions (0024), no `Hashable` to write (0020), one constructor (0017). The reason given each time is the same: people and models mix up alternatives.
- **C#'s names and behaviour unless there is a reason.** 0018, 0019, 0021, 0023. Where Cairn differs it is deliberate and has a fix: an Option in place of `-1` or an exception.
- **Few dependencies, because of the size budget.** 0007 is cited by 0013, 0014, 0026, 0028 and 0034 to turn down a library.
- **One source of truth, reused.** The query database (0014) serves the CLI, the playground (0026), the language server (0028) and the MCP server (0031). `ide.rs` lives in the compiler for that reason.
- **Checked by running the real thing.** Editors are started (0029), benchmarks agree before timing (0027), the formatter verifies its own output (0025), a rename is re-checked (0028).
- **Saying what isn't done.** Untested editors are marked (0029); the line is never shown without what runs today (0032); known gaps are lists in the phase notes and in the fuzzer (0034).

## What the record doesn't say

- **Before the first commit.** One sentence in 0001 mentions an earlier notebook sketch. Nothing else about how the idea formed is in the repository.
- **Why the name.** No record explains "Cairn". [0009](../decisions/0009-file-extension.md) covers only the file extension.
- **Why the process rules loosened twice** on 29 and 30 November. The commits say what changed.
- **Dates.** Records 0019 and 0020 are dated 1 December; the commit that added them is dated 30 November. The dates on this page are the records' own.
- **Who did what.** Commits are authored under the maintainer's name, and 104 of the 137 on `main` carry a co-author line naming an AI model. The records say "the maintainer" for choices that were theirs (the four features of 0016, the font of 0030, Kotlin/Wasm in 0027, the nine changes of 0033) and "an independent agent" for reviews and research; they don't otherwise attribute work.
- **The reviews themselves.** What each review found is summarised in the phase notes and fix commits; the reviews' full text is not in the repository.
- **Decisions without a record.** The scope correction of Phase 1, Phase 2 going without an IR, and the process rules are in phase notes and commits, not decision records.

## Index of decisions

| # | Date | Phase | Decision | Here |
|---|---|---|---|---|
| [0001](../decisions/0001-focus.md) | 28 Nov | 0 | A general-purpose language for AI development | [0001](#0001-focus) |
| [0002](../decisions/0002-syntax-and-types.md) | 28 Nov | 0 | C#-style syntax, Rust-style types | [0002](#0002-syntax-and-types) |
| [0003](../decisions/0003-memory-wasm-gc.md) | 28 Nov | 0 | Memory managed by WebAssembly GC | [0003](#0003-memory) |
| [0004](../decisions/0004-generics-across-modules.md) | 28 Nov | 0 | Generics instantiated per type | [0004](#0004-generics-across-modules) |
| [0005](../decisions/0005-permissions.md) | 28 Nov | 0 | Functions declare the capabilities they use | [0005](#0005-permissions) |
| [0006](../decisions/0006-strings.md) | 28 Nov | 0 | UTF-16 strings, host-dependent representation | [0006](#0006-strings) |
| [0007](../decisions/0007-size-budget.md) | 28 Nov | 0 | A size budget, enforced in CI | [0007](#0007-size-budget) |
| [0008](../decisions/0008-packages.md) | 28 Nov | 0 | Packages from git as source | [0008](#0008-packages) |
| [0009](../decisions/0009-file-extension.md) | 28 Nov | 0 | The `.crn` extension | [0009](#0009-file-extension) |
| [0010](../decisions/0010-platform-targets.md) | 28 Nov | 0 | Platform targets; native apps embed a runtime | [0010](#0010-platform-targets) |
| [0011](../decisions/0011-target-and-optimisation.md) | 28 Nov | 0 | WebAssembly as the only target; `wasm-opt`; benchmarks | [0011](#0011-target-and-optimisation) |
| [0012](../decisions/0012-editor-support.md) | 28 Nov | 0 | One language server, two grammars | [0012](#0012-editor-support) |
| [0013](../decisions/0013-code-generation.md) | 29 Nov | 1 | Wasm written directly and validated | [0013](#0013-code-generation) |
| [0014](../decisions/0014-query-database.md) | 29 Nov | 1 | A query database keyed by content; the corpus | [0014](#0014-the-query-database-and-the-corpus) |
| [0015](../decisions/0015-printing-and-equality.md) | 30 Nov | 2 | Values print as code; data compares by value | [0015](#0015-printing-and-equality) |
| [0016](../decisions/0016-ai-first-tooling.md) | 30 Nov | 2 | Holes, an MCP server, budgets, record and replay | [0016](#0016-ai-first-tooling) |
| [0017](../decisions/0017-setting-class-fields.md) | 30 Nov | 2 | A constructor sets every field first | [0017](#0017-setting-class-fields) |
| [0018](../decisions/0018-standard-library-core.md) | 30 Nov | 2 | List and string members; out of range panics | [0018](#0018-the-first-standard-library) |
| [0019](../decisions/0019-closures.md) | 1 Dec | 2 | A lambda shares the variables it captures | [0019](#0019-closures) |
| [0020](../decisions/0020-hashed-collections.md) | 1 Dec | 2 | `Map`, `Set`, `Deque`; keys compared by value | [0020](#0020-map-set-and-deque) |
| [0021](../decisions/0021-math-parsing-and-main.md) | 1 Dec | 2 | `Math`, parsing returns an Option, `Main` | [0021](#0021-math-parsing-and-main) |
| [0022](../decisions/0022-buffers.md) | 1 Dec | 2 | `Bytes` and `Buffer<T>` | [0022](#0022-bytes-and-buffers) |
| [0023](../decisions/0023-scoped-buffers.md) | 1 Dec | 2 | Buffers freed at the end of their block | [0023](#0023-buffers-freed-by-scope) |
| [0024](../decisions/0024-tests.md) | 1 Dec | 3 | `cairn test` | [0024](#0024-cairn-test) |
| [0025](../decisions/0025-formatter.md) | 1 Dec | 3 | `cairn fmt` works on tokens | [0025](#0025-cairn-fmt) |
| [0026](../decisions/0026-playground.md) | 1 Dec | 3 | The playground runs in the browser | [0026](#0026-the-playground) |
| [0027](../decisions/0027-benchmarks.md) | 1 Dec | 3 | Benchmarks and the side-by-side guard | [0027](#0027-benchmarks) |
| [0028](../decisions/0028-language-server.md) | 1 Dec | 3 | `cairn lsp` | [0028](#0028-the-language-server) |
| [0029](../decisions/0029-editor-packages.md) | 1 Dec | 3 | Editor packages, tested by running editors | [0029](#0029-editor-packages) |
| [0030](../decisions/0030-code-font.md) | 1 Dec | 3 | JetBrains Mono, ligatures off | [0030](#0030-the-code-font) |
| [0031](../decisions/0031-holes-and-mcp-server.md) | 1 Dec | 3 | Typed holes and `cairn mcp`, as built | [0031](#0031-typed-holes-and-cairn-mcp-as-built) |
| [0032](../decisions/0032-positioning.md) | 1 Dec | 3 | The line | [0032](#0032-the-line) |
| [0033](../decisions/0033-roadmap-after-phase-3.md) | 1 Dec | 3 | The roadmap after Phase 3 | [0033](#0033-the-roadmap-after-phase-3) |
| [0034](../decisions/0034-fuzzer-and-panic-lines.md) | 2 Dec | 3 | A fuzzer; lines in panics | [0034](#0034-a-fuzzer-and-lines-in-panics) |
| [0035](../decisions/0035-one-answer-on-what-never-finishes.md) | 3 Dec | 3 | One answer on what never finishes, and on open types | [0035](#0035-one-answer-on-what-never-finishes-and-on-open-types) |
| [0036](../decisions/0036-cryptography-from-the-platform.md) | 3 Dec | 3 | Cryptography from the platform | [0036](#0036-cryptography-from-the-platform) |
| [0037](../decisions/0037-an-ignored-result-is-a-warning.md) | 3 Dec | 3 | An ignored `Result` is a warning | [0037](#0037-an-ignored-result-is-a-warning) |
| [0038](../decisions/0038-a-manager-for-stuck-agents.md) | 4 Dec | 4 | A manager for stuck coding agents | [0038](#0038-a-manager-for-stuck-coding-agents) |
| [0039](../decisions/0039-modules-across-files.md) | 4 Dec | 4 | Modules across files: a folder is a namespace | [0039](#0039-modules-across-files) |
| [0040](../decisions/0040-what-a-module-shows.md) | 4 Dec | 4 | Opaque types, and an interface nobody types | [0040](#0040-what-a-module-shows) |
| [0041](../decisions/0041-questions-and-promises.md) | 4 Dec | 4 | Questions and promises; how the library's list is set | [0041](#0041-questions-and-promises) |
| [0042](../decisions/0042-a-character-is-a-string.md) | 4 Dec | 4 | `text[i]` is a one-character string | [0042](#0042-a-character-is-a-string) |
| [0043](../decisions/0043-databases.md) | 5 Dec | 4 | SQLite and Postgres; SQL checked against the migrations | [0043](#0043-databases) |
| [0044](../decisions/0044-a-framework-for-ai-services.md) | 5 Dec | 4 | A framework for AI services, after v0.1 | [0044](#0044-a-framework-for-ai-services) |
| [0045](../decisions/0045-ten-features-from-two-researches.md) | 5 Dec | 4 | Ten features from two researches | [0045](#0045-ten-features-from-two-researches) |
| [0046](../decisions/0046-hosts.md) | 5 Dec | 4 | JavaScript hosts for v0.1, each promised when CI runs on it | [0046](#0046-hosts) |
| [0047](../decisions/0047-async.md) | 5 Dec | 4 | `await` pauses the stack; no state machines | [0047](#0047-async) |
| [0048](../decisions/0048-uses-checked-and-the-first-bindings.md) | 5 Dec | 4 | `uses` checked; borrowed functions; the first bindings | [0048](#0048-uses-checked-and-the-first-bindings) |
| [0049](../decisions/0049-npm-and-typescript.md) | 5 Dec | 4 | The compiler on npm as WebAssembly; plain objects in TypeScript | [0049](#0049-npm-and-typescript) |
| [0050](../decisions/0050-values-that-sort.md) | 6 Dec | 4 | Tuples, records and enums sort field by field | [0050](#0050-values-that-sort) |
| [0051](../decisions/0051-the-standard-library-list.md) | 6 Dec | 4 | `docs/stdlib.md` is the v0.1 list | [0051](#0051-the-standard-librarys-list) |
| [0052](../decisions/0052-research-batch-one.md) | 6 Dec | 4 | Ten research proposals validated, four adopted | [0052](#0052-the-first-ten-research-proposals) |
| [0053](../decisions/0053-emoji-shortcodes.md) | 6 Dec | 4 | Emojis by name in a string, `"\:frog:"` | [0053](#0053-emojis-by-name) |
| [0054](../decisions/0054-context-is-a-budget.md) | 6 Dec | 4 | Context is a budget: `context` for coding agents; a context budget, caches and cut results for agents in Cairn | [0054](#0054-context-is-a-budget) |
| [0055](../decisions/0055-deprecated.md) | 6 Dec | 4 | `[Deprecated]`, with `use:` for the fix | [0055](#0055-deprecated) |
| [0056](../decisions/0056-let-else-and-list-patterns.md) | 6 Dec | 4 | `let ... else`, and list patterns whose `..` binds nothing | [0056](#0056-let--else-and-list-patterns) |
| [0057](../decisions/0057-research-batch-two.md) | 6 Dec | 4 | Fourteen research proposals validated, seven adopted | [0057](#0057-the-second-fourteen-research-proposals) |
| [0058](../decisions/0058-the-home-page-in-few-words.md) | 6 Dec | 4 | The home page in few words, with a budget CI checks | [0058](#0058-the-home-page-in-few-words) |
