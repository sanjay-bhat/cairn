# 0090: The wedge: Phase 5 opens with code mode, measured first

- Status: accepted (v0); its decision 2, the rest of Phase 5 in v0.1, is replaced by [0096](0096-v0-1-ends-at-phase-5.md)
- Date: 2026-12-18

## Context

Research O ([docs/research/2026-12-17-wedge.md](../research/2026-12-17-wedge.md)) asked whether "the safest way to run code a model wrote" is the right wedge for Cairn, who needs it, and what the smallest convincing milestone is. It proposed fifteen things. Its sources were opened on 18 December 2026 by agents that only fetched the cited addresses, as decision 0089's were.

**What held.**

- Code mode is mainstream. Cloudflare's post argues models do better writing code because "LLMs have seen a lot of code"; its API server puts over 2,500 endpoints behind two tools in about 1,000 tokens. Anthropic's post reports 150,000 tokens down to 2,000, and says running agent code "requires a secure execution environment with appropriate sandboxing, resource limits, and monitoring".
- **No product the report names checks, before running, what a model's program can reach.** Vercel's AI SDK says its code mode "does not perform type checking"; Cloudflare's docs show only declarations "shown to the model"; LangChain's QuickJS runs "without a compile step". Pydantic's Monty is the one that checks types, against stubs of the functions the host passes, optionally; it does not report what a program reaches, and its limits are time, memory and recursion, with no step count.
- TACIT (EPFL, a preprint, CAIS '26) checks agent-written Scala 3 in capture-checked "safe mode" before running, with "no significant loss in task performance" on τ²-bench, no secret leaked in its classified mode over 131 trials per model, and every AgentDojo injection blocked but one. LACUNA rejects "8.6% of generations ... before execution, with 0.7 retries per query".
- .NET's Code Access Security "is not supported as a security boundary" and is "an unsupported legacy technology".

**What the report got wrong, or couldn't show.**

- **Cloudflare's code mode replays.** Its runtime's `approve` "resumes a paused execution through replay", and a `step` returns its recorded result without running again. The report said it had no replay.
- **TACIT has budgets and records runs.** Its README says an agent "cannot perform effects beyond its budget", and `--record` logs every execution. It was evaluated on six models, three of them open, not three. What it lacks is Wasm isolation and replay.
- **Kotlin/Wasm is stable** (since Kotlin 2.5.0), not alpha or beta.
- **Unverified:** JEP 486's page refused every fetch (HTTP 403), so Java's Security Manager is cited only as the report reported it; Roc's wiki page didn't open; Gleam's 70% "admired" and Rust's 41.6% sit in chart images. E2B says "94 of the Fortune 100 have signed up", which is sign-ups, not use.
- **A risk the report missed.** Cloudflare's documentation says `WebAssembly.instantiate()` in a worker "only supports pre-compiled modules". A runner that compiles a model's Cairn program inside a worker, then runs it, may not work there without Cloudflare's Dynamic Worker Loader. Node and browsers compile bytes freely.

The questions that reorder the roadmap went to the maintainer. The five rows they weren't asked (O-1, O-10, O-12, O-13 and O-15) were put to them as recommendations, and they accepted them the same day.

## Decision

Asked and answered on 18 December 2026:

1. **Phase 5 opens with "code mode, first cut", measured first.** Its first step is a benchmark of what the wedge rests on and nobody has measured: whether models write Cairn programs that use `uses` and typed tools as well as they write today's tasks (about 98% first try, on tasks that use neither). The runner is built if they do. If they don't, the project learns it before spending Phases 5 and 6 on it.
2. **The rest of Phase 5 keeps its place in v0.1**, as later milestones of the same phase: `Std.Db`, `Std.Kv`, Datadog export, durable runs, run receipts and the full Manager chain. Only the order changes.
3. **The first cut runs on Node and in browsers**, where compiling bytes is allowed. A short spike settles what Cloudflare's workers need before a Workers adapter or starter is promised.
4. **The code-mode benchmark is published whatever the result**, as the Rust comparison is (decision 0065): Cairn against a TypeScript executor and Python's Monty, with a prompt-injection suite, before the AI preview release.

**The first cut.** Each piece is on the roadmap already, in Phase 5 or 6; this record moves them forward and cuts them down.

| Piece | What it is | From |
|---|---|---|
| Measure | `bench/models` tasks that use `uses`, typed tools and budgets, run on the same models, Claude included | O-9 |
| Runner | `cairn-lang/codemode`: `run({ code, tools, grant, budget })`, the compiler in-process (Wasm), on Node and in browsers | O-3, in part |
| Typed tools | Cairn declarations generated from an MCP server's `tools/list`, each tool a narrow capability, shown to the model as signatures | O-4; Phase 6's "MCP servers as typed tools" and decision 0045's package capabilities, cut down |
| Refusal before running | Check, errors with fixes, and a reach report with every check; a program beyond its grant is refused and nothing runs | O-5; `check`, `--emit reach` and the `run` tool's `refused` exist |
| Budgets | A step count the compiler instruments, the same on every run, and calls per tool; going over is a typed error | O-6; Phase 5's budgets and fuel (0057) |
| Replay | Every tool call recorded; replay offline, identical every time; each recorded call carrying the hashes of what it answered (0089, A-S3) | O-7 |
| Benchmark | About 30 code-mode tasks, several models, against TypeScript and Monty, success first try and in the end, tokens, and an injection suite counting refusals before running; published as it comes out | O-8 |

## Verdicts on report O's proposals

| Row | Proposal | Verdict |
|---|---|---|
| O-1 | "The check before the sandbox" as the pitch: Cairn inside isolates, adding refusal before running, a reach report and replay | **Adopted**, corrected: Cloudflare already replays, so Cairn's own claims are refusal before running, a reach report a person approves, and a deterministic step count, with replay alongside |
| O-2 | "Code mode, first cut" as Phase 5's first milestone | **Adopted** by the maintainer, measured first (decision 1) |
| O-3 | `cairn-lang/codemode` on Node, `workerd` and browsers, with an adapter for Cloudflare's `Executor` | **Adopted in part** by the maintainer: Node and browsers first; `workerd` and the `Executor` adapter (`execute(code, providersOrFns, options?)`) after the spike (decision 3) |
| O-4 | Typed Cairn tool declarations from an MCP server's tool list | **Adopted**, in the first cut |
| O-5 | A reach report with every check, and refusal before any of it runs | **Adopted**, in the first cut |
| O-6 | Fuel counted by instrumenting the program, beside per-tool call budgets | **Adopted**, in the first cut |
| O-7 | Record and replay limited to tool calls, first | **Adopted**, in the first cut |
| O-8 | A code-mode benchmark against TypeScript and Monty, with an injection suite, published whatever the result | **Adopted** by the maintainer (decision 4) |
| O-9 | `bench/models` tasks that use `uses`, tools and budgets | **Adopted** by the maintainer, as the first cut's first step (decision 1) |
| O-10 | Name TACIT, Monty and Dynamic Workers in the records and on the site, and answer the Java and .NET history | **Adopted.** This record names them; the site's comparison waits for the benchmark's numbers. The answer to Java and .NET: a Cairn grant is an import the module never receives, enforced by the engine, not a check a shared runtime makes on its own stack (decision 0068, item 8) |
| O-11 | `Std.Db`, `Std.Kv`, Datadog export, durable runs, receipts and the full Manager chain after the wedge | **Adopted** by the maintainer as later milestones of Phase 5, still in v0.1 (decision 2) |
| O-12 | Phase 5's AI preview release recast as the injection, budget and replay demo | **Adopted.** The preview shows the first cut: an MCP server, a task, an injected instruction refused before anything ran, a runaway loop stopped at the same step every run, and the trace replayed offline. The agent that can't delete production comes when `Std.Db` does |
| O-13 | Reach out to TACIT's authors and the AgentDojo community for a comparison | **Deferred** until the benchmark has numbers to share. Any message goes out from the maintainer in person |
| O-14 | A Workers starter: a `search`/`execute` MCP server whose `execute` runs Cairn | **Deferred** by the maintainer's answer, until the spike says what workers need (decision 3) |
| O-15 | Positioning led by permissions, with syntax presented as familiarity | **Adopted.** Readable, safe syntax is offered by Kotlin, Swift, Gleam, MoonBit and C#; checked `uses`, enforced by which imports exist, is not |

## Why

- **Measure the claim the wedge rests on before building on it.** Cairn's benchmark is about 98% first try, but on tasks with no `uses`, no tools and no budgets (decision 0054 says so). The wedge needs those programs written well. A small benchmark costs little against two phases.
- **Corrected claims are stronger claims.** Saying Cloudflare has no replay, when it does, is the first thing a reviewer from there would catch. What survives the correction, refusal before running and a reach report a person can approve, is what no product named here ships.
- **The order changes, not v0.1.** Every piece moved is already on the roadmap. Nothing is dropped; the database, the store and the Manager chain come after, in the same phase.
- **Node and browsers first** because Cloudflare's own documentation puts compiling inside a worker in doubt, and a promise of `workerd` that turns out to need a paid, beta product would be a claim beyond what runs (decision 0032).

## Consequences

- Phase 5's first milestone is code mode's first cut, opening with the benchmark of programs that use `uses` and tools. The roadmap's Phase 5 card says so, and the AI preview becomes the first cut's demo.
- `bench/models` gains code-mode tasks and a Claude run; `bench/` gains the comparison against TypeScript and Monty.
- A spike on compiling and running inside a worker comes before any promise of `workerd` for the runner. It also settles decision 0089's deferred N-13.
- `docs/research/README.md` gives report O's fifteen rows their verdicts and this record, and no row is left to validate.

## Open

- What a TypeScript executor for the comparison is: QuickJS (as Vercel's and LangChain's are) or a Dynamic Worker. The benchmark's design decides it.
- Whether the first cut needs `Secret<T>` for a tool's credentials, or whether the host holding them, as Cloudflare's bindings do, is enough at first.
