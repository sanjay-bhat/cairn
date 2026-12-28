# 0045: Ten features, from two independent researches, placed on the roadmap

- Status: accepted (v0); items 1, 5 and the second half of 10 left Phase 7 with [0131](0131-phase-7-plan.md)
- Date: 2026-12-05

## Context

The maintainer asked for every feature Cairn should have, given what it alone can do, and for two independent agents to research it. One looked at the people and coding agents who build AI software; the other compared Cairn with other languages and with where WebAssembly is going. Each read the roadmap first, so what they proposed was new or a change to something planned: about seventy-five proposals after merging, nine of which both reached independently. The maintainer adopted the merged top ten. This record places them, and says what each changes in the spec now and what waits for its phase.

One choice was put to the maintainer: how values from outside are kept from reaching sensitive calls. The two researches disagreed (in the types, or tagged by the host), and the maintainer chose both, each where it is cheap.

The evidence each rests on is cited where it is used. Surveys by vendors are named as such.

## Decision

### 1. Durable runs (Phase 7; storage after Phase 8)

A function marked `[Durable]` saves its trace at every capability call and resumes by replaying it: after a crash, after a deploy, or after waiting days for `Manager.Approve`.

- **What Cairn has that others lack:** durable execution works by replaying a history, so the code between calls must do the same thing each time. Temporal's documentation makes that the developer's job, with versioning rules for changed code. In Cairn a function without `uses` is pure, so the compiler guarantees it.
- **A trace records a hash of each durable function's code.** Resuming on changed code is an error that says what changed, never a silent mismatch.
- It is Phase 7's "resuming a run from its trace" (decision 0033) made a feature of its own. Where the trace is stored is a host binding, placed after packages.

### 2. Values from outside, kept from sensitive calls (designed in Phase 5; built in Phases 6 and 7)

Chosen by the maintainer: **the host tags, and the compiler checks where it is cheap.**

- **The host tags every value** that came from `Net`, `Fs`, a tool's result or a model's reply with where it came from, and the tag follows the value through strings built from it. A grant's policy is checked at each tool call: "the `to` of `SendEmail` may not come from fetched content". This is the approach of CaMeL (arXiv 2503.18813), which needed an interpreter of its own for a restricted Python; Cairn's host already sees every capability call.
- **The compiler checks one thing statically: quarantined extraction.** `Llm.Extract<T>` runs with no tools, and `T` may hold only inert fields: enums, numbers, bools, and strings limited by `[Pattern]` or `[MaxLength]`. A free-text field is a compile error. What comes out can't carry instructions to the next step.

  ```cairn
  record Ask(Intent Intent, [Pattern("A-\\d+")] string OrderId);
  let ask = await Llm.Extract<Ask>(email.Body)?;
  ```

- **No wrapper type on every string.** `Untrusted<T>` everywhere was the alternative; its cost is that people and agents unwrap everything to get on.
- **It replaces a blunt rule.** Decision 0033 has "once fetched content has entered a conversation, a tool that can write needs approval", which asks for approval so often that it is given unread. Policies on tagged values ask only when a tagged value reaches a call that matters.

### 3. Schemas lowered for each provider (Phase 6, before the adapters)

**Chapter 5's table can't be sent as it stands, and is corrected now.** OpenAI's strict mode needs every field in `required` and refuses `anyOf` at the root; Claude's structured outputs drop numeric and length limits.

- **A schema is lowered to its provider's subset by that provider's adapter.** An optional field is required and may be null, where the provider wants that; an enum with data at the root is wrapped in an object.
- **What a provider drops, Cairn checks.** `[Range]`, `[MaxLength]` and `[Pattern]` that a provider ignores are put in the description and checked on the reply; a failure goes back to the model as the retry, like a schema error.
- **A type a provider can't take is a compile error** for the model named in `cairn.toml`, with a fix.

### 4. Structured concurrency (Phase 4 M5; decided now)

- **A task can't outlive the function that started it.** A `Task` that is neither awaited nor returned by the end of its function is a compile error.
- **Cancelling a function cancels the tasks it started.**
- **Budgets follow the same scope**: a task that could run on after its caller returned would keep spending a budget nobody is watching.
- Swift's task groups and Kotlin's `coroutineScope` are the models. It is decided before M5 builds `async` because it can't be added afterwards without breaking programs.

### 5. Shadow replay (Phase 7)

```text
cairn replay prod.trace --live Llm --model anthropic/claude-new
```

Every capability answers from the recording except the ones named, which run for real. A new model or a new prompt meets real production inputs with no side effects, and the outputs are compared with what was recorded. Only a language where every effect goes through a capability can replay "all but one".

### 6. Capabilities that libraries declare, and tools sorted by effect (Phase 5 design; Phase 6)

