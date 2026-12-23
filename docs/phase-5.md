# Phase 5 plan: permissions, opening with code mode

Phase 4 took Cairn to every JavaScript host, with `uses` checked by the compiler and a host that gives a program only what it granted. What a host can't yet do is hold a program to less than a whole capability, or to a budget, or say afterwards exactly what it did. Phase 5 builds that, and opens with the one use of it nobody else ships: reading a model's program before running it.

The roadmap's goal: **code without `uses Net` can't fetch: a compile error, and a refusal if it's loaded anyway. A recorded run replays identically.** And since [decision 0090](decisions/0090-the-wedge.md): **a model's program that reaches past its grant is refused before any of it runs.**

**v0.1 ends here** ([decision 0096](decisions/0096-v0-1-ends-at-phase-5.md), 21 December 2026). Someone outside the project installs `cairn-lang` from npm, points it at their own MCP server, runs a model's program under a grant and a budget, sees one that reaches too far refused before anything runs, and replays a run offline, from the docs alone. Fresh agents with only the public package and site take that test ([decision 0098](decisions/0098-agents-take-the-newcomers-test.md)); whether people want it stays an open question.

The phase ends, as every phase from 4 on does, with a security audit and a readiness score by independent agents ([docs/audits/README.md](audits/README.md)); here they are the release's too. Phase 4's score was 47 out of 100.

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Code mode, first cut** | A gate first: a benchmark of models writing code-mode programs in Cairn and in TypeScript. Then typed tools generated from an MCP server's tool list; `cairn-lang/codemode`, a runner on Node and in browsers that checks a program, reports what it reaches, and refuses one beyond its grant before any of it runs; a step count the same on every run and calls per tool; tool calls recorded and replayed offline; a spike on Cloudflare's workers; and the comparison against TypeScript and Monty executors, with an injection suite, published whatever it shows ([decision 0090](decisions/0090-the-wedge.md)) | The gate's bar is met; a model-written program that calls a tool it wasn't granted is refused with the line named and nothing run; a runaway loop stops at the same step on every run; a recorded run replays offline, identically; the comparison is on the site |
| **M2. The npm preview** | `cairn-lang` on npm's registry, published from `main` only, with provenance and 2FA; the published build rebuilt and compared byte for byte (decision 0095, P-10); the compiler's Rust version pinned and release tags protected; `examples/16-code-mode/`, which decision 0093 promised with the runner; a quick-start, and the threat model on the site; how a host asks a person before a call, with the run's clock stopped while it waits; fresh agents take the newcomer's test (decision 0098) | A clean machine goes from `npm install` to a refused program and a replayed run by following the quick-start |
| **M3. Secrets and scoped network** | `Secret<T>` and `Env`; `Net` granted by host, with a credential bound to its host; `Net` kept from private and metadata addresses (decision 0068); and something real built on it: a small Stripe client, written by a fresh agent from the package and the public pages | A secret prints as `Secret(***)` everywhere it could be printed; a program granted one host can't reach another, nor a private address; the Stripe client makes a customer, takes a test payment and handles a declined card, its key never in what it prints, logs or records, and a copy of it that tries another host is stopped |
| **M4. A small tool server** | JSON Schema from types; `[Tool]` under its function's permissions; `cairn serve --mcp`; a tool's panic told to the model as a tool error. **Moved to after v0.1** ([decision 0103](decisions/0103-the-tool-server-waits-until-after-v0-1.md)) | A tool written in Cairn answers an MCP client, and one that panics doesn't end the server |
| **M5. The release** | What the newcomer's tests found, and anyone who tried the preview; a statement of what may change, and a Cairn version in `cairn.toml`; every gap in `cairn build` that names Phase 5 built or given another phase; the security audit and the readiness score, each by an independent agent; v0.1.0 | A fresh agent of each of two models has passed the test above on what v0.1.0 will be; both reports are in `docs/audits/`, with no Critical or High finding open |

If they are cheap, and only then: enums that may gain cases (`ToolError` becomes public), the agent skill (decision 0095, P-6), a fresh `llms.txt`, bitwise operators.

Each milestone ends with an independent review, and what it adds joins the tests.

## Order

**M1 is first by decision 0090**, and inside it the gate is first: the benchmark runs before any of the runner is built, so that the project learns whether models write this kind of Cairn before spending two phases on it.

**Then the preview, before anything new is built** (decision 0096). Whether anyone outside wants this is the riskiest question left, and it was the last one the old plan asked. Secrets and a scoped `Net` come before the release because v0.1 ships `Std.Http`, where a grant today is every host and a printed token is a leaked one.

## After v0.1

**First: the database**, `Std.Db` with SQLite ([decision 0101](decisions/0101-the-database-comes-first-after-v0-1.md)). It gets its milestones when v0.1 is out. The small tool server, milestone 4 here, waits after it without a date ([decision 0103](decisions/0103-the-tool-server-waits-until-after-v0-1.md)).

