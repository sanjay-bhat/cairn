# 0057: Fourteen research proposals validated, seven adopted

- Status: accepted (v0); evals cached by hash were dropped by [0131](0131-phase-7-plan.md)
- Date: 2026-12-06

## Context

Decision 0045 kept both feature researches whole in `docs/research/` and owed every proposal a verdict before Phase 4 ends. Decision 0052 gave the first ten theirs. This is the second batch: the fourteen proposals that milestones 4 to 7 touch. Their sources were read on 5 and 6 December 2026, and the maintainer chose which to adopt.

## Verdicts

| Row | Proposal | What the sources say | Verdict |
|---|---|---|---|
| A-S5 | A warning for a capability nothing needs, and a `reach` query | No source; the report's judgement | **The query: adopted and built** in milestone 4, as `cairn why Net` and `cairn check --emit reach`. **The warning: deferred** to milestone 6's design, where `uses` is checked and "nothing needs it" can be known |
| A-S10 | A limit on concurrent calls: `Task.All(calls, max: 5)`, and a cap per `Llm` grant | Partly. The LangSmith gateway page cited documents fallbacks on 429 and 5xx errors; it says nothing about limiting concurrency. The case is judgement: a batch of model calls hits a rate limit all at once | **Adopted** by the maintainer: `max:` on `Task.All` in milestone 5. The cap per grant goes with Phase 6's budgets |
| A-S11 | The `run` tool reports what was refused | No source needed | **Adopted and built** in milestone 4, in the form that exists before bindings do: `run` grants nothing, and a snippet that declares a capability or an `extern` isn't run, with each named in `refused`. Call by call when milestone 6 brings the calls |
| A-S12 | `cairn init --agent`, writing AGENTS.md from the project's own interfaces and capabilities | Partly. GitChameleon 2.0 (ACL 2026: 328 Python problems, the best models solving about half) and Context7's own test (43 of 94 answers on the old API without docs, 9 with them; a vendor's measurement) show agents writing against out-of-date APIs. That supports docs tied to versions more than a generated AGENTS.md | **Adopted** by the maintainer, for milestone 7 |
| A-S13 | Docs that match the versions in use | Holds, on the same two sources | **Deferred** to Phase 8, when packages have locked versions to match |
| A-N5 | Not: every agent protocol in the language, nor a retrieval or memory framework in the library | A rule, not a feature | **Adopted as a rule.** MCP is built in; other protocols for agents are packages. The library has no retrieval or memory framework (decision 0045 already said so for the second half) |
| B-S6 | Holes that respect `uses` | No source; the report's judgement | **Deferred** to milestone 6's design: a hole's `functions` can leave out what needs a capability the function lacks only once that is checked |
| B-S8 | A strict lint profile: a `[lints]` table in `cairn.toml` denying `Unwrap`, `todo`, `dbg`, `panic` and `JsValue` outside tests | Holds. Agents use TypeScript's `any` far more often than people do (arXiv 2602.17955, about nine times); Cargo's `[lints]` table has been read since Rust 1.74 | **Adopted** by the maintainer, for Phase 8. The GitHub Action already counts the sites it would deny |
| B-S10 | `llms.txt` and the primer published in Phase 4, not Phase 7 | Holds in part. In-context examples improved code generation for every low-resource language studied, by different amounts (arXiv 2501.19085) | **Adopted** by the maintainer, for Phase 4: the model benchmark's primer at a stable address on the site, and an `llms.txt` |
| B-M3 | Capability fakes written in Cairn, for tests only | Weak. The Effect-TS source is one person's blog post, which shows test layers standing in for services | **Adopted** by the maintainer, for Phase 5. Only a test runner may install a fake, so it never becomes the effect system decision 0033 turned down |
| B-M6 | A step budget ("fuel"), counted deterministically | Holds. Shopify Functions cap a WebAssembly run at 11 million instructions, and the count is the same every time, so a run can be reproduced | **Adopted** by the maintainer, for Phase 5, with the budgets |
| B-M8 | Tests and evals cached by what they depend on | Holds. Unison names each definition by the hash of its content and keeps the results of pure tests | **Adopted** by the maintainer, for Phase 7, where evals cost money |
| B-M14 | A debugger, with stepping backwards through a replay | No source; the report's judgement | **Not adopted** by the maintainer. It stays with decision 0033's trace viewer, after v0.1 |
| B-N4 | Not: a codebase without text files, as Unison has | A rule | **Adopted as a rule.** Code stays in text files, which git, the editors and model training depend on; content hashes are used for caching (B-M8), not as the code's form |

## Why

- **Read, then weigh.** Two sources didn't say what was claimed for them: the LangSmith page says nothing about concurrency, and the evidence for `cairn init --agent` is about out-of-date APIs. Both proposals still have a sound core, and the maintainer took them on that core.
- **Deferred where the prerequisite decides it.** The warning for an unneeded capability and holes that respect `uses` can't be designed before `uses` is checked; milestone 6's design round decides them, inside Phase 4.

## Consequences

- `docs/research/README.md` gives each of the fourteen its verdict and this record. Twenty-nine proposals are still to validate.
- Milestone 5 gains `Task.All(calls, max:)`; milestone 7 gains `cairn init --agent`; Phase 4 publishes the primer and `llms.txt`.
- Phase 5 gains the step budget and capability fakes in tests; Phase 7 gains tests and evals cached by hash; Phase 8 gains the `[lints]` profile and docs matched to versions.
- Milestone 6's design round owes verdicts on the unneeded-capability warning and on holes that respect `uses`.
