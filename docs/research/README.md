# Research

Research done for Cairn by independent agents, kept as it was handed back, with what became of each thing it proposed.

| Report | Asked |
|---|---|
| [Feature research A: builders](2026-12-05-features-builders.md) | What would make Cairn the language a team building AI software, and the coding agents writing it, would choose and stay with? |
| [Feature research B: languages](2026-12-05-features-languages.md) | What do comparable languages have that Cairn lacks, what do they get wrong, and what can only Cairn do? |
| [Research C: C++](2026-12-07-cpp.md) | What qualities of C++ can Cairn adopt? (asked 7 December 2026; [decision 0066](../decisions/0066-ideas-from-cpp.md) adopted all twelve proposals) |
| [Research D: PHP and Laravel](2026-12-07-php-laravel.md) | What qualities of PHP and Laravel can Cairn adopt? (asked 7 December 2026; [decision 0067](../decisions/0067-ideas-from-php-and-laravel.md) adopted all fourteen proposals) |
| [Research E: JavaScript and npm](2026-12-07-javascript-npm.md) | What should Cairn learn from the vulnerabilities of JavaScript, Node and npm, at its JavaScript boundary above all? (asked 7 December 2026; [decision 0068](../decisions/0068-lessons-from-javascript-and-python-security.md) adopted all fifteen proposals) |
| [Research F: Python and AI agents](2026-12-07-python-ai.md) | What should Cairn learn from the vulnerabilities of Python, PyPI and the AI-agent frameworks? (asked 7 December 2026; [decision 0068](../decisions/0068-lessons-from-javascript-and-python-security.md) adopted all sixteen proposals) |

Both were asked on 5 December 2026, separately, and neither saw the other's work. [Decision 0045](../decisions/0045-ten-features-from-two-researches.md) adopted ten features from them.

## The rule

**Every proposal in these reports is validated before Phase 4 ends** (the maintainer's instruction, 5 December 2026). A report is a model's output: its sources were found by the agent that wrote it, and nothing in it is true for Cairn until it has been checked.

Validating a proposal means, and its row then says:

1. **Its sources are opened and read.** Each link exists and says what the report claims of it. A claim with no source is marked as judgement.
2. **It is weighed against the line** (decision 0032) and against the decisions it touches, and its cost is estimated.
3. **It gets a verdict**, written in a decision record or in a phase's notes and linked from its row: *adopted* (with its phase), *declined* (with the reason), or *deferred* (to a named phase's design round, with what would decide it).

`To validate` is not a verdict. `scripts/check-audits.py` fails when Phase 4 is marked done and any row below still says it. The ten adopted in decision 0045 were chosen on the reports' own evidence, so their sources are checked too: that is part of the same work, and decision 0045's record is amended by a later one if a source doesn't hold.

Open now: 25 of 46 from report A, 4 of 37 from report B, 1 of 15 from report C, 0 of 14 from report D, 0 of 15 from report E, 0 of 16 from report F.

## Report A: builders