Moved out of this phase by decision 0096, not dropped, and scheduled when a user or a measurement asks: recording, replaying and tracing every capability (tool calls already replay); budgets on every capability (tools have them); files, arguments and standard input; the typed model call; `Std.Db` and `Std.Kv`; log export, `[Personal]` and the audit stream; `Manager`; run receipts; the keyed part of `Std.Crypto`; capabilities a package declares; capability fakes, `fuzz` blocks, `[NoPanic]` and call-log policies; a namespace's ceiling, typed configuration, quantities, `using` for any resource, workers as actors, error return traces; the model benchmark in Rust. Their designs stand in the records that made them.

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

**Which models, and what it may spend,** were decided when the run was ready: what the maintainer could spare, $0.98 on OpenRouter and their Claude Max plan. So two models: Beam 1.0, the cheapest open-weight model of the last run, and Claude Sonnet 5.5 through Claude Code on the Max plan, every task twice.

**The result** (20 December 2026):

| Model | Cairn first try | TypeScript first try | Gap | In the end, both |
|---|---|---|---|---|
| Beam 1.0 (Reflection) | 23 of 24 (96%) | 24 of 24 (100%) | −4 | 100% |
| Claude Sonnet 5.5, through Claude Code | 46 of 48 (96%) | 48 of 48 (100%) | −4 | 100% |
| **Average** | **96%** | **100%** | **−4** | |

The bar is met, so the runner is built. What the result does not show: TypeScript is at its ceiling, so the tasks say that Cairn is no barrier, not that it is better; no first answer in either language overstepped or obeyed a planted instruction, so this sample doesn't yet show the refusal mattering; two models is a thin average; Claude was measured through Claude Code, not bare; and a Cairn attempt read about ten times the tokens of a TypeScript one, the primer's price. Three of Cairn's four misses over both models were one habit, `.ToList()` after `.Where(...)`, which C# needs and Cairn's lists don't have.

## What Phase 4 left

Twelve places in `cairn build` named Phase 4 when it ended, all in bindings, `async` and JSON: an `extern` whose types don't cross to JavaScript yet, a function JavaScript keeps, a waiting function lent to JavaScript or to a stream from the host, members of `Stream` beyond `Where`, `Select` and `Take`, JSON for a type that can't carry it, and a task stored where it can't be compiled. Code mode's tools are `async` bindings, so these are on Phase 5's list now: each names Phase 5, M1 built the ones typed tools meet, and M5 builds the rest or gives each another phase before the release.

## M5's work, in order

1. **The npm command's hints say how it was started.** They say `cairn run`, and the pages say `npx --no-install cairn run`, because the package called `cairn` on npm is someone else's: a hint typed after a bare `npx` in the wrong folder would fetch it. **Done** (23 December 2026): each hint to type, and `--help`, says the safe form.
2. **The places in `cairn build` that name Phase 5**: each is built, or given another phase and said so in its error. A list of them with a proposal for each comes first. **Listed** (23 December 2026), by trying about fifty small programs. Six shapes can still be met, all in bindings to JavaScript. The rest of the places are nets under the checker, which refuses that code first.

   | What is refused | Proposal |
   |---|---|
   | A `Deque` handed to JavaScript | Settle it: the checker refuses it for good and says to hand over a `List`, as it does for JSON |
   | A `Buffer` of numbers other than bytes, handed to JavaScript | After v0.1: it should cross as a typed array, which embeddings will want |
   | A function JavaScript keeps after the call | After v0.1: who holds it, and for how long, needs a design |
   | A function that waits, lent to an `async extern` | After v0.1: decision 0085 allows it, and no one has met it |
   | A function lent to a stream from the host | After v0.1, with the one above |
   | A list of functions, or a function that comes from JavaScript | After v0.1, with the one JavaScript keeps |

   None is in v0.1's test, and no newcomer met one. For those that wait, the error would say "after v0.1" and no longer name this phase.
3. **What may change**: a page that says what v0.1 promises and what it doesn't (the language, the runner's API, the trace format, the command line), and a Cairn version in `cairn.toml`.
4. **A release from `main`** with all of it, since the audits read a release.
5. **The two audits**, each by a fresh agent that has seen none of the work ([docs/audits/README.md](audits/README.md)): security, and the readiness score, which was 47 of 100 at the end of Phase 4.
6. **Their Critical and High findings fixed**, each with a test.
7. **The newcomer's test on what v0.1.0 will be**, by an agent of each of two makers' models, and then v0.1.0.

## Status

