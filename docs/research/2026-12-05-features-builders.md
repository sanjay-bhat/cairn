# Feature research A: the people and agents who build with Cairn

- Date: 2026-12-05
- By: an independent research agent, one of two asked the same question separately (the other is [features-languages](2026-12-05-features-languages.md))
- Asked: what would make Cairn the language a team building AI software, and the coding agents writing it for them, would choose and stay with?
- Status of each proposal: [README.md](README.md)

This is the agent's report as it was handed back, unedited. It is a model's output: its sources were found by the agent and have not yet been checked by anyone else, and "judgement" marks what the agent said was its own reasoning. Validating each proposal is Phase 4's work before it closes ([README.md](README.md)).

---

## Cairn feature proposals: what would make AI teams and their coding agents pick Cairn and stay

I read AGENTS.md, the roadmap (every phase card and "What changed"), the decisions index, 0016, 0033 and 0044 in full, spec chapters 03, 04 and 05, the spec README and docs/phase-4.md. I changed nothing in the repository. Ideas the project already plans are left out unless I propose changing them. Those include budgets, replay, fault injection, resuming from a trace, Manager, the untrusted-content rule, code mode, `embed`, expect tests, contracts, MCP in both directions, vectors, `cairn init --agent`, the scripting layer and per-dependency grants.

### Evidence (cited by number below)

