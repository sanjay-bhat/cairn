# Feature research B: the language and its ecosystem, compared with others

- Date: 2026-12-05
- By: an independent research agent, one of two asked the same question separately (the other is [features-builders](2026-12-05-features-builders.md))
- Asked: what do comparable languages and platforms have that Cairn lacks, what do they get wrong that Cairn can get right, and what can only Cairn do because of how it is built?
- Status of each proposal: [README.md](README.md)

This is the agent's report as it was handed back, unedited. It is a model's output: its sources were found by the agent and have not yet been checked by anyone else, and anything without a source is the agent's own judgement, as it says. Validating each proposal is Phase 4's work before it closes ([README.md](README.md)).

---

# Cairn feature proposals: the language and its ecosystem compared with others

I read AGENTS.md, the whole roadmap (every phase card and "What changed" entry), the decision index plus 0016, 0033 and 0043, spec chapters 1–7 and the open questions, and docs/references.md. I left out anything the roadmap already plans: the Rust, Zig, Go, Ruby, C++ and OCaml ideas, code mode, the scripting layer, the manager, contracts, fuzz blocks, expect tests, editions, MVS, the transparency log, `cairn audit`, the tuned model, `embed`, `[Deprecated]`, `cairn fix` and the run tool. Where I'd change or bring forward a planned item, I mark it **Change**. Anything without a source is my own judgement.

## Small (days each)

**S1. Power asserts. New.** When `Assert.True(cart.Total() <= limit)` fails, it prints the value of every sub-expression (`cart.Total()` = 120, `limit` = 100).

