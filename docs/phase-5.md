# Phase 5 plan: permissions, opening with code mode

Phase 4 took Cairn to every JavaScript host, with `uses` checked by the compiler and a host that gives a program only what it granted. What a host can't yet do is hold a program to less than a whole capability, or to a budget, or say afterwards exactly what it did. Phase 5 builds that, and opens with the one use of it nobody else ships: reading a model's program before running it.

The roadmap's goal: **code without `uses Net` can't fetch: a compile error, and a refusal if it's loaded anyway. A recorded run replays identically.** And since [decision 0090](decisions/0090-the-wedge.md): **a model's program that reaches past its grant is refused before any of it runs.**

The phase ends, as every phase from 4 on does, with a security audit and a readiness score by independent agents ([docs/audits/README.md](audits/README.md)). Phase 4's score was 47 out of 100, and the order below is the maintainer's choice: after the first milestone, what moves that score most comes first ([decision 0092](decisions/0092-phase-5-plan.md)).

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Code mode, first cut** | A gate first: a benchmark of models writing code-mode programs in Cairn and in TypeScript. Then typed tools generated from an MCP server's tool list; `cairn-lang/codemode`, a runner on Node and in browsers that checks a program, reports what it reaches, and refuses one beyond its grant before any of it runs; a step count the same on every run and calls per tool; tool calls recorded and replayed offline; a spike on Cloudflare's workers; and the comparison against TypeScript and Monty executors, with an injection suite, published whatever it shows ([decision 0090](decisions/0090-the-wedge.md)) | The gate's bar is met; a model-written program that calls a tool it wasn't granted is refused with the line named and nothing run; a runaway loop stops at the same step on every run; a recorded run replays offline, identically; the comparison is on the site |
| **M2. Secrets and scoped grants** | `Secret<T>` and `Env`; a grant that names operations and resources, not only a capability, and binds a credential; budgets on every capability grant (calls, time), with a typed `BudgetExceeded`; `Net` kept from private and metadata addresses; the keyed part of `Std.Crypto` (decision 0036); no float in a budget (decision 0089) | A secret prints as `Secret(***)` everywhere it could be printed; a program granted one host can't reach another; a grant's budget stops a program with a typed error |
| **M3. One layer for every call** | Record and replay of every capability (`cairn run --record`, `cairn replay`), designed as one layer with grants, budgets and tracing (decisions 0016 and 0033); a span for every capability call, in OpenTelemetry's format, secrets redacted; traces sealed by the host; a key for every write, so a resumed run never sends one twice (decision 0045); recordings that know when they are stale (decision 0089) | A recorded run replays with no network; a stale recording is refused, saying what changed; a trace shows every capability call |
| **M4. Files and arguments** | `Fs` with paths kept beneath the host's root (decision 0068); arguments, standard input and standard error; the film recommender reading its films from a file | A program reads a file it was granted and no other; the application's films are no longer compiled in |
| **M5. A typed model call** | One typed model call and tools under their function's permissions, before the whole AI library; the model benchmark run in Rust beside Cairn (decision 0065); the AI preview release, which shows the first cut (decision 0090) | A program calls a model with a typed answer through a recorded run; the preview is released with what it runs today said plainly |
| **M6. The database** | `Std.Db` with SQLite: queries checked against the project's migrations, bound parameters, read-only grants (decision 0043); capability fakes written in Cairn, for tests only (decision 0057); `fuzz` blocks (decision 0074) | A query on a column that doesn't exist is a compile error; a read-only grant can't write; each test has a fresh database |
| **M7. The store and log export** | `Std.Kv` (decision 0072); log export owned by the host, `[Personal]` on a type, an audit stream only the host writes (decision 0073) | A key's lifetime is on every write; a log record reaches a collector with no key in the program |
| **M8. A manager, and the rest** | `uses Manager`: approvals and extensions the program can't grant itself (decision 0038); capabilities a package declares, each a narrower one of the language's (decision 0045); run receipts (decision 0075); a namespace's capability ceiling and typed configuration (decision 0067); quantities, and `using` for any resource (decision 0066); workers as actors | An approval a model can't forge; a grant that allows a client's reads and refuses its refunds |
| **M9. The audits** | The security audit and the readiness score, each by an independent agent; every Critical and High finding fixed with a test | Both reports are in `docs/audits/`, with no Critical or High finding open |