| Id | Proposal | Validate by | Status |
|---|---|---|---|
| A-S1 | A lint for `[Tool]` descriptions | Phase 4 | To validate |
| A-S2 | `cairn check --emit tools`, and a `surface` tool | Phase 4 | To validate |
| A-S3 | Recordings that know when they are stale | Phase 4 | To validate |
| A-S4 | Pinned models, in a lockfile | Phase 4 | To validate |
| A-S5 | A warning for a capability nothing needs, and a `reach` query | Phase 4 | Query adopted and built in M4 (`cairn why`, `--emit reach`); the warning deferred to M6 ([0057](../decisions/0057-research-batch-two.md)) |
| A-S6 | A diff of what an agent can do, on each pull request | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 8 |
| A-S7 | MCP tool definitions pinned by hash | Phase 4 | To validate |
| A-S8 | `ModelError` with `Truncated` and `Filtered` | Phase 4 | To validate |
| A-S9 | `Money` and `Tokens` types for budgets | Phase 4 | To validate |
| A-S10 | A limit on concurrent calls | Phase 4 | Adopted for M5: `Task.All(calls, max:)`; the source covers fallbacks, not concurrency ([0057](../decisions/0057-research-batch-two.md)) |
| A-S11 | The `run` tool reports what was refused | Phase 4 | Adopted, built in M4: capabilities refused before a snippet runs ([0057](../decisions/0057-research-batch-two.md)) |
| A-S12 | `cairn init --agent` brought forward to M4 | Phase 4 | Adopted for M7; the evidence is about outdated APIs ([0057](../decisions/0057-research-batch-two.md)) |
| A-S13 | Docs that match the versions in use | Phase 4 | Deferred to Phase 8, with locked versions ([0057](../decisions/0057-research-batch-two.md)) |
| A-S14 | Diagnostics for habits from AI libraries | Phase 4 | To validate |
| A-S15 | Opaque types in schemas, through their own `Parse` | Phase 4 | To validate |
| A-S16 | A scripted model for unit tests | Phase 4 | To validate |
| A-S17 | Embeddings typed by their model | Phase 4 | To validate |
| A-S18 | Any trace can become an eval case | Phase 4 | To validate |
| A-M1 | Typed context for tools (`Ctx<T>`) | Phase 4 | To validate |
| A-M2 | Streaming typed partial output | Phase 4 | To validate |
| A-M3 | Prompts as checked templates | Phase 4 | To validate |
| A-M4 | Cache-aware prompts | Phase 4 | Adopted for Phase 6: markers placed by the adapter, a warning when a run-time value breaks the cache ([0054](../decisions/0054-context-is-a-budget.md)) |
| A-M5 | A token budget for context, and compaction | Phase 4 | Adopted for Phase 6: old tool results cleared, then a typed error; compaction only when asked; results cut by type ([0054](../decisions/0054-context-is-a-budget.md)) |
| A-M6 | Fallback chains and retries in the host | Phase 4 | To validate |
| A-M7 | Record invariants as output checks | Phase 4 | To validate |
| A-M8 | Traces exported to OpenTelemetry | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 7 |
| A-M9 | A `trace` tool in `cairn mcp` | Phase 4 | To validate |
| A-M10 | Statistical tests and evals | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 10 |
| A-M11 | Shadow replay | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 5 |
| A-M12 | Idempotency keys for tools that write | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 9 |
| A-M13 | Tool effect levels worked out from `uses` | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 6 |
| A-M14 | Quarantined extraction (`Llm.Extract<T>`) | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 2 |
| A-M15 | Model text is not markup | Phase 4 | To validate |
| A-M16 | Typed agents and hand-offs with narrower grants | Phase 4 | To validate |
| A-M17 | Images, audio and PDFs in prompts | Phase 4 | To validate |
| A-M18 | A queue for people to label traces | Phase 4 | To validate |
| A-M19 | Batched model calls for evals | Phase 4 | To validate |
| A-L1 | Durable runs | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 1 |
| A-L2 | Provenance labels kept by the host | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 2 |
| A-L3 | An agent's bill of materials | Phase 4 | To validate |
| A-L4 | Grants for each call and each tenant | Phase 4 | To validate |
| A-N1 | Not: a graph language for agents | Done | Adopted as a rule: [0045](../decisions/0045-ten-features-from-two-researches.md) |
| A-N2 | Not: a provider's features in the syntax | Done | Adopted as a rule: [0045](../decisions/0045-ten-features-from-two-researches.md) |
| A-N3 | Not: static taint on every string | Done | Adopted as a rule: [0045](../decisions/0045-ten-features-from-two-researches.md), item 2 |
| A-N4 | Not: hosted services of Cairn's own | Done | Adopted as a rule: [0045](../decisions/0045-ten-features-from-two-researches.md) |
| A-N5 | Not: every agent protocol in the language, nor a retrieval or memory framework in the library | Phase 4 | Adopted as a rule ([0057](../decisions/0057-research-batch-two.md)) |

## Report B: languages

