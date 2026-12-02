# 0033: What proves the line comes sooner: roadmap changes after Phase 3

- Status: accepted
- Date: 2026-12-01

## Context

Decision 0032 gives Cairn one line to be weighed against: the language your model writes and your product can safely run. Read against it, the roadmap had three weaknesses:

- **Nothing measured the first half.** That agents write Cairn reliably was claimed and never tested.
- **Everything that makes Cairn different arrived late**, in Phases 5 to 7. Until then it is a small general-purpose language that models have never seen.
- **Speed had outrun validation.** Three phases were built in days and checked mostly by agents. The independent reviews of Phase 3 kept finding programs that passed `cairn check` and then failed to build.

An independent agent read the roadmap, the decisions, the spec and the phase notes and proposed about sixty additions. The maintainer accepted nine changes from the resulting proposal. This record is those nine, and the further ideas that serve the line.

## Decision

No phase is removed or reordered. Each gains work that proves the line sooner.

### Phase 3 gains two milestones

- **M8. A fuzzer for the compiler, and line numbers in panics.** Generated programs are checked for a chain of promises: a program that passes `cairn check` builds; what it builds is valid WebAssembly; formatting it changes nothing the second time. A panic names its file and line, not only its function.
- **M9. A public benchmark of models writing Cairn.** Tasks with hidden tests, run by more than one vendor's models, with and without `cairn mcp`; first-try pass rate, rounds of fixes and tokens, published on the website beside the speed benchmarks. It runs a real MCP client against the server, which nothing had.

Phase 3 is done when both are in.

### Phase 3's goal is five editors, not nine

VS Code (with Cursor, Windsurf and VSCodium), Neovim, Emacs, Vim and Helix are tested by running them. Zed and Sublime Text stay as drafts marked untested, and JetBrains IDEs and Visual Studio as instructions, each finished when someone who uses it asks. Decision 0012's list of nine stands as the list of editors Cairn means to support; it is no longer what Phase 3 waits for.

### Phase 4 starts with multi-file modules

Namespaces and `using` across files (spec chapter 6) had no phase. They are Phase 4's first milestone, because the language server, the MCP server, rename and holes all work on one file until then, and real work is many files.

Phase 4 also gains:

- **A written list of the v0.1 standard library**, decided as one surface and not example by example.
- **The compiler on npm**, so `npx cairn-lang check` works, and a way to import a `.crn` file into a TypeScript project with its types. This is the small first step of decision 0032, pulled forward from Phase 8.

### The `.d.ts` importer moves to after v0.1

The roadmap's own risk table said unions, overloads and structural types would defeat it. Until then, bindings are `extern` declarations written by hand or by an agent, and a tool checks them against the `.d.ts`.

### An application built in Cairn is chosen before Phase 4 ends

The project builds one real program in Cairn for itself, and it is an agent product, so that the standard library grows toward what AI startups build. Which one is the maintainer's choice, made before Phase 4 is done.

### Phase 5 is designed as one layer, and ends with an AI preview

Grants, budgets, recording and tracing share one place where the host sees every capability call. They are designed together, with:

- **`Secret<T>`**: a value that prints as `Secret(***)`, has no schema, and is redacted in traces. `Env` returns it. Without it, values that print as code (decision 0015) and traces that hold what was read (decision 0016) leak secrets by default.
- **One rule for lambdas**: a function uses whatever its function-typed parameter uses, so `items.Select(x => Fetch(x))` needs no rule of its own.
- **A trace format that can carry more later**: resuming a run from its trace, and replaying it with each call's errors injected.

**An AI preview release follows Phase 5**: permissions, one typed model call, tools and replay, before the whole AI library. It lets someone outside the project try the second half of the line months before v0.1.

### Phase 6 gains

- **Cairn programs as MCP servers.** `cairn serve --mcp` exposes a program's `[Tool]` functions: typed, sandboxed, permissions declared.
- **Replies that carry usage**: tokens, cost, model and stop reason alongside the typed value.
- **Two provider adapters**: Anthropic, and "OpenAI-compatible", which covers most local setups.
- **A panic boundary for tools**: a panic inside a `[Tool]` function is a tool error the model sees, not the end of a paid run.
- **A rule for untrusted content**: once fetched content has entered a conversation, a tool that can write needs approval.

### Phase 7 gains

- **Fault-injection replay**: a recording is run again once per capability call, with that call replaced by each error its type allows.
- **Resuming a run from its trace**: recorded effects are replayed up to a crash or a pause, and the run continues live.

### Running model-written Cairn at run time is in scope

A program hands the embedded compiler a short Cairn program a model wrote; it is checked, and run with narrower permissions and a budget. It is built as a prototype after Phase 6, and only if M9's numbers show models write Cairn well enough for it to work.

### Driven by the benchmark

- **Diagnostics for habits from other languages** (`new`, `null`, `try`/`catch`, `?:`), each with its fix, added where M9's failures show models reach for them.
- **`cairn init --agent`** writes the agent notes, the MCP settings and the Cairn skill into a project.

## Still parked

Considered and not placed in a phase: multimodal prompts, eval statistics and baselines, a trace viewer, snapshot assertions, property tests from types, a playground tour that runs AI examples from recordings, a stability statement with automatic migrations, per-dependency permission grants, and an API and capability diff at publish.

## Not doing

- Macros, operator overloading, a pipeline operator, a general effect system, exceptions: each adds a second way to write the same thing, which is what "one way to do things" (decision 0001) rules out.
- Embedding Python, and a package registry of our own (decisions 0001 and 0008 already say so).

Phases 10 (UI with signals) and 13 (native mobile apps) stay where they are, after v0.1. The proposal to drop them was not taken: they block nothing, and they should not shape earlier decisions.

## Why

- **The fuzzer and the benchmark are the counterweight to speed.** One finds what the reviews found by hand; the other turns the project's main claim into a number, and its failures say what to improve.
- **Modules first**, because every tool built in Phase 3 stops at the edge of one file.
- **A preview after Phase 5**, because a team judging Cairn before then sees none of what makes it different.
- **The MCP server and the npm route are small first steps**: a team can try Cairn on one piece of what it already has.

## Consequences

- `docs/phase-3.md` has nine milestones; the website's progress section shows seven of nine done.
- `docs/roadmap.html` and `docs/guide.md` carry the changes.
- The benchmark needs model access the maintainer provides: which vendors' models, and how much to spend, are set when M9 starts.
- More in each phase means v0.1 comes later than it would have. What is added is what makes v0.1 worth adopting.

## Open

- The benchmark's models and budget.
- Which application the project builds in Cairn.
- The design of modules beyond what spec chapter 6 says.