- *Why:* agents fix tests by reading what the failure says. Values already print as the code that makes them (0015), so most of the work is done.
- *Evidence:* Kotlin ships this as an official compiler plugin and Kotest 6 builds on it ([kotlinlang.org/docs/power-assert](https://kotlinlang.org/docs/power-assert.html)).
- *Where:* Phase 4, the test runner.

**S2. `dbg(expr)`, after Gleam's `echo`. New.** It prints the expression's text, `file:line` and value, then returns the value. It stays pure, because `Console.Print` is pure. `cairn publish` refuses code that still has one, and a single fix removes them all.

- *Evidence:* Gleam's `echo`, its refusal to publish with it, and its remove-all action ([gleam.run](https://gleam.run/news/hello-echo-hello-git/)).
- *Where:* Phase 4.

**S3. C#'s `is not` binding after an early exit. New.**

```cairn
if (users.Get(id) is not Some(user)) return Err(NotFound(id));
Send(user);   // bound here
```

- *Why:* models write guard clauses constantly, and C# developers already write exactly this (C# 9). The alternative today is nesting.
- *Where:* Phase 4. It depends on the checker's "known true" scoping.

**S4. List patterns, from C# 11. New.** `match items { [] => …, [first, ..rest] => … }`.

- *Why:* chapter 2's patterns have no list form. Parsers and recursive code, which the roadmap names as Cairn's strength, want one, and C# users expect it.
- *Where:* Phase 4.

**S5. Other languages' library names as certain fixes. Change** (widens 0033's diagnostics "driven by the benchmark").

- *What:* a table from C#, TypeScript, Python and Rust names to Cairn's, for example `list.Length`/`len(x)`/`push` → `Count`/`Add`. Each is offered as a fix marked certain.
- *Evidence:* in a 2026 Rust study, hallucinated APIs were 41% of non-compiling samples ([arXiv 2604.27001](https://arxiv.org/pdf/2604.27001)). Missing symbols and incompatible parameter types lead across languages ([arXiv 2608.00661](https://arxiv.org/pdf/2608.00661)).
- *What changes:* build the table up front from the stdlib list (0041), rather than waiting for benchmark failures. Phase 4.

**S6. Holes that respect `uses`. Change** to 0031.

- *What:* in a function without `uses Net`, a hole's `functions` list leaves out functions that need `Net`, or flags them with the clause the fix would add.
- *Why:* only Cairn has both holes and checked capabilities. Without this, the hole suggests code that won't compile.
- *Where:* with Phase 4 M6's `uses` rule.

**S7. `cairn why Net`. New.** Prints the call path from the entry point (or from a test or tool) to each use of a capability.

- *Evidence:* `cargo tree -i` and govulncheck's reachable paths. A reviewer asks "why does this now need Net?" of every agent-written PR.
- *Where:* Phase 5. It is also an `cairn mcp` tool.

**S8. A strict profile for production code. New.** A `[lints]` table in `cairn.toml`, as in Cargo. One shipped profile denies `Unwrap`, `todo`, `dbg`, `panic` and `JsValue` outside tests.

- *Evidence:* agents use TypeScript's `any` far more often than people do ([arXiv 2602.17955](https://arxiv.org/html/2602.17955)). `Unwrap` and `JsValue` are Cairn's equivalents. Rust's `[lints]` table is the model ([doc.rust-lang.org](https://doc.rust-lang.org/cargo/reference/lints.html)).
- *Where:* Phase 4, beside the GitHub Action.

**S9. Prompt templates with checked placeholders. Change** to `embed` (Phase 6).

- *What:* `embed<TriageVars>("prompts/triage.md")`. A `{name}` in the file with no matching field, or a field the prompt never uses, is a compile error.
- *Why:* a missing variable in a prompt fails silently. *(Judgement.)*

**S10. Ship `llms.txt` and the primer in Phase 4. Change** (planned for Phase 7).

- *Evidence:* few-shot context is one of the levers that measurably closes the gap for low-resource languages ([arXiv 2501.19085](https://arxiv.org/html/2501.19085v1)). Cairn is the extreme case of a low-resource language.
- *Detail:* the M9 benchmark already has a primer. Publish it at a stable URL, and have `cairn init --agent` write it into new projects.

**S11. A rule: no code runs at install or build, ever. New** (decide now, applies in Phase 8). No `build.rs`, no `postinstall`. Planned compile-time evaluation stays limited to pure functions, so it can't do I/O. `cairn publish --npm` publishes with npm provenance.

- *Evidence:* both Shai-Hulud waves spread through npm install scripts, the second through pre-install ([Unit 42](https://unit42.paloaltonetworks.com/npm-supply-chain-attack/)).
- *Why only Cairn can claim it:* pure-only evaluation makes "a dependency can't run code on your machine" a guarantee the compiler checks.

**S12. Error bars on evals. Change** (unparks "eval statistics" from 0033). `[Pass(min: 0.9)]` reports a confidence interval and a paired comparison against the last recording, and warns when the dataset is too small to tell.

- *Why (my own arithmetic):* on 50 rows, a score of 0.9 has a 95% interval of about ±0.08, so the threshold mostly measures noise.
- *Where:* Phase 7.

## Medium (a milestone each)

**M1. Schema lowering for each provider, checked when compiling. Change** to chapter 5. This is the most concrete finding of the research.

- *The problem:* chapter 5's table can't be sent as it stands.
  - OpenAI's strict mode needs every field in `required`, and the root can't be `anyOf` ([Azure's mirror of OpenAI's subset](https://learn.microsoft.com/he-il/azure/ai-services/openai/how-to/structured-outputs)). Chapter 5 maps `T?` to "not required" and an enum with data to `oneOf`, so `Llm.Ask<Sentiment>` would be rejected at the root.
  - Claude's structured outputs drop numeric and length limits ([Claude docs](https://platform.claude.com/docs/en/build-with-claude/structured-outputs)), so `[Range]` and `[MaxLength]` must move into descriptions and be checked by Cairn after parsing.
- *What:* each adapter lowers schemas to its provider's subset. Each attribute it drops becomes a client-side check that feeds the retry. A type that can't be expressed for the model named in `cairn.toml` is a compile error with a fix.
- *Where:* Phase 6, before the adapters.

**M2. Capabilities that libraries define, naming operations. Change.** Spec chapter 3 lists "user-defined capabilities" under not in v0. This gives 0033's "a grant names operations" a shape in the language.

```cairn
public capability Stripe.Refund : Net;   // a narrower Net, declared by the client package
async Result<Refund, StripeError> Refund(ChargeId id) uses Stripe.Refund { … }
```

- *Why:* the host grants `Stripe.Read` and not `Stripe.Refund`. "An agent that cannot delete production" then holds for every client, not only for `Db.Read`, which already works this way.
- *Where:* Phase 5's design of grants. Depends on scoped capabilities.

**M3. Capability fakes written in Cairn, for tests only. New.** For example, `[Fake(Stripe.Api, InMemoryStripe)]`: a Cairn class implements a capability's interface, for stateful tests that replay can't cover.

- *Evidence:* swapping a service's provider in tests is the most-cited practical win of Effect-TS ([guide](https://dev.to/stacknotice/effect-ts-complete-guide-typescript-that-handles-errors-properly-2026-dpc)).
- *Boundary:* only test runners may install fakes, so this never becomes the general effect system 0033 rejects.
- *Where:* Phases 5 and 7.

**M4. Structured concurrency. Change**, to be decided in Phase 4 M5's async design.

- *What:* a `Task` can't outlive the function that started it. Leaving one neither awaited nor returned is an error, and cancelling a parent cancels its children.
- *Why:* agent loops run tool calls in parallel. A task that leaks keeps spending budget after its caller returns, and budgets should belong to a scope.
- *Evidence:* Swift task groups and Kotlin's `coroutineScope`, including Swift 6 turning data-race problems into compile errors ([swift.org](https://swift.org/blog/announcing-swift-6/)).
- *Urgency:* after M5 ships this is a breaking change.

**M5. Deterministic simulation testing. Change** (extends Phase 7's fault-injection replay).

- *What:* `cairn test --sim --seeds 1000`. Virtual `Clock`, a seeded order for when awaited tasks complete, and injected latency and errors on `Net`, `Llm` and `Db`. Every failing seed replays exactly.
- *Evidence:* FoundationDB had to be designed for this from the start, and Antithesis intercepts at the hypervisor ([Antithesis](https://antithesis.com/docs/resources/deterministic_simulation_testing/), [TigerBeetle](https://tigerbeetle.com/blog/2026-08-20-protocol-aware-dst)).
- *Why only Cairn:* every source of nondeterminism already passes through the host, so Cairn gets this from the language itself. It is a better headline than fault injection on its own.
- *Depends on:* the Phase 5 trace layer and Phase 4 async.

**M6. A step budget ("fuel"), counted deterministically. Change** (adds to the planned budgets).

- *What:* the compiler counts loop back-edges and calls. Going over returns `BudgetExceeded`, and the same input always gives the same count.
- *Evidence:* Shopify Functions cap WebAssembly runs at a fixed instruction count. Because counts are deterministic, developers reproduce production runs locally ([shopify.dev](https://shopify.dev/docs/apps/build/functions/optimize-instruction-counts)). A wall-clock budget isn't reproducible, and browsers offer no fuel of their own.
- *Where:* Phase 5. The scripting layer and code mode need it, and the notebook's stop button reuses it.

**M7. OpenTelemetry from the capability layer, with no code. New.** The host already sees every capability call. It emits spans following OpenTelemetry's conventions for model calls: model, tokens, cost, tool calls and grant decisions, with `Secret` values redacted.

- *Why:* the readiness score's governance and deployment parts, and enterprise buyers, expect traces. Nobody should have to instrument code by hand. *(Judgement.)*
- *Where:* Phase 6, on Phase 5's single layer.

**M8. Tests and evals cached by what they depend on. New.** Hash each test's and eval's transitive code, embedded prompts, model, dataset and recordings. Re-run only what changed, and report "unchanged since run X".

- *Evidence:* Unison identifies definitions by the hash of their content ([unison-lang.org](https://www.unison-lang.org/learn/the-big-idea/)). The query database already keys by content.
- *Why:* evals cost money, so this matters more for them than for tests.
- *Where:* Phase 7.

**M9. A review summary for agent-written PRs. Change** (brings 0033's parked "API and capability diff at publish" forward into Phase 4's GitHub Action).

- *What:* the Action comments with the interface diff (0040), capability changes ("`Sync` now `uses Net`", with S7's path), new `Unwrap`, `[]` and `panic` sites, and holes left behind.
- *Why:* this applies the OCaml "smaller to review" practices to PRs.

**M10. A package search for agents, and a guard against invented packages. New.**

- *What:* `cairn mcp` gets a `packages` tool backed by the Phase 8 log, so agents find real packages rather than inventing git URLs. `cairn add`, when an agent runs it, warns on a repository that is very new or not in the log.
- *Evidence:* hallucinated package names run at 5.2% for commercial models and 21.7% for open ones, and many recur ([arXiv 2406.10279](https://arxiv.org/html/2406.10279v3)). With packages from git, any invented GitHub URL can be registered by an attacker.
- *Where:* Phase 8.

**M11. The grammar for local models. New.** `cairn grammar --gbnf` (also for XGrammar and Outlines) exports Cairn's syntax, and the JSON grammar of a schema, for local open-weight servers.

- *Why:* the local adapter needs schema enforcement where the server has no structured-output support, and the tree-sitter grammar already exists.
- *Evidence:* constraining by type halved compile errors ([PLDI'25, arXiv 2504.09246](https://arxiv.org/abs/2504.09246)). A later paper found that unconstrained generation did better on functional correctness ([arXiv 2606.21619](https://arxiv.org/pdf/2606.21619)), so I'd ship syntax and JSON grammars only. Typed constraint stays an experiment.
- *Where:* Phase 6.

**M12. A `decimal` type. New.** C#'s `decimal`, with the `m` suffix, for money and prices.

- *Why:* "rules written once" (pricing) and the payments work are on the roadmap, and floats for money is a classic bug that models repeat. C# users expect the type. *(Judgement.)*
- *Where:* Phase 4's stdlib list.

**M13. JSON decoding with path-precise errors, for all I/O. Make explicit** (`response.Json<User>()` appears in chapter 4 but has no rules).

- *What:* `Json.Decode<T>` uses the same derivation as `Schema` and returns `Err` with a path such as `$.items[3].price: expected number`. The same goes for webhooks and config.
- *Why:* Zod and Effect Schema are what TypeScript teams install first, and Cairn gets this from types it already has.
- *Where:* Phase 4 M6.

**M14. A debugger, including time travel. New** (unparks 0033's "trace viewer").

- *What:* a Debug Adapter Protocol server for breakpoints through `cairn.lines`. `cairn replay --debug` adds stepping backwards across capability calls, since a replay is exact.
- *Why:* no phase plans a debugger at all, which is a DX gap against every competitor. Time travel is the version only exact replay makes cheap.
- *Where:* Phase 7. Plain DAP could come sooner.

**M15. A translated, test-checked corpus. Change** (prepares the tuned model planned after v0.1).

- *What:* begin now: models translate TypeScript and C# tasks into Cairn, and the existing benchmark harness keeps only the translations that pass hidden tests. The same pipeline becomes `cairn port` for people moving code over.
- *Evidence:* MultiPL-T doubled performance on Racket and OCaml, and self-generated data fails for low-resource languages ([survey](https://arxiv.org/html/2410.03981v3)).
- *Where:* starts in Phase 4, alongside the leaderboard.

**M16. Cairn records as real JavaScript objects. New.**

- *What:* use the WebAssembly custom-descriptors proposal to give Wasm GC structs JavaScript prototypes, so TypeScript calls `order.Total` with no copying. Fall back to accessor functions where browsers lack it.
- *Evidence:* phase 3, with Chromium and Edge origin trials running ([proposal](https://github.com/WebAssembly/custom-descriptors)).
- *Where:* design in Phase 4 M7, adopt once it ships.

## Large (a phase or more)

**L1. `Untrusted<T>`: provenance in the type system. Change** (upgrades 0033's run-time "untrusted content" rule into a compile-time rule).

- *What:* values from `Net`, `Fs`, tool results and model replies arrive as `Untrusted<T>`. They can be shown, stored or passed to a model. Passing one to a sink that needs trust (a `[Tool]` that writes, `Db.Write`, a `Net` URL, `Manager.Approve`) needs an explicit `Vet(…)` or a person's approval.

```cairn
let page = await Http.Get(url)?;            // Untrusted<string>
await Email.Send(to: page.Body, …);         // error C0xxx: untrusted value reaches `to`
```

- *Why:* `Secret<T>` stops data flowing out; this is its dual and stops data flowing in.
- *Evidence:* CaMeL attaches capability tags to values and checks policies before each tool call. It solved 67% of AgentDojo tasks with provable security, but needed its own interpreter for restricted Python ([arXiv 2503.18813](https://arxiv.org/abs/2503.18813)).
- *Why only Cairn:* Cairn can do this in the compiler. It is the strongest version of "your product can safely run".
- *Where:* Phase 6, after `Secret<T>`.

**L2. Code mode as Phase 6's demonstration. Change** (moves it from after Phase 7, conditional, to Phase 6).

- *Evidence:* Cloudflare reports 99.9% fewer input tokens when models write code against typed tools, rather than calling tools one at a time ([blog](https://blog.cloudflare.com/code-mode-mcp/)). It is marked experimental, runs in V8 isolates, and their errors surface as exceptions.
- *Why Cairn:* Cairn can type-check before running, narrow grants, apply a step budget (M6) and replay. The 3 MB compiler already runs in the browser.
- *Depends on:* Phase 5 grants and the Phase 6 MCP-to-typed-tools import.

**L3. Durable runs. Change** (makes a product of Phase 7's "resume from a trace").

- *What:* `[Durable]` agent runs save their trace at every capability call and resume after a crash, after a deploy, or after waiting days for `Manager.Approve`.
- *Evidence:* Temporal raised money at a $5B valuation and now integrates with most agent frameworks ([docs](https://docs.temporal.io/ai)).
- *Why Cairn:* Temporal's workflow code has to stay deterministic. Cairn's purity rule enforces that at compile time: a pure function can't read the clock.
- *Where:* after Phase 7, in the framework (0044).

**L4. Component Model and WASI 0.3 output, with capabilities as WIT imports. New.**

- *What:* `cairn build --component` exports the public interface as WIT, and each `uses` becomes a WASI import (`wasi:http` for `Net`). Any component host can then read what a module can reach.
- *Evidence:* WASI 0.3 shipped in June 2026, and Wasmtime 46 runs it by default ([wasi.dev](https://wasi.dev/releases/wasi-p3)). MoonBit, the closest competitor, has first-class component support ([Bytecode Alliance](https://component-model.bytecodealliance.org/language-support/moonbit.html)).
- *Risk:* GC types in components are unsettled.
- *Where:* decide in Phase 4's hosts design, where Wasmtime is already an open question. Build in Phase 8 or after v0.1.

## Top 10, ranked

1. **L1 `Untrusted<T>`.** It answers the agent-security problem everyone has, and only a compiler can enforce it.
2. **M1 schema lowering.** The current spec would fail against both major providers, and the fix is cheap.
3. **M2 operation capabilities.** This is what "cannot delete production" looks like in the language.
4. **M4 structured concurrency.** It is now or never: Phase 4 M5 sets async in place.
5. **M5 deterministic simulation.** A headline feature that Cairn gets from how it is built.
6. **L2 code mode in Phase 6.** The market is already moving there, with weaker sandboxes.
7. **M7 OpenTelemetry from capabilities.** It moves the enterprise score with no user code.
8. **M9 PR review summary.** It makes agent output cheap to review.
9. **S8 strict profile** (with S1 and S2). Cheap, and aimed at what agents actually do.
10. **L3 durable runs.** Temporal's market, with determinism checked by the compiler.

## What Cairn should deliberately not do

1. **No `any` or `dynamic` type, and no friendlier `JsValue`.** Agents reach for escape hatches far more than people do (arXiv 2602.17955). Keep `Ffi` loud and S8 strict.
2. **No user-level effect handlers or Effect-style layers.** M3's fakes stay limited to tests. Effect-TS's own guides call its learning curve the main cost, and 0033 already rejects a general effect system.
3. **Don't promise type-constrained generation.** The evidence is mixed (2504.09246 against 2606.21619), so export grammars and measure before claiming anything.
4. **No codebase without text files, as Unison has.** Take its content hashing (M8) but keep text files, which git, the editors and model training all depend on.
5. **Don't depend on JSPI or shared-everything threads without fallbacks.** Firefox has JSPI only in Nightly and Safari only in beta; shared GC threads are still early in standardisation ([proposals list](https://github.com/WebAssembly/proposals)). Keep the state-machine fallback and copy-only workers.

The repository was not modified.