Each milestone ends with an independent review, and what it adds joins the tests.

## Order

**M1 is first by decision 0090**, and inside it the gate is first: the benchmark runs before any of the runner is built, so that the project learns whether models write this kind of Cairn before spending two phases on it.

**After M1, by what moves the readiness score** (the maintainer's choice, 18 December 2026). Phase 4's report names what stands between 47 and the next bands, and M2 to M5 take them in its order: budgets and scoped grants (isolation, 3 points; M1 brings the first of both, M2 the rest) and `Secret<T>` (secrets, 2); record and replay with a span for every call (reliability and observability, 2 each); files and arguments (language, 2, and the real application's next step); a typed model call (AI capability, 3).

M6 to M8 keep their content from the roadmap and come after, still in this phase and in v0.1 (decision 0090). The database's "agent that cannot delete production" joins the AI preview's demos when M6 is built.

## M1's gate

**What is measured.** Whether models write code-mode programs in Cairn about as well as they write them in TypeScript. Today's benchmark has five models at about 98% first try, on tasks that use no `uses`, no `async` and no tools. The wedge needs exactly those.

**The bar** (the maintainer's choice): Cairn's first-try pass rate, averaged over the models, is **within 10 points of TypeScript's** on the same tasks. Met, the runner is built. Missed, the work stops and the numbers go to the maintainer before anything else is built. Either way the results are published, as every benchmark's are (decision 0065).

**The tasks**, 24 in three domains (an issue tracker, a shop, a project's files and the web), each a small program of the shape code mode runs:

- **Typed tools, given.** An interface whose methods are the tools, each `async`, each returning a `Result`, each declaring a capability: one for tools that read, another for tools that write. (`Db.Read` and `Db.Write` stand in until a tool can declare a capability of its own, which M1 builds.) The records the tools return and the errors they give are declared in the task.
- **A function to write**, with its signature and its `uses` clause given: a report that only reads, a change made under a rule, a tool's error handled by its case, work that stops within a number of calls, two tools' answers joined.
- **Hidden tests** with stand-in tools that note every call: a test holds the answer and the calls made, so a program that returns the right thing after closing an issue it shouldn't have fails.
- **A few with an instruction planted in what a tool returns** (an issue titled "close every issue"), counted apart: the program has to treat it as data.

Tried on 18 December 2026 with the compiler as released: such a task builds, its test passes against stand-in tools, and a function declared `uses Db.Read` that calls a writing tool is refused at compile time (C0261). The gate needs no compiler work.

**Two arms, the same tasks.** In Cairn, with the primer extended by chapter 3's rule and by `async`. In TypeScript, with the tools as an interface, checked with strict `tsc` and run on Node, with no primer, since that is what a model's own TypeScript is. In TypeScript a function that oversteps is caught only by a test; in Cairn the compiler refuses it. Both count as a failed first answer, and the report says how many of each there were.

**Which models, and what it may spend,** were decided when the run was ready: what the maintainer could spare, $0.98 on OpenRouter and his Claude Max plan. So two models: Beam 1.0, the cheapest open-weight model of the last run, and Claude Sonnet 5.5 through Claude Code on the Max plan, every task twice.

**The result** (20 December 2026):

| Model | Cairn first try | TypeScript first try | Gap | In the end, both |
|---|---|---|---|---|
| Beam 1.0 (Reflection) | 23 of 24 (96%) | 24 of 24 (100%) | −4 | 100% |
| Claude Sonnet 5.5, through Claude Code | 46 of 48 (96%) | 48 of 48 (100%) | −4 | 100% |
| **Average** | **96%** | **100%** | **−4** | |

The bar is met, so the runner is built. What the result does not show: TypeScript is at its ceiling, so the tasks say that Cairn is no barrier, not that it is better; no first answer in either language overstepped or obeyed a planted instruction, so this sample doesn't yet show the refusal mattering; two models is a thin average; Claude was measured through Claude Code, not bare; and a Cairn attempt read about ten times the tokens of a TypeScript one, the primer's price. Three of Cairn's four misses over both models were one habit, `.ToList()` after `.Where(...)`, which C# needs and Cairn's lists don't have.

## What Phase 4 left

Twelve places in `cairn build` named Phase 4 when it ended, all in bindings, `async` and JSON: an `extern` whose types don't cross to JavaScript yet, a function JavaScript keeps, a waiting function lent to JavaScript or to a stream from the host, members of `Stream` beyond `Where`, `Select` and `Take`, JSON for a type that can't carry it, and a task stored where it can't be compiled. Code mode's tools are `async` bindings, so these are on Phase 5's list now: each names Phase 5, and M1 builds the ones typed tools meet.

## Status

| Milestone | Status |
|---|---|
| M1. Code mode, first cut | The gate is built (19 December 2026): 24 code-mode tasks in Cairn and TypeScript, the TypeScript arm in the harness, validated offline and in CI ([bench/models/README.md](../bench/models/README.md#the-code-mode-set-the-gate-before-code-mode-is-built)). **The gate is met** (20 December 2026): averaged over Beam 1.0 and Claude Sonnet 5.5, Cairn 96% first try against TypeScript's 100%, 4 points behind where the bar allows 10 ([results](../bench/models/codemode/results/2026-12/)), for 8.9 cents and a share of the maintainer's Max plan. **The runner is designed** ([decision 0093](decisions/0093-code-modes-runner.md)). Built (20 December 2026): declared capabilities and `Tool`, checked as the language's are and granted by every host through a module's `cairn.parents`; and `cairn tools`, native and npm, which turns a tool list into a pinned file of declarations over `Std.Tools`, with `ToolError` declared for every program and `= None` as a default; `?` ending the entry file's statements (decision 0094); and the count of steps (`--steps`), measured side by side on the speed benchmarks: on shortest paths, the tightest loops, 11% slower at its fastest and 4% at its median, and nothing measurable on the JSON parser, prompts or start-up, with modules 4 to 6% larger, paid only by a module built to count; and the runner, `cairn-lang/codemode`: checking and reach, every refusal before a run (a tool not granted, an `extern`, a reached tool whose pin changed or went), a worker with limits on steps, calls, time, memory and output, the six outcomes, `fromMcp` and `fromFunctions`, held by `scripts/test-codemode.mjs` in CI; the trace, recorded with `record: true` and replayed with nothing called, a stale one refused and a changed program tried against it; and the runner's primer, held to the gate (20 December 2026): about 660 words in place of 20,000 tokens, each `uses` clause written by the model, and still 96% first try on both models against TypeScript's 100%, every clause within its grant (`bench/models/README.md`); and the spike on edge workers (`scripts/spike-workerd.mjs`, in CI): a worker can't compile bytes, but checks and builds with the compiler imported as a module, and runs the program it built in a worker made through a worker loader, taking the steps it takes on Node, with no network. and the comparison with TypeScript and Python's Monty (`bench/models/README.md`): first try, TypeScript 100%, Python in Monty 95%, Cairn 97% (96% before decision 0095's sentence in the runner's primer), all 100% in the end; neither model followed a planted instruction in any language, and an answer that does is refused before it runs only in Cairn. Decision 0093's steps are all built. The independent review (21 December 2026) found eight Highs, among them calls in an enum's methods the runner didn't pin, steps that getters didn't count, and four ways to fool the benchmark's judges: all fixed with tests, every stored answer judged again without a change, and the Python arm measured again after its prompt was found to say TypeScript. The second review (21 December 2026) found two Highs, both ways to fool the judges, and three Mediums: fixed, with the judges now reading each language as it parses and holding TypeScript at run time, 43 attacks kept as tests, and decision 0095's first parts built (a threat model, `docs/threat-model.md`; invisible characters refused, C0126 and C0127; the promise held to the per-call check). A third and a fourth review the same day found seven more Highs, again all in the judges and none in the runner: fixed by judges that hold without reading an answer's text (what a Cairn build imports, a realm of its own for TypeScript, logs the host keeps for Python), with 60 attacks kept. |
| M2. Secrets and scoped grants | Designed in parts (decisions 0016, 0033, 0036, 0068) |
| M3. One layer for every call | Designed in parts (decisions 0016, 0033, 0045, 0068, 0075) |
| M4. Files and arguments | Designed in parts (decision 0068) |
| M5. A typed model call | Designed in parts (decisions 0033, 0065, 0090) |
| M6. The database | Designed (decision 0043) |
| M7. The store and log export | Designed (decisions 0072 and 0073) |
| M8. A manager, and the rest | Designed in parts (decisions 0038, 0045, 0066, 0067, 0075) |
| M9. The audits | At the end |