- **A package can declare a capability that is a narrower one of the language's**:

  ```cairn
  public capability Stripe.Refund : Net;
  async Result<Refund, StripeError> Refund(ChargeId id) uses Stripe.Refund { ... }
  ```

  A host can grant `Stripe.Read` and not `Stripe.Refund`. This is decision 0033's "a grant names operations" given a shape, and what makes "an agent that cannot delete production" true of every client, as decision 0043's `Db.Read` and `Db.Write` make it true of a database. Chapter 3 listed "user-defined capabilities" under not in v0; it moves to Phase 5's design of scoped capabilities.
- **A tool's effect is worked out from its `uses`**: it reads, it writes, or it can't be undone. Which tools need approval is then known to the compiler and printed in the interface, not tagged by hand.

### 7. OpenTelemetry from the capability layer (Phase 5 layer; Phase 6 attributes)

The layer where the host sees every capability call (decision 0033) also emits spans in OpenTelemetry's conventions for model and agent calls: the model, tokens, cost, each tool call and the grant that allowed or refused it, with `Secret` values already redacted. No code is written to get them, and every tracing product reads the format. Cairn builds no viewer of its own: the "trace viewer" parked by decision 0033 becomes this.

### 8. A summary of what a pull request changes in an agent's reach (Phase 4 M4, growing)

The GitHub Action already planned for M4 also posts what the change does to: capabilities (with the chain of calls that needs each, which `cairn why Net` prints), interfaces (decision 0040), new `Unwrap`, `[]` and `panic` sites, and holes left behind. From Phase 6 it adds tools, schemas, prompts and budgets. A reviewer of an agent's pull request reads "this lets the support agent send email" in one line. All of it is known without running anything.

### 9. Idempotency keys for writes (Phase 5 trace format; used in Phase 7)

The runtime derives a key from the run and the call's place in it, hands it to the client (payment providers accept one), and writes it in the trace. A resumed run doesn't send again a write that was recorded as sent and never acknowledged. It goes into the trace format when Phase 5 designs it, because resume (and durable runs) can't be made safe for payments afterwards.

### 10. Statistical evals, and simulation testing (Phase 7)

- **An eval or a test can be run several times and passed at a confidence**: `[Runs(20)] [Pass(rate: 0.9, confidence: 0.95)]`, stopping early when the answer is clear, with a baseline kept beside the recordings so that "worse than last time" is a test of significance. On 50 rows a score of 0.9 is uncertain by about ±0.08; a single threshold mostly measures noise. This takes "eval statistics" off decision 0033's parked list.
- **`cairn test --sim --seeds 1000`** runs a program with a virtual clock, a seeded order for when awaited tasks finish, and delays and errors put into `Net`, `Llm` and `Db`. A failing seed replays exactly. FoundationDB had to be built for this from its first day; Cairn has it because every source of difference already goes through the host. It extends Phase 7's fault-injection replay.

### What was not adopted now

Both reports are kept in full in [docs/research](../research/README.md), with a row for every proposal and what became of it. The maintainer's instruction is that each is validated before Phase 4 ends: its sources read, weighed, and given a verdict. That includes the ten adopted here, which were chosen on the reports' own evidence; if a source doesn't hold, a later record amends this one. `scripts/check-audits.py` holds the phase to it. Several are small and likely to be taken as their milestone comes: power asserts, `dbg`, a strict lint profile, list patterns, `is not` binding, `decimal`, stale recordings, pinned models, a lint for tool descriptions.

Both researches named what Cairn should refuse, and those stand as rules:

- no `any` or `dynamic`, and no friendlier escape hatch than `Ffi`;
- no general effect system, and no graph language for agents;
- no provider's features in the syntax, and no hosted services of Cairn's own;
- no retrieval or memory framework in the standard library;
- no promise that generation constrained by types works: the evidence is mixed;
- no code that runs when a package is installed or built (Phase 8; compile-time evaluation stays limited to pure functions).

## Why

- **Each of the ten uses something only Cairn has**: purity known to the compiler (durable runs, simulation), every effect through a capability (shadow replay, tagging, OpenTelemetry), and what a program can reach known without running it (the pull-request summary, tools sorted by effect).
- **Two are corrections, not additions.** The schema table would have failed against both large providers; a task that outlives its caller would have leaked budget. Both are cheap now and expensive later.
- **Nine proposals were reached twice**, by agents that didn't see each other's work. That is the nearest thing to a check that a design round has.

## Consequences

- Phases 5, 6 and 7 grow. None of the ten is built now; three change the spec today (schemas, tasks, capabilities a library declares), and two constrain designs not yet written (the trace format, and `async`).
- Decision 0033's rule about fetched content is superseded by item 2 when Phase 6 builds it, and two of its parked items (eval statistics, the trace viewer) are placed.
- Phase 5's design round has more to settle at once: scoped capabilities, declared capabilities, the trace format with keys and code hashes, and tags.

## Open

- The policy language for tagged values: how a grant says which arguments may not come from where.
- How far a tag follows a value: through a number parsed from tagged text, through a model's summary of it.
- Whether `[Durable]` is an attribute or a kind of function, and what a durable function may not do.
- How a declared capability's grant is written in a host's configuration.
- Which simulation faults are on by default.
