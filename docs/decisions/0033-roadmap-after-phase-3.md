# 0033: What proves the line comes sooner: roadmap changes after Phase 3

- Status: accepted; Postgres's database part, listed here among the generated clients, is native instead, by [0043](0043-databases.md); its rule that a write needs approval once fetched content has been read, and its parked eval statistics and trace viewer, are taken up by [0045](0045-ten-features-from-two-researches.md); its Phases 10 and 13 left the plan with [0130](0130-phase-9-is-dolmen.md); what it gave Phase 7 left it with [0131](0131-phase-7-plan.md)
- Date: 2026-12-01

## Context

Decision 0032 gives Cairn one line to be weighed against: the language your model writes and your product can safely run. Read against it, the roadmap had three weaknesses:

- **Nothing measured the first half.** That agents write Cairn reliably was claimed and never tested.
- **Everything that makes Cairn different arrived late**, in Phases 5 to 7. Until then it is a small general-purpose language that models have never seen.
- **Speed had outrun validation.** Three phases were built in days and checked mostly by agents. The independent reviews of Phase 3 kept finding programs that passed `cairn check` and then failed to build.

An independent agent read the roadmap, the decisions, the spec and the phase notes and proposed about sixty additions. The maintainer accepted nine changes from the resulting proposal. This record is those nine, the further ideas that serve the line, and four practices taken from OCaml as Jane Street uses it, a language chosen by its best-known user for the reason Cairn wants to be chosen: code that is hard to get wrong and cheap to review.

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

The design of modules takes two things from OCaml:

- **A type can hide what it is made of.** A module exports the type's name and the functions that make and use it, and nothing else can build one. A value that was checked once (an email address, a positive amount, a `Secret`) stays checked, because there is no other way to get one.
- **Every module has a written public interface, generated and never typed.** The compiler writes a short summary of what a module offers (`cairn check --emit outline` is its start) and checks it. An agent reads a few hundred tokens of interface in place of the file.

Phase 4 also gains:

- **A written list of the v0.1 standard library**, decided as one surface and not example by example. With it, **one naming rule for what can fail**: from a function's name alone it is clear whether it panics or returns an `Option` or `Result`. Today indexing a list panics and `Get` returns an option, with no rule stated, and a model has to guess which is which.
- **The compiler on npm**, so `npx cairn-lang check` works, and a way to import a `.crn` file into a TypeScript project with its types. This is the small first step of decision 0032, pulled forward from Phase 8.

### The `.d.ts` importer moves to after v0.1

The roadmap's own risk table said unions, overloads and structural types would defeat it. Until then, bindings are `extern` declarations written by hand or by an agent, and a tool checks them against the `.d.ts`.

### An application built in Cairn is chosen before Phase 4 ends

The project builds one real program in Cairn for itself, and it is an agent product, so that the standard library grows toward what AI startups build.

**The first choice is the maintainer's film recommendation engine** ([sanjay-bhat/film_recommendation_engine](https://github.com/sanjay-bhat/film_recommendation_engine)). Its recommender already exists as a command-line program in Python, Rust, C# and Go, so a Cairn version has four to be compared with. It grows with the roadmap: the plain recommender first, the service once Phase 4 and 5 allow, and then what such a product would be built as today, an agent that takes a request in words, calls typed tools (search by meaning, filter, look up a title) and returns typed picks with reasons, within a budget and replayable. The choice can change if a better fit appears; it is confirmed or replaced before Phase 4 is done.

### Cairn's first real library is a client for a payments API

Once Phase 4 lands, the first library written in Cairn for others to use is an unofficial, typed client for Stripe's public API: every request and response a record, every failure a `Result`. It is chosen because almost every startup takes payments on its first day, and because it leans on exactly what makes Cairn safe: the API key is a `Secret`, and the code is granted the network for one host and nothing else.

It is run against the provider's test mode only. The project never handles real payment credentials or moves real money.

### Phase 5 is designed as one layer, and ends with an AI preview

Grants, budgets, recording and tracing share one place where the host sees every capability call. They are designed together, with:

- **`Secret<T>`**: a value that prints as `Secret(***)`, has no schema, and is redacted in traces. `Env` returns it. Without it, values that print as code (decision 0015) and traces that hold what was read (decision 0016) leak secrets by default.
- **One rule for lambdas**: a function uses whatever its function-typed parameter uses, so `items.Select(x => Fetch(x))` needs no rule of its own.
- **A trace format that can carry more later**: resuming a run from its trace, and replaying it with each call's errors injected.

**An AI preview release follows Phase 5**: permissions, one typed model call, tools and replay, before the whole AI library. It lets someone outside the project try the second half of the line months before v0.1.

**What the preview shows first is an agent that cannot delete production.** Research done for this decision (below) found that the harm every AI company recognises is an agent destroying data: in April 2026 one found an over-powered infrastructure key and deleted a company's data and its backups, and in July 2025 one deleted a production database during a code freeze. The preview's first demonstration is an agent given a database or infrastructure client that exposes only safe operations: whatever the model writes, the destructive call is not there to make, even with a full-power key held as a `Secret`.

**Its second demonstration is an agent that spends money within a budget.** Built on the payments client, the agent's payment tool carries a budget: going past it returns a typed error, a tool that moves money asks for approval, and every call is recorded so a disputed charge can be replayed. This is described as defence in depth, never as the control: the provider's own limit is the authority, a count kept by the program can drift from what was really charged, and so the budget is checked against what the provider reports.

**A grant names what may be done, not only where.** A permission for one host is too coarse: in the April 2026 incident the safe and the destructive operations were on the same host. In Phase 5 a grant can name operations and resources (read this table; post to this channel), and a credential is bound to its grant, so a granted host can't be used with someone else's key. Typed clients are how this reaches programs, which makes the clients below part of the safety story and not only a convenience.

**Approval by a person is a built-in step.** A capability call can pause for a person's yes, and continue or be refused. Payment providers and published guidance both expect a person to approve the riskiest actions, so denial alone is not enough.

### After the payments client: clients for what AI teams depend on

Cairn gets its clients from **a generator of its own**, which turns a service's published API description into typed records, functions and a scoped permission. The companies that generated client libraries for the large AI providers stopped being a route during 2026, and the open generators fit a language with enums that carry data and no null poorly. The payments client is where the generator is built: a shared base first (web requests, JSON, retries, paging, webhook checks), then the generator aimed at a subset of Stripe (payments, customers, billing, webhooks), then other services to prove it is general.

The next three are **GitHub, Postgres (with Supabase), and email through Resend**. Two independent pieces of research landed on the same three: they are among the services AI teams use most, and each is a place where an agent's mistake leaks data or can't be undone. Slack follows, written by hand, since it publishes no current description. Model providers are covered by Phase 6's adapters.

Clients are not built by reusing JavaScript libraries through interop: those would run outside Cairn's permission checks.

### Phase 6 gains

- **Cairn programs as MCP servers.** `cairn serve --mcp` exposes a program's `[Tool]` functions: typed, sandboxed, permissions declared.
- **MCP servers as typed tools.** A command reads a server's list of tools and writes typed Cairn declarations, each with its `uses` clause, using the same type mapping as the client generator. It is partial by nature: a tool that doesn't say what it returns comes back as untyped JSON.
- **Replies that carry usage**: tokens, cost, model and stop reason alongside the typed value.
- **Two provider adapters**: Anthropic, and "OpenAI-compatible", which covers most local setups.
- **A panic boundary for tools**: a panic inside a `[Tool]` function is a tool error the model sees, not the end of a paid run.
- **A rule for untrusted content**: once fetched content has entered a conversation, a tool that can write needs approval.

### Phase 7 gains

- **Fault-injection replay**: a recording is run again once per capability call, with that call replaced by each error its type allows.
- **Resuming a run from its trace**: recorded effects are replayed up to a crash or a pause, and the run continues live.
- **Expect tests.** A test prints a value, and `cairn test` writes what it printed into the source file beside it. When behaviour changes the test shows the difference, and one command accepts it. An agent writes the call, the compiler fills in the result, and a person reviews a diff. Values already print as code (decision 0015), which is the hard part.