| Id | Proposal | Validate by | Status |
|---|---|---|---|
| B-S1 | Power asserts | Phase 4 | Adopted for M4 ([0052](../decisions/0052-research-batch-one.md)) |
| B-S2 | `dbg(expr)`, which `publish` refuses | Phase 4 | Adopted for Phase 8 ([0052](../decisions/0052-research-batch-one.md)); the source says Gleam warns, not refuses |
| B-S3 | `is not` binding after an early exit | Phase 4 | Adopted and built in M4 as `let ... else`, chosen over `is not` ([0056](../decisions/0056-let-else-and-list-patterns.md)) |
| B-S4 | List patterns | Phase 4 | Adopted and built in M4; `..` binds nothing ([0056](../decisions/0056-let-else-and-list-patterns.md)) |
| B-S5 | Other languages' library names as certain fixes | Phase 4 | Adopted in part, built in M3 ([0052](../decisions/0052-research-batch-one.md)); the papers' figures weren't confirmed |
| B-S6 | Holes that respect `uses` | Phase 4 | Deferred to M6, with the `uses` rule ([0057](../decisions/0057-research-batch-two.md)) |
| B-S7 | `cairn why Net` | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 8 |
| B-S8 | A strict lint profile for production code | Phase 4 | Adopted for Phase 8 ([0057](../decisions/0057-research-batch-two.md)) |
| B-S9 | Prompt templates with checked placeholders | Phase 4 | To validate |
| B-S10 | `llms.txt` and the primer published in Phase 4 | Phase 4 | Adopted for Phase 4: the primer and `llms.txt` on the site ([0057](../decisions/0057-research-batch-two.md)) |
| B-S11 | No code runs at install or build | Done | Adopted as a rule: [0045](../decisions/0045-ten-features-from-two-researches.md) |
| B-S12 | Error bars on evals | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 10 |
| B-M1 | Schemas lowered for each provider | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 3 |
| B-M2 | Capabilities that libraries declare | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 6 |
| B-M3 | Capability fakes written in Cairn, for tests only | Phase 4 | Adopted for Phase 5, tests only; the evidence is one blog post ([0057](../decisions/0057-research-batch-two.md)) |
| B-M4 | Structured concurrency | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 4 |
| B-M5 | Deterministic simulation testing | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 10 |
| B-M6 | A step budget, counted deterministically | Phase 4 | Adopted for Phase 5 ([0057](../decisions/0057-research-batch-two.md)) |
| B-M7 | OpenTelemetry from the capability layer | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 7 |
| B-M8 | Tests and evals cached by what they depend on | Phase 4 | Adopted for Phase 7 ([0057](../decisions/0057-research-batch-two.md)) |
| B-M9 | A review summary for agent-written pull requests | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 8 |
| B-M10 | A package search for agents, and a guard against invented packages | Phase 4 | To validate |
| B-M11 | Grammars for local models | Phase 4 | To validate |
| B-M12 | A `decimal` type | Phase 4 | Adopted: decided before the payments client ([0052](../decisions/0052-research-batch-one.md)) |
| B-M13 | JSON decoding with paths in its errors | Phase 4 | Adopted by 0049 ([0052](../decisions/0052-research-batch-one.md)) |
| B-M14 | A debugger, with stepping backwards | Phase 4 | Not adopted: stays with 0033's trace viewer, after v0.1 ([0057](../decisions/0057-research-batch-two.md)) |
| B-M15 | A translated, test-checked corpus | Phase 4 | To validate |
| B-M16 | Cairn records as real JavaScript objects | Phase 4 | Declined for v0.1 ([0052](../decisions/0052-research-batch-one.md)) |
| B-L1 | `Untrusted<T>`: provenance in the type system | Done | Decided otherwise: [0045](../decisions/0045-ten-features-from-two-researches.md), item 2 (tags kept by the host; no wrapper type) |
| B-L2 | Code mode as Phase 6's demonstration | Phase 4 | Adopted: moved into Phase 6 ([0054](../decisions/0054-context-is-a-budget.md)); the post isn't marked experimental, and its 99.9% measures tool definitions |
| B-L3 | Durable runs | Done | Adopted: [0045](../decisions/0045-ten-features-from-two-researches.md), item 1 |
| B-L4 | Component Model and WASI 0.3 output | Phase 4 | Adopted by 0046, after v0.1 ([0052](../decisions/0052-research-batch-one.md)) |
| B-N1 | Not: `any` or `dynamic`, or a friendlier `JsValue` | Done | Adopted as a rule: [0045](../decisions/0045-ten-features-from-two-researches.md) |
| B-N2 | Not: user-level effect handlers | Done | Adopted as a rule: [0045](../decisions/0045-ten-features-from-two-researches.md) |
| B-N3 | Not: a promise that type-constrained generation works | Done | Adopted as a rule: [0045](../decisions/0045-ten-features-from-two-researches.md) |
| B-N4 | Not: a codebase without text files | Phase 4 | Adopted as a rule ([0057](../decisions/0057-research-batch-two.md)) |
| B-N5 | Not: JSPI or shared threads without fallbacks | Phase 4 | Declined for JSPI, kept for threads ([0052](../decisions/0052-research-batch-one.md)) |