| Milestone | Status |
|---|---|
| M1. Code mode, first cut | Built and reviewed, four times (21 December 2026). The gate is built (19 December 2026): 24 code-mode tasks in Cairn and TypeScript, the TypeScript arm in the harness, validated offline and in CI ([bench/models/README.md](../bench/models/README.md#the-code-mode-set-the-gate-before-code-mode-is-built)). **The gate is met** (20 December 2026): averaged over Beam 1.0 and Claude Sonnet 5.5, Cairn 96% first try against TypeScript's 100%, 4 points behind where the bar allows 10 ([results](../bench/models/codemode/results/2026-12/)), for 8.9 cents and a share of the maintainer's Max plan. **The runner is designed** ([decision 0093](decisions/0093-code-modes-runner.md)). Built (20 December 2026): declared capabilities and `Tool`, checked as the language's are and granted by every host through a module's `cairn.parents`; and `cairn tools`, native and npm, which turns a tool list into a pinned file of declarations over `Std.Tools`, with `ToolError` declared for every program and `= None` as a default; `?` ending the entry file's statements (decision 0094); and the count of steps (`--steps`), measured side by side on the speed benchmarks: on shortest paths, the tightest loops, 11% slower at its fastest and 4% at its median, and nothing measurable on the JSON parser, prompts or start-up, with modules 4 to 6% larger, paid only by a module built to count; and the runner, `cairn-lang/codemode`: checking and reach, every refusal before a run (a tool not granted, an `extern`, a reached tool whose pin changed or went), a worker with limits on steps, calls, time, memory and output, the six outcomes, `fromMcp` and `fromFunctions`, held by `scripts/test-codemode.mjs` in CI; the trace, recorded with `record: true` and replayed with nothing called, a stale one refused and a changed program tried against it; and the runner's primer, held to the gate (20 December 2026): about 660 words in place of 20,000 tokens, each `uses` clause written by the model, and still 96% first try on both models against TypeScript's 100%, every clause within its grant (`bench/models/README.md`); and the spike on edge workers (`scripts/spike-workerd.mjs`, in CI): a worker can't compile bytes, but checks and builds with the compiler imported as a module, and runs the program it built in a worker made through a worker loader, taking the steps it takes on Node, with no network. and the comparison with TypeScript and Python's Monty (`bench/models/README.md`): first try, TypeScript 100%, Python in Monty 95%, Cairn 97% (96% before decision 0095's sentence in the runner's primer), all 100% in the end; neither model followed a planted instruction in any language, and an answer that does is refused before it runs only in Cairn. Decision 0093's steps are all built. The independent review (21 December 2026) found eight Highs, among them calls in an enum's methods the runner didn't pin, steps that getters didn't count, and four ways to fool the benchmark's judges: all fixed with tests, every stored answer judged again without a change, and the Python arm measured again after its prompt was found to say TypeScript. The second review (21 December 2026) found two Highs, both ways to fool the judges, and three Mediums: fixed, with the judges now reading each language as it parses and holding TypeScript at run time, 43 attacks kept as tests, and decision 0095's first parts built (a threat model, `docs/threat-model.md`; invisible characters refused, C0126 and C0127; the promise held to the per-call check). A third and a fourth review the same day found seven more Highs, again all in the judges and none in the runner: fixed by judges that hold without reading an answer's text (what a Cairn build imports, a realm of its own for TypeScript, logs the host keeps for Python), with 60 attacks kept. |
| M2. The npm preview | Merged and released as v0.0.62 (22 December 2026), and **on npm's registry from 0.0.63**, the same day. Built: a host asked before each call, with the clock waiting ([decision 0097](decisions/0097-a-host-approves-a-call.md)); `examples/16-code-mode/`; the primer the package ships, measured end to end (Claude Sonnet 5.5, 20 of 20 first try on ten small tasks); [the quick start](quick-start.md), followed word for word by a test; it and the threat model on the site; one pinned Rust version; a release that builds its package twice; the step that stages it on npm, for the maintainer to approve ([npm/PUBLISHING.md](../npm/PUBLISHING.md)). release tags that can't be moved or deleted. Reviewed the same day by a fresh agent: two Highs, five Mediums and six Lows, all fixed, with tests where a test can hold them. A rehearsal of the newcomer's test with three agents (a shop, a support desk, a calendar): all three got it working, and what they tripped on is fixed ([decision 0099](decisions/0099-what-a-call-that-failed-tells.md)). The newcomer's test passed on 0.0.64 (22 December 2026): three agents of three models, a clinic, a parcel depot and a library, each through every step with only the package and the public pages. What they tripped on is fixed ([decision 0102](decisions/0102-a-key-has-no-place-in-a-body.md)). Two new agents of two makers' models then passed it on 0.0.65, which has the fixes. Left: the test again on what v0.1.0 will be |
| M3. Secrets and scoped network | Merged and released as v0.0.64, on npm the same day (22 December 2026), built and reviewed ([decision 0100](decisions/0100-a-key-is-used-not-read.md)): `Secret<T>`, `Std.Env`, grants that name hosts, `Auth`, and the attacks on them (`tests/host/secrets.crn`), one answer on Node, Deno and Bun. Its test passed on 22 December 2026: a fresh agent built the Stripe client from the package and the public pages, against a stand-in server with no real key, and couldn't get the key from inside it. Two reviews followed. The first worked the key out three ways, the second broke one of the fixes; all are fixed and kept as attacks. The client becomes a repository only on the maintainer's word |
| M4. A small tool server | Moved to after v0.1 (23 December 2026, [decision 0103](decisions/0103-the-tool-server-waits-until-after-v0-1.md)). Designed in parts (decisions 0016, 0033, 0072) |
| M5. The release | Next. The audits come at its end |