### Running model-written Cairn at run time is in scope

A program hands the embedded compiler a short Cairn program a model wrote; it is checked, and run with narrower permissions and a budget. It is built as a prototype after Phase 6, and only if M9's numbers show models write Cairn well enough for it to work.

### Driven by the benchmark

- **Diagnostics for habits from other languages** (`new`, `null`, `try`/`catch`, `?:`), each with its fix, added where M9's failures show models reach for them.
- **`cairn init --agent`** writes the agent notes, the MCP settings and the Cairn skill into a project.

## What the research found

Three independent agents researched, on 1 and 2 December 2026, which services AI teams depend on, how a new language gets clients for them, and what goes wrong when agents act. Their findings and sources are summarised in the proposal this record came from. What they found against the premise is kept here, because it shapes how the line is spoken:

- Sandboxes that keep credentials from model-written code already exist for JavaScript and Python. What is distinct in Cairn is narrower than the line alone suggests: budgets as typed errors, exact replay, and permissions in every function's signature.
- A permission limits the damage of injected instructions; it does not stop them misusing what was rightly granted.
- No large AI company was found asking publicly for a new language. Their money is going to runtimes, sandboxes and security testing, which is the ground Cairn has to prove itself on.

## Still parked

Considered and not placed in a phase: multimodal prompts, eval statistics and baselines, a trace viewer, property tests from types, a playground tour that runs AI examples from recordings, a stability statement with automatic migrations, per-dependency permission grants, and an API and capability diff at publish.

## Not doing

- Macros, operator overloading, a pipeline operator, a general effect system, exceptions: each adds a second way to write the same thing, which is what "one way to do things" (decision 0001) rules out.
- Embedding Python, and a package registry of our own (decisions 0001 and 0008 already say so).
- From OCaml: functors, polymorphic variants and GADTs (each a second or third way to say the same thing, and the parts newcomers and models get wrong), and effect handlers (a general effect system; Cairn's narrower form, where the host supplies every capability, already gives testing and replay).

Phases 10 (UI with signals) and 13 (native mobile apps) stay where they are, after v0.1. The proposal to drop them was not taken: they block nothing, and they should not shape earlier decisions.

## Why

- **The fuzzer and the benchmark are the counterweight to speed.** One finds what the reviews found by hand; the other turns the project's main claim into a number, and its failures say what to improve.
- **Modules first**, because every tool built in Phase 3 stops at the edge of one file.
- **A preview after Phase 5**, because a team judging Cairn before then sees none of what makes it different.
- **The order of what is built in Cairn follows what each needs**: the film recommender first because it needs the least, the payments client once programs can reach the network, and the paying agent once permissions and budgets are enforced.
- **The MCP server and the npm route are small first steps**: a team can try Cairn on one piece of what it already has.
- **The OCaml practices are about review, not power.** Each makes a change smaller to read: a diff of expected output, an interface in place of a file, a type that can't be built wrongly, a name that says how a function fails.

## Consequences

- `docs/phase-3.md` has nine milestones; the website's progress section shows seven of nine done.
- `docs/roadmap.html` and `docs/guide.md` carry the changes.
- **The benchmark is run by hand before each release, not in CI**, which keeps its cost small. The maintainer has a Claude subscription and no paid API accounts, so Claude is run through that subscription and the other vendors' models through whatever free access they offer. Which models that allows, and whether each provider's terms permit this use, are checked when M9 starts; the published numbers say which models were run and how.
- More in each phase means v0.1 comes later than it would have. What is added is what makes v0.1 worth adopting.

## Open

- The benchmark's exact models, settled when M9 starts from what free access exists then.
- Whether the film recommendation engine stays the application the project builds in Cairn.
- The payments client's name.
- How a grant spells operations and resources, decided in Phase 5 with scoped capabilities.
- The design of modules beyond what spec chapter 6 says.