- E1. [LangChain State of Agent Engineering](https://langchain.com/state-of-agent-engineering): quality is the top barrier to production for a third of 1,300+ respondents, and latency is second. Vendor survey.
- E2. [Measuring Agents in Production](https://arxiv.org/abs/2512.04123): 74% of teams rely mainly on people to evaluate, 68% of agents run 10 steps or fewer before a person steps in, 70% prompt off-the-shelf models, and reliability is the top challenge.
- E3. [Alibaba 2026 agent developer survey](https://www.alibabacloud.com/blog/2026-agent-developer-survey-report-%7C-alibaba-cloud-ai-agent-handbook_603830): 60% name state and context degrading between agents as the top pain, followed by deadlocks and runaway cost. Vendor survey.
- E4. [CaMeL](https://arxiv.org/abs/2503.18813): tags each value with where it came from and checks policies at each tool call. It blocks nearly all prompt injections in AgentDojo.
- E5. [The lethal trifecta](https://simonwillison.net/2025/Jun/16/the-lethal-trifecta/): private data, untrusted content and a way to send data out, together, make an agent exploitable.
- E6. [Temporal for AI](https://docs.temporal.io/ai.md) and [Pydantic AI on Temporal](https://pydantic.dev/docs/ai/integrations/durable_execution/temporal/): durable execution works by replaying a history, and workflow code must stay deterministic by hand, with versioning and patching when it changes.
- E7. [OpenTelemetry GenAI agent spans](https://opentelemetry.io/docs/specs/semconv/gen-ai/gen-ai-agent-spans/): the agreed format for tracing model and agent calls. Still marked "development".
- E8. [Prompt caching study](https://arxiv.org/html/2601.06007v2) (41–80% savings) and [LangChain on caching](https://www.langchain.com/blog/deep-agents-prompt-caching): any change in the fixed opening of a prompt breaks the cache.
- E9. [BAML](https://docs.boundaryml.com/guide/baml-basics/prompting-with-baml.md) (prompts as typed functions, typed partial streams) and [zod-stream](https://socket.dev/npm/package/zod-stream).
- E10. [AgentAssay](https://arxiv.org/pdf/2603.02601) (sequential tests for agents; flaky tests are 2–16% of failures) and [t-tests for AI systems](https://blog.scottlogic.com/2023/11/16/using-the-t-test-for-effective-testing-of-nondeterministic-AI-systems.html).
- E11. [Weaknesses in MCP tool descriptions](https://arxiv.org/html/2602.18914v1): 97.1% of 856 tools have at least one, and they shift which tool a model picks by up to +11.6%. Also [tool choice depends on wording](https://arxiv.org/html/2505.18135v2): rewording a description alone brought over 10× more use.
- E12. [CSA on MCP tool poisoning and rug pulls](https://labs.cloudsecurityalliance.org/research-rb/csa-whitepaper-mcp-security-tool-poisoning-20260506-csa-styl/): tools change after approval. Hashing the whole definition is the usual defence.
- E13. [AWS agentic guidance on idempotency](https://docs.aws.amazon.com/wellarchitected/latest/agentic-ai-lens/agentrel06-bp04.html) and [CrewAI retries firing tools twice](https://community.crewai.com/t/at-least-once-tool-calls-retries-can-double-fire-your-side-effecting-tools-in-a-crew/7697).
- E14. [Governing updates in the LLM supply chain](https://arxiv.org/pdf/2604.27789): providers change models silently and behaviour drifts.
- E15. [LangGraph interrupts](https://docs.langchain.com/oss/python/langgraph/interrupts): pausing for approval needs a checkpointer.
- E16. [Pydantic AI](https://ai.pydantic.dev/agents): typed dependencies passed to tools, which tests and evals can swap.
- E17. [MAST](https://arxiv.org/abs/2503.13657): 14 ways multi-agent systems fail. The categories include unclear specifications and agents that don't line up with each other.
- E18. [Anthropic on context engineering](https://anthropic.com/engineering/effective-context-engineering-for-ai-agents): context is a budget, managed by compaction and sub-agents.
- E19. [LangSmith gateway fallbacks](https://docs.langchain.com/langsmith/llm-gateway-fallbacks): fallback chains on 429 and 5xx errors. Vendor docs.
- E20. [Markdown exfiltration](https://simonwillison.net/tags/markdown-exfiltration): model output renders an image whose URL leaks data.
- E21. [GitChameleon 2.0](https://aclanthology.org/2026.acl-long.2170.pdf) and [Context7](https://context7.com/guides/why-ai-coding-agents-use-outdated-apis): coding agents write against out-of-date APIs.

"Judgement" marks a reason that is my own reasoning, not evidence.

(The report cites an "E22" under M9 that its list doesn't define.)

## Small (days)

**S1. Lint for `[Tool]` descriptions.** Warn when a `[Tool]` or its parameters have no doc comment, the description is empty or vague, or two tools in one `tools:` list read alike.

- Why Cairn: the description comes from doc comments the compiler already reads, so the fix lands where the code is.
- Evidence: E11.
- Where: Phase 6, with `[Tool]`. New.

**S2. `cairn check --emit tools` and a `surface` tool in `cairn mcp`.** Prints exactly what each model call will see: every `[Tool]`'s name, description and JSON Schema, each `Ask<T>` schema, and a rough token count.

- Why Cairn: the schemas are made by the compiler, not by a runtime library, so the printout is exact. It is the AI counterpart of decision 0040's interface.
- Evidence: judgement, plus E11 (wording changes behaviour, so reviewers should see the wording).
- Where: Phase 6. New.

**S3. Recordings that know when they are stale.** Each recorded call stores hashes of its prompt (the `embed` hash), schema, tool definitions and model. If any changed, `cairn test` says "recording stale: prompt changed in prompts/triage.md" instead of replaying an answer to a question nobody asks any more.

- Why Cairn: the compiler has every one of those hashes. TypeScript recording libraries match on raw request bodies or don't check at all.
- Evidence: judgement. Without this, replay tests pass on outdated behaviour.
- Where: Phase 5 (trace format) and Phase 7 (`[Replay]`). Change to planned replay.

**S4. Pinned models.** `cairn.toml` names an alias (`fast`). A lockfile records the dated snapshot it resolved to, and every recording and eval result stores the model that actually answered. `cairn models outdated` lists aliases that have moved.

- Evidence: E14.
- Where: Phase 6. Change to the planned `[llm]` defaults.

**S5. Too many permissions, and why one is needed.** A warning when a function declares a capability nothing in its body needs, with a fix that removes it. A `reach` query (CLI and `cairn mcp`) shows the shortest chain of calls that forces a `uses`.

- Why Cairn: agents silence C0301 by spreading `uses` up to `Main`. Only a language with `uses` can push back.
- Evidence: judgement.
- Where: Phase 4 M6, beside the compile-time `uses` rule. New.

**S6. A diff of what an agent can do, on each pull request.** Extend the planned GitHub Action to post what a PR changes in: capabilities, `[Tool]` surfaces, schemas, prompt hashes and budgets.

- Why Cairn: all of it is static. A reviewer of an agent-written PR sees "this PR lets the support agent send email" in one line.
- Evidence: judgement, plus E5 (a third leg appearing is what matters).
- Where: Phase 5, growing in Phase 6. Change to the planned Phase 4 Action.

**S7. MCP tool definitions pinned by hash.** The command that turns an MCP server into typed Cairn declarations records a hash of each tool's whole definition. If the description or schema changes when the program loads, it is refused until someone approves it again.

- Evidence: E12.
- Where: Phase 6. Change to the planned "MCP servers as typed tools".

**S8. `ModelError` with every way a call stops.** Add `Truncated(int MaxTokens)` and `Filtered(string Category)`, and make the reply's stop reason an enum that `match` must cover. A truncated JSON reply is a common silent failure (judgement).

- Where: Phase 6, before `[non_exhaustive]` freezes the type. Change.

**S9. `Money` and `Tokens` types for budgets.** Costs in exact decimal with a currency, never `float`.

- Why: a budget compared in floats drifts. Decision 0033 already worries that the program's count drifts from the provider's.
- Where: Phase 5. New.

**S10. A limit on concurrent calls.** `Task.All(calls, max: 5)`, and a host-level cap per `Llm` grant. Batches of model calls hit rate limits at once.

- Evidence: E19.
- Where: Phase 4 M5 (`Task.All`) and Phase 6. New.

**S11. The `run` tool reports what was refused.** The planned M4 `run` tool returns the capability calls the snippet tried and the sandbox refused, so an agent learns what permissions code needs by trying it.

- Where: Phase 4 M4. Change to the planned tool.

**S12. Bring `cairn init --agent` forward to Phase 4 M4.** It is currently unplaced ("driven by the benchmark"). Have it generate AGENTS.md from the project's own interfaces and capabilities, not a template. Every coding agent reads that file first.

- Evidence: E21.
- Where: Phase 4 M4. Change, brought forward.

**S13. Docs that match the versions in use.** `cairn mcp docs` answers for the locked version of each git dependency and the pinned compiler, and adds "changed since edition X" notes.

- Evidence: E21.
- Where: Phase 8. Change to the planned `docs` tool.

**S14. Diagnostics for habits from AI libraries.** `JSON.parse` or `json.loads` on model text, `try` around a model call, a hand-built schema string: each gets a fix pointing to `Llm.Ask<T>`.

- Where: Phase 6. An extension of the planned "habits from other languages" diagnostics.

**S15. Settle how `opaque` types take part in schemas.** An opaque type is schema-able only through its own `static Result<T, string> Parse(...)`. Its schema is the underlying type plus `[Pattern]`, and model output goes through `Parse`.

- Why Cairn: a checked value stays checked even when a model produced it.
- Where: Phase 6. Settles an open question from decision 0040.

**S16. A scripted model for unit tests.** `Llm.Scripted(req => match ...)`, written in Cairn, tests an agent's control flow with no recording and no key.

- Evidence: E16 (Pydantic AI's test models).
- Where: Phase 6. New.

**S17. Embeddings typed by their model.** `Embedding<"openai/text-3-small">`, so comparing a query embedding with an index made by another model is a compile error.

- Why Cairn: generics instantiated per type (decision 0004) make this free.
- Evidence: judgement.
- Where: Phase 6, with vectors. Change.

**S18. Any trace can become an eval case.** Generalise the planned Manager tickets: `cairn eval add --from run.trace`.

- Where: Phase 7. Change.

## Medium (a milestone)

**M1. Typed context for tools.** A `Ctx<T>` parameter is left out of the tool's schema and supplied by the agent. The checker makes every tool in one agent agree on `T`.

```cairn
[Tool] async Result<Order, NotFound> GetOrder(Ctx<Shop> ctx, string id) uses Db.Read { ... }
let agent = Agent(tools: [GetOrder], context: shop);
```

- Why Cairn: only the entry file runs code (decision 0039), so tools have no globals to reach for. They need this, and decision 0044's "no hidden global state" asks for it.
- Evidence: E16.
- Where: Phase 6. New.

**M2. Streaming typed partial output.** `Llm.Stream<T>` yields `Partial<T>`, a type the compiler generates in which every field is optional, plus `Done`.

```cairn
await foreach (p in Llm.Stream<Review>(prompt)) { if (p.Summary is Some(s)) view.Show(s); }
```

- Why Cairn: the compiler writes the partial type and `match` forces the incomplete case to be handled. In the browser the same type reaches the user interface.
- Evidence: E9.
- Where: Phase 6. Change: the planned `Stream` returns only strings.

**M3. Prompts as checked templates.** `prompt Triage(string text, Product p) = embed("prompts/triage.md");`. A `{name}` in the file that is not a parameter, or a parameter the file never uses, is a compile error.

- Evidence: E9.
- Where: Phase 6. Change to the planned `embed`.

**M4. Cache-aware prompts from what the compiler knows is fixed.** The compiler knows which parts of a prompt are constants (`embed`, `let` constants, tool schemas) and which are computed when the program runs. The adapter orders the fixed parts first and places cache markers itself. A warning flags a timestamp or ID interpolated ahead of fixed text.

- Why Cairn: TypeScript can't tell a constant string from a computed one. Cairn's constants (Phase 4 M1) and purity can.
- Evidence: E8.
- Where: Phase 6. New.

**M5. A token budget for context, and compaction.** `Chat` counts tokens for its model. `chat.Compact(keep: 20_000)` summarises through a typed `Llm.Ask<Summary>`, and large tool results are cut or stored by priority. Agents in a host can be handed a context budget the way they get a money budget.

- Evidence: E18, E3.
- Where: Phase 6. New.

**M6. Fallback chains and retries in the host.** `fast = ["anthropic/…", "openai-compatible/local"]`, with backoff that honours `Retry-After` and never retries a tool that writes. The host already holds the keys, so it is the gateway. The reply and the recording say which model answered.

- Evidence: E19.
- Where: Phase 6. Change, extending the planned adapters.

**M7. Record invariants as output checks.** A record's `requires` clause is checked when model output is parsed. A violation goes back to the model as the retry message, the same way a schema error does.

- Why Cairn: a rule written once checks people's code and the model's output alike.
- Evidence: E16 (output validators).
- Where: brings part of Phase 7's contracts forward to Phase 6. Change.

**M8. Export traces to OpenTelemetry.** The Phase 5 layer that sees every capability call also emits OTel GenAI spans: model, tokens, cost, each tool call and its grant, with `Secret` already redacted.

- Why Cairn: tracing comes from the host, with no code to add. Every tracing product reads OTel, so Cairn needs no viewer of its own.
- Evidence: E7, E2.
- Where: Phase 5 (layer) and Phase 6 (attributes). New. The parked "trace viewer" becomes this plus M9.

**M9. A `trace` tool in `cairn mcp`.** A coding agent asks a recorded run questions instead of reading megabytes of JSON lines: "the 4th tool call", "where did it first differ from run B", "what did the model see before step 7".

- Evidence: E22 (orchestration and long runs are the hardest problems to debug).
- Where: Phase 7. Takes the parked trace viewer and makes it something an agent can use.

**M10. Statistical tests and evals.** `[Runs(20)] [Pass(rate: 0.9, confidence: 0.95)]`, with a sequential test that stops early, and baselines stored beside recordings so "worse than last time" is a significance test, not a single threshold.

- Evidence: E10, E1.
- Where: Phase 7. Takes "eval statistics and baselines" off the parked list.

**M11. Shadow replay: everything recorded except `Llm`.** `cairn replay prod.trace --live Llm --model new-model`. Every other capability answers from the recording, so a new model or prompt runs against real production inputs with no side effects, and the outputs are compared.

- Why Cairn: only a language where every effect goes through a capability can replay "all but one".
- Evidence: E14.
- Where: Phase 7. New. This is my favourite medium item.

**M12. Idempotency keys for tools that write.** The runtime derives a key from the run ID and the call's position in the run, passes it to the client (Stripe accepts one), and stores it in the trace. When a run resumes from its trace, a write that was recorded but never acknowledged is not sent again.

```cairn
[Tool(Writes)] async Result<Refund, PayError> Refund(Ctx<Pay> ctx, string orderId) uses Net
```

- Evidence: E13.
- Where: designed in the Phase 5 trace format, used by Phase 7's resume. Change to planned resume, which today doesn't say what happens to writes.

**M13. Tool effect levels worked out from `uses`.** Read, write or irreversible, taken from `Db.Read` against `Db.Write` and from operation-scoped grants. They feed the planned approval rule, so "a tool that can write" is known to the compiler, not tagged by hand, and the approval list is printed in the interface.

- Where: Phase 6. Change: makes the untrusted-content rule exact.

**M14. Quarantined extraction.** `Llm.Extract<T>` runs with no tools, and `T` must be inert: enums, numbers, bools, and strings limited by `[Pattern]` or `[MaxLength]`. A free-text field is a compile error, so text that went through it can't carry instructions to the next step.

```cairn
record Ask(Intent Intent, [Pattern("A-\\d+")] string OrderId);
let a = await Llm.Extract<Ask>(email.Body)?;   // a free `string Note` would not compile
```

- Why Cairn: CaMeL's quarantined model, enforced by the type checker.
- Evidence: E4, E5.
- Where: Phase 6. New.

**M15. Model text is not markup.** Model output is a `ModelText` that the `Dom` bindings render as text. Rendering it as Markdown or HTML strips links and images to hosts outside the `Net` grant.

- Evidence: E20.
- Where: Phase 6, then Phase 10. New.

**M16. Typed agents and hand-offs with narrower grants.** `Agent<TIn, TOut>` is a value with a signature. Handing work to a sub-agent is a typed call, and the sub-agent's grant and budget must be a subset of the parent's, which the compiler checks where it can.

- Evidence: E17, E3.
- Where: Phase 6. Change: it extends the planned "narrower grant to code it calls".

**M17. Images, audio and PDFs in prompts.** `Image`, `Audio` and `Pdf` content parts built on `Bytes`. Pulling data out of documents is a core AI job (judgement).

- Where: Phase 6. Takes multimodal prompts off the parked list.

**M18. A queue for people to label traces.** `cairn label` shows outputs from recorded runs in a small local page. A person's verdicts become an eval dataset with types.

- Evidence: E2 (74% of teams rely on people).
- Where: Phase 7. New.

**M19. Batched model calls for evals.** `cairn eval --live --batch` uses providers' cheaper batch interfaces. The saving is the providers' stated pricing.

- Where: Phase 7. New.

## Large (a phase or more)

**L1. Durable runs.** A `[Durable]` async function writes every capability call to a store the host provides. After a crash, a deploy or a wait of several days for approval, it resumes by replay.

```cairn
[Durable]
async Result<Refund, AgentError> HandleClaim(Claim c) uses Llm, Net, Manager {
    let plan = await Llm.Ask<Plan>(...)?;                // journaled
    if (await Manager.Approve(plan) is Denied(r)) { return Err(AgentError.Denied(r)); }  // may wait days
    return await Payments.Refund(plan.OrderId)?;         // key from M12
}
```

- Why Cairn: Temporal makes developers keep workflow code deterministic by hand. In Cairn the compiler guarantees it, because code without `uses` is pure. The trace stores a hash of each function's code, so resuming on changed code is a clear error with a diff, not silent corruption.
- Evidence: E6, E15, E2.
- Where: brings Phase 7's "resume from trace" forward into a production feature during Phase 7. Storage bindings come after Phase 8. Change.

**L2. Provenance labels (information flow).** The host tags each value that came from `Net`, `Fs`, `Llm` or a tool result with where it came from, and the tag follows the value through string building. A grant's policy (for example, "the `to:` of `SendEmail` may not come from fetched content") is checked at the tool call. Static checks only where cheap (M14). This replaces the planned blunt rule, "after fetched content, any tool that writes needs approval", which leads people to approve without reading.

- Evidence: E4, E5. Decision 0033 itself says a permission doesn't stop misuse of what was rightly granted.
- Where: designed in Phase 5 with the capability layer, built in Phase 6 or 7. Change.

**L3. An agent's bill of materials.** `cairn audit --agent` lists, for each exported agent: its tools, capabilities, budgets, which model providers each piece of data reaches, and its prompt hashes. Security and compliance teams get a review document taken from the code.

- Evidence: judgement. Enterprise buyers ask this, and it raises the readiness score's governance part.
- Where: Phase 8. New.

**L4. Grants per call and per tenant.** The host gives each request its own grant and budget, for example per customer, which is cheap because a Wasm instance is cheap. One AI service then holds a separate budget per customer and can't touch another customer's rows.

- Evidence: judgement. Decision 0044 leaves "grants for each export" open.
- Where: designed with Phase 5's grants, used by the framework. Change: settles 0044's open point.

## Top 10, ranked

1. **L1 Durable runs.** The strongest use of replay plus purity; competitors need a separate product and manual discipline.
2. **M11 Shadow replay with one live capability.** Moving to a new model or prompt becomes safe, a problem every team has (E14). It is unique to Cairn and cheap once replay exists.
3. **L2 + M14 Provenance labels and quarantined extraction.** Turns "can safely run" from a sandbox claim into a defence against prompt injection (E4).
4. **S3 Stale recordings.** Without it, replay tests mislead. A few days of work.
5. **M12 Idempotency keys.** A double charge is the costliest bug an agent makes (E13), and resume makes it more likely unless designed in now.
6. **S6 Capability diff on PRs.** Makes reviewing agent-written code fast, which is where teams decide whether to trust it.
7. **M1 Typed tool context.** Needed anyway, given there are no globals.
8. **M8 OpenTelemetry export.** No team adopts a language that is invisible to its tracing tools.
9. **M4 Cache-aware prompts.** A 41–80% cost cut (E8), using static analysis only Cairn has.
10. **M10 Statistical evals.** Quality is the top blocker (E1), and pass/fail on one sample is noise.

## What Cairn should deliberately not do

1. **No graph language for agents** (nodes and edges in the style of LangGraph). Most production agents are short and simple (E2). Plain `async` functions plus durable replay cover it, and a graph language is a second way to write control flow, which decision 0001 rules out.
2. **No provider-specific features in the syntax.** No cache-control markup or provider-specific response formats in the language; adapters translate. Providers change too fast (the roadmap's own risk table).
3. **No static taint on every string** (`Tainted<string>` everywhere). The ergonomic cost would drive agents and people to unwrap everything. Use labels in the host (L2) and static checks only where they are cheap (M14).
4. **No hosted services of its own** (model gateway, trace store, eval dashboard). Emit OTel and standard files and let existing products read them. Running services competes with users' vendors and adds a supply-chain target.
5. **No chasing every agent protocol in the language.** MCP is built in; other protocols for agents talking to agents can be packages. And no RAG or memory framework in the standard library: vectors stay in `Db`, and patterns belong in the framework (decision 0044's rule: only what two frameworks would both need).