## Report C: C++

Items 1 to 12 are the report's ranked proposals; M2, M4 and M5 are mistakes it found in Cairn (M1 and M3 are items 1 and 9). What it declined is not listed: it stays declined.

| Id | Proposal | Validate by | Status |
|---|---|---|---|
| C-1 | Unknown attributes are an error, with the nearest name | Phase 4 | Adopted, built in Phase 4 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-2 | `Std.Time` like chrono: `Duration`, typed clocks, no bare numbers | Phase 4 | Adopted, milestone 6; designed when that piece starts ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-3 | `[MustUse]` and the library's members that change nothing | Phase 4 | Adopted, built in Phase 4 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-4 | Contracts always checked at a `[Tool]` or `public` boundary | Phase 7 | Adopted: changes the Phase 7 item ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-5 | A warning for arguments that look swapped | Phase 4 | Adopted, after counting false alarms; else Phase 8 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-6 | Quantities through an interface (`Tokens`, money) | Phase 5 | Adopted, Phase 5 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-7 | List chains built as one loop | Phase 8 | Adopted, after the server benchmark or Phase 8 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-8 | `using` and `Dispose` for any resource | Phase 5 | Adopted, Phase 5 or 6 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-9 | The order of evaluation written into the spec | Phase 4 | Adopted, written in chapter 1 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-10 | `MapErr` on `Result` | Phase 4 | Adopted, built in Phase 4 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-11 | Suppressions with a reason, listed in the pull-request report | Phase 8 | Adopted: the report in Phase 4, `[Suppress]` in Phase 8 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-12 | Constants of records, tuples and lists | Phase 8 | Adopted, Phase 8 or after v0.1 ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-M2 | Mistake: `"n = " + 5` compiles | Phase 4 | Adopted as a warning ([0066](../decisions/0066-ideas-from-cpp.md)), then as an error ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| C-M4 | Mistake: a list changed inside its own loop | Phase 4 | Adopted as a warning ([0066](../decisions/0066-ideas-from-cpp.md)) |
| C-M5 | Mistake: a returned `using` buffer comes back freed, with no warning | Phase 4 | To validate (decision 0023's open item) |

## Report D: PHP and Laravel

What it declined is not listed: it stays declined. The framework's items are marked Phase 8, the last phase before it.

| Id | Proposal | Validate by | Status |
|---|---|---|---|
| D-1 | Request handlers share nothing between requests; instances recycled or fresh | Phase 4 | Adopted, designed with `Http.Serve` in milestone 6 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-2 | An implementation keeps its interface's parameter names | Phase 4 | Adopted, built in Phase 4; publish check in Phase 8 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-3 | `+` between a string and a non-string is an error | Phase 4 | Adopted, built in Phase 4 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-4 | Capability ceilings per namespace | Phase 5 | Adopted, Phase 5 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-5 | Typed configuration checked at load | Phase 5 | Adopted, Phase 5 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-6 | A warning for a query inside a loop | Phase 5 | Adopted, Phase 5 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-7 | "Who may call": deny by default, a named marker, opaque proof of identity | Phase 8 | Adopted for the framework ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-8 | Warning baselines | Phase 8 | Adopted, Phase 8 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-9 | Agent guidelines and skills shipped by packages | Phase 8 | Adopted: composing in M7, packages in Phase 8 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-10 | `cairn dev` with a module swap | Phase 8 | Adopted, M7 or Phase 8 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-11 | Upgrade guides as data | Phase 8 | Adopted, Phase 8 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-12 | Decoding goes through a type's own check | Phase 6 | Adopted, Phase 6 ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-13 | Jobs as durable functions with data-only arguments | Phase 8 | Adopted for the framework ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |
| D-14 | One shape for validation errors | Phase 8 | Adopted for the framework ([0067](../decisions/0067-ideas-from-php-and-laravel.md)) |

## Report E: JavaScript and npm

What it declined is not listed: it stays declined.

| Id | Proposal | Validate by | Status |
|---|---|---|---|
| E-1 | The loader reads only options passed to it; imports with no prototype | Phase 4 | Adopted, fixed in Phase 4 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-2 | The crossing never coerces and reads each value once; no raw exports | Phase 4 | Adopted, built with `extern` in milestone 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-3 | Own data properties only; no `__proto__` fields across | Phase 4 | Adopted, milestone 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-4 | `Bytes` handed to an `extern` are copied | Phase 4 | Adopted, milestone 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-5 | An import namespace per capability; one section of each kind; a module hash | Phase 4 | Adopted, milestone 6 (the hash in 6 or 7) ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-6 | Number parsing in linear time; `[Pattern]` that can't backtrack | Phase 4 | Adopted: the parsing fixed in Phase 4, patterns in Phase 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-7 | Decoding limits with no panics; a `long` from a JSON number's digits | Phase 4 | Adopted, milestone 6 with `Std.Http` ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-8 | `[modules]` pinned, aged and checked to exist | Phase 4 | Adopted, milestones 6 and 7 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-9 | `cairn run` and `cairn test` under Node's permission model | Phase 4 | Adopted, milestone 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-10 | npm publishing hygiene; no install scripts in CI | Phase 4 | Adopted: CI fixed in Phase 4, publishing in milestone 7 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-11 | A strict Content-Security-Policy and Trusted Types test; no HTML string sink | Phase 4 | Adopted, milestone 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-12 | Built-ins captured when the loader loads; works after `lockdown()` | Phase 4 | Adopted, milestone 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-13 | Only borrowed callbacks re-enter during a synchronous `extern` call | Phase 4 | Adopted, milestone 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-14 | npm modules in compartments, optional | Phase 8 | Adopted, Phase 8 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| E-15 | The lockfile regenerated and compared; advisories filtered by reach | Phase 8 | Adopted, Phase 8 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |

## Report F: Python and AI agents

What it declined is not listed: it stays declined.

| Id | Proposal | Validate by | Status |
|---|---|---|---|
| F-1 | Traces sealed by the host; approvals never replayed into a live run | Phase 5 | Adopted, Phase 5 (format) and 7 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-2 | Model-written SQL only through `Sql.Check`; checking never runs code | Phase 6 | Adopted, Phase 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-3 | A size limit on what the compiler works out for a constant | Phase 4 | Adopted, fixed in Phase 4 (C0244) ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-4 | Each turn of a `for` loop has its own variable | Phase 4 | Adopted, built in Phase 4; changes decision 0019 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-5 | Prompt templates filled by name only, checked when compiling | Phase 6 | Adopted, Phase 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-6 | A warning for an agent with the lethal trifecta of tools | Phase 6 | Adopted, Phase 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-7 | `Net` kept from private and metadata addresses | Phase 5 | Adopted, Phase 5 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-8 | `RelPath`, and files opened beneath the host's root | Phase 5 | Adopted, Phase 5 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-9 | The host scrubs the secrets it handed out from traces and spans | Phase 5 | Adopted, Phase 5 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-10 | JavaScript modules pinned, no install scripts, shown as whole-host | Phase 4 | Adopted, milestone 6 and Phase 8 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-11 | Scoped grants per dependency in the lockfile; the compiler verified | Phase 8 | Adopted, Phase 8 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-12 | MCP tool definitions pinned by hash | Phase 6 | Adopted, Phase 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-13 | `[Pattern]` without unbounded backtracking, beside `[MaxLength]` | Phase 6 | Adopted, Phase 6 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-14 | A default worked out at each call, in the spec | Phase 4 | Adopted, written in chapter 1 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-15 | Contracts checked everywhere by default | Phase 7 | Adopted, Phase 7; widens 0066 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
| F-16 | A guard against invented packages | Phase 8 | Adopted, Phase 8 ([0068](../decisions/0068-lessons-from-javascript-and-python-security.md)) |
