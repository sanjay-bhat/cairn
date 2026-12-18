# 0089: Thirty-five research proposals validated

- Status: accepted (v0)
- Date: 2026-12-18

## Context

`docs/research/README.md` owes every proposal a verdict before Phase 4 ends. Decisions 0052 and 0057 gave the first two batches theirs, and later records took whole reports (C to M). Fifty rows were still "To validate" when milestone 7 merged. This record takes the thirty-five that are not the wedge: twenty-three from report A, four from report B, one from report C and seven from report N. Report O's fifteen get a record of their own, since they reorder the roadmap.

The sources were opened on 18 December 2026 by agents that only fetched the addresses the reports cite, and each claim was held against the page. Four addresses could not be read, and their rows say so. The returned-buffer case (C-M5) was checked by running the compiler. The verdicts below were put to the maintainer as recommendations, and he accepted all of them the same day.

## What the sources say, and the verdicts

### Report A: builders

| Row | Proposal | What the sources say | Verdict |
|---|---|---|---|
| A-S1 | A lint for `[Tool]` descriptions | Partly. The paper cited for "97.1% of 856 tools" (arXiv 2602.18914) studies 10,831 MCP servers and has neither figure; its +11.6 is percentage points of selection probability in a controlled experiment (17.8% against 6.2%). The second (arXiv 2505.18135) holds with a caveat: over ten times the use came from a stacked edit, a single added phrase gave over seven times. Both are preprints. The core holds: wording changes which tool a model picks | **Adopted in part**, Phase 6, with `[Tool]`: a warning for a tool or a parameter with no doc comment, which is exact. Judging a description "vague", or two tools "alike", is a guess the compiler would be wrong about: **declined** |
| A-S2 | `cairn check --emit tools`, and a `surface` tool | Judgement, on the same two papers | **Adopted**, Phase 6, as one more `--emit` beside `reach`, `logs` and `wire`, so the Action's diff of tool surfaces (decision 0045, item 8) has something exact to read. Whether `cairn mcp` needs a tool of its own for it is Phase 6's design |
| A-S3 | Recordings that know when they are stale | No source; the report's judgement | **Adopted**: each recorded call carries the hashes of what it answered (the tool's definition, and with models the prompt, schema and model), designed with the trace format and used by replay, which refuses a stale answer and says what changed |
| A-S4 | Pinned models, in a lockfile | Partly. The paper (arXiv 2604.27789, a four-page workshop paper) says providers update hosted models with no version change and behaviour drifts; it proposes tests and gates, not pinning | **Adopted in part**, Phase 6: an alias resolves to a dated snapshot written in the project, and every recording and eval result names the model that answered. `cairn models outdated` needs a provider's list over the network: **declined** for now |
| A-S7 | MCP tool definitions pinned by hash | The page cited (a Cloud Security Alliance paper) now returns 404 | **Already adopted** by decision 0068 (item 14, from report F's own sources). It goes wherever typed MCP tools go |
| A-S8 | `ModelError` with `Truncated` and `Filtered` | The report gives none. A provider's documentation, opened for this, lists the stop reasons `end_turn`, `max_tokens`, `stop_sequence`, `tool_use`, `pause_turn`, `refusal` and `model_context_window_exceeded` | **Adopted**, Phase 6: the stop reason is an enum a `match` must cover, and a reply cut short or refused is an error with a name, never a half-read value |
| A-S9 | `Money` and `Tokens` types for budgets | No source; judgement | **The rule adopted**: no budget is ever counted in a float. **The types deferred** to Phase 5's budget design, where steps and calls are whole numbers anyway; `Money` waits for the `decimal` decision (0052, B-M12) |
| A-S14 | Diagnostics for habits from AI libraries | No source | **Deferred** to Phase 6, decided by evidence: a habit gets a diagnostic when the model benchmark shows models writing it (decision 0033's rule for such diagnostics) |
| A-S15 | Opaque types in schemas, through their own `Parse` | No source; it settles an open point of decision 0040 | **Adopted**, Phase 6: an opaque type takes part in a schema only through its own `Parse`, so a checked value stays checked when a model produced it |
| A-S16 | A scripted model for unit tests | Holds. Pydantic AI's documentation: `TestModel` or `FunctionModel` "in place of your actual model", a function "called by FunctionModel in place of the LLM" | **Adopted**, Phase 6, as one use of capability fakes in tests (0057, B-M3), not a mechanism of its own |
| A-S17 | Embeddings typed by their model | No source; judgement | **Deferred** to Phase 6's design for vectors. As written it needs a text as a type argument, which the language doesn't have; a marker type may do the same with nothing new |
| A-S18 | Any trace can become an eval case | No source | **Adopted**, Phase 7: an eval case is a trace with an expectation, in a typed file, so a Manager ticket is one way of making one and not the only one |
| A-M2 | Streaming typed partial output | Not read: BAML's documentation at the address cited now serves a placeholder, and the zod-stream page refused the fetch | **Deferred** to Phase 6's design. A `Partial<T>` the compiler writes is a real addition to the type system; what decides it is whether a page needs fields before the reply ends, shown by an example, not assumed |
| A-M3 | Prompts as checked templates | Not read (the same BAML address) | **Already adopted** by decision 0068 (item 14: templates filled only by name and checked when compiling). Its spelling, a `prompt` declaration or `embed<T>`, is Phase 6's design |
| A-M6 | Fallback chains and retries in the host | Partly. The gateway page documents fallback on 408, 429, 500 and 503 by default, and skipping a model for the delay a provider's 429 names; it says nothing of retries with backoff | **Adopted**, Phase 6, in the host's adapters: a chain of models, the provider's delay honoured, the answering model named in the reply and the recording, and a tool that writes never retried (decision 0045, items 6 and 9, say which those are) |
| A-M9 | A `trace` tool in `cairn mcp` | The report cites an "E22" it never defines: judgement | **Adopted**, with replay: an agent asks a recorded run questions, answers sized to a token budget (decision 0054). It replaces the parked trace viewer for agents |
| A-M15 | Model text is not markup | Holds. The attack is "rendering a Markdown image that leaks data encoded in the URL", and Salesforce, Microsoft and GitLab each fixed theirs with a list of trusted hosts | **Adopted**, Phase 6: model output is a `ModelText`, which `Std.Dom` writes as text; rendering it as markup, when that exists (Phase 10), drops links and images to hosts outside the `Net` grant |
| A-M16 | Typed agents and hand-offs with narrower grants | Partly. MAST names 14 failure modes in three groups (system design, misalignment between agents, task verification); "unclear specifications" is inside the first, not a group. The 60% naming state lost between agents is a vendor's survey of 1,906 people at its own meetups | **The rule adopted**, Phase 6: a hand-off is a typed call, and the grant and budget handed on must be within the caller's, checked where the compiler can. Whether `Agent<TIn, TOut>` is a type is Phase 6's design, under the rule that Cairn has no graph language (A-N1) |
| A-M17 | Images, audio and PDFs in prompts | No source; judgement | **Deferred** to Phase 6's design, images first if any. Decision 0033 left it unplaced, and nothing since has asked for it |
| A-M18 | A queue for people to label traces | Holds: "74% depend primarily on human evaluation" (arXiv 2512.04123, accepted to ICML 2026; 20 case studies and 86 practitioners) | **Declined** as a tool: a labelling page is a product of its own. What it needs is adopted in A-S18, a typed file any tool can write |
| A-M19 | Batched model calls for evals | Holds: a provider charges batches "at 50 percent of the standard API prices", done within 24 hours | **Deferred** to Phase 7's design, decided by what evals are measured to cost. A batch answers in hours, which changes how an eval run waits |
| A-L3 | An agent's bill of materials | No source; judgement | **Adopted** as growth of what exists: `--emit reach` already lists capabilities, npm packages with their hashes, what crosses the wire, logs and unfinished code. Phase 6 adds tools, models, prompts' hashes and budgets to it; no second command |
| A-L4 | Grants for each call and each tenant | No source; it settles an open point of decision 0044 | **Adopted**, designed with Phase 5's grants: a grant and a budget are given for a run, not only for a program. A server in a worker already makes an instance for each request (decision 0078), so the place to hand each its own grant exists |

### Report B: languages

| Row | Proposal | What the sources say | Verdict |
|---|---|---|---|
| B-S9 | Prompt templates with checked placeholders | No source; judgement | **Already adopted** by decision 0068 (item 14); see A-M3 |
| B-M10 | A package search for agents, and a guard against invented packages | Holds. Invented package names: "at least 5.2% for commercial models and 21.7% for open-source models" (the commercial ones being three GPT models), and 43% of them came back in all ten repeats of a prompt (arXiv 2406.10279) | **Adopted**, Phase 8. The guard already is (decision 0068, item 16); the `packages` tool comes with the log it reads |
| B-M11 | Grammars for local models | Holds, and sharper than the report read it. Constraining by type cut compile errors "by more than half" (arXiv 2504.09246). The later paper (arXiv 2606.21619) found unconstrained output better only "when the constrainer is incomplete"; a complete one won by up to 54% | **Adopted in part**, Phase 6: the JSON grammar of a schema, for a local server with no structured output, generated from the schema so it is complete. **Declined**: a grammar of Cairn's syntax. An incomplete one does harm, and models already write Cairn at about 98% first try without one |
| B-M15 | A translated, test-checked corpus | Partly. The survey (accepted to ACM TOSEM) says MultiPL-T showed "significant improvements" for OCaml, Racket and three more; the doubling is not in it, and it does not say that a model's own generated data fails | **Deferred** past v0.1, with the tuned model it prepares. What decides it is the benchmark on programs that use `uses` and tools: if models write those well untuned, the corpus isn't needed |

### Report C: C++

| Row | Proposal | What was checked | Verdict |
|---|---|---|---|
| C-M5 | A returned `using` buffer comes back freed, with no warning | Still true on 18 December 2026: a function that makes a buffer with `using let` and returns it checks with no message, and its caller reads freed memory | **Adopted, built in milestone 8**: a warning with a fix that removes `using`, for a `using` buffer that is returned or stored, found by the walk that already says whether a buffer leaves its block. It closes decision 0023's open item |

### Report N: the npm package

| Row | Proposal | What the sources say | Verdict |
|---|---|---|---|
| N-1 | Publishing locked to `main`, staged, approved with 2FA | Holds, with one correction: trusted publishing works on the hosted runners of three CI services, not GitHub's alone. npm does not check a setup when it is saved, a new one lapses unless it publishes "within 2 days", and one made after 3 September 2026 stages by default. Nx's own account of its breach matches the report | **Already adopted** by decision 0086 for Phase 8, just before the first publication: the environment only `main` deploys to, named in the setup; stage-only publishing; tokens disallowed once it works |
| N-7 | The plugin's errors for Vite's overlay; new files watched; hook filters | Holds. Vite's overlay reads `plugin`, `message`, `loc`, `frame` and `stack`; Rollup's `addWatchFile` takes "a file or directory"; hook filters need Rollup 4.38 and Vite 6.3, with a check kept in the hook for older ones | **Adopted**, Phase 8, before the first publication. The new-file watch closes a gap decision 0086 records |
| N-11 | An opt-level and `wasm-opt` experiment in CI; `compileStreaming` in browsers | Holds, from a 2019 article: Chrome caches compiled Wasm only for the streaming calls, for a file of 128 kB or more | **Adopted**, Phase 8: the experiment is a measurement, run in CI, and a profile changes only if one is clearly faster; the playground tries `compileStreaming` first |
| N-12 | Vitest and dev-server reload tests; `this.environment`; the dev server's maps pruned | Holds. `this.environment` replaces the `ssr` boolean; Vite marks that API a release candidate | **Adopted**, Phase 8, before the first publication, keeping `ssr` as the fallback while the API settles |
| N-13 | The `.wasm` as a module import for runtimes that can't compile bytes | Partly. Cloudflare's page says `WebAssembly.instantiate()` "only supports pre-compiled modules", and shows a `.wasm` imported as a module; the plain statement that bytes can't be compiled is on a page not opened | **Deferred** to Phase 5, decided by a spike. It matters more than the report knew: a worker that can't compile bytes can't run a program compiled inside it either, which is report O's runner on `workerd` |
| N-14 | A compiler database kept between requests in `cairn-wasm` | No outside source; the report's measurement (about 115 ms to check 5,800 lines again) | **Deferred** to Phase 8's `cairn dev`, decided by measured rebuild time, or sooner if checking many small programs against the same declarations needs it |
| N-15 | `cargo auditable` and an SBOM; a job that rebuilds the published tag and compares | Holds. The dependency list goes in a `.dep-v0` section, "under 4kB", WebAssembly "supported starting with v0.6.3", read by `cargo audit`, trivy, grype and syft | **Adopted**, Phase 8, before the first publication |

## Why

- **Read, then weigh.** Of the sources behind these rows, eight held, eight held in part, and four could not be read. Two figures were not in the paper cited for them (A-S1's 97.1% and 856), one paper said less than was claimed (A-S4, pinning), one survey did not say what was claimed (B-M15), and one finding was sharper than the report's reading (B-M11). No verdict rests on a figure that didn't hold.
- **What is exact is adopted; what is a guess is not.** The compiler knows whether a tool has a doc comment, what a recording answered, which model replied, and whether a grant is within another. It does not know whether a description is vague. The first kind is cheap and never wrong.
- **Nothing is adopted twice.** Four rows were already decided by records that came from other reports (0068, 0086); they say so here and gain no second design.
- **Deferred means a named thing decides it.** Each deferred row says what would: an example that needs it, a measurement, the benchmark, or a spike.
- **One tool declined whole** (A-M18): Cairn has no products of its own to run (A-N4), and the file format it needs is adopted.

## Consequences

- `docs/research/README.md` gives each of the thirty-five its verdict and this record. Report O's fifteen rows remain.
- Milestone 8 gains one piece of building: the warning for a `using` buffer that leaves its block (C-M5), with its error code, corpus program and spec line.
- Phase 5's design gains: recordings that carry what they answered (A-S3), grants and budgets for each run (A-L4), no float in a budget (A-S9), and the spike on compiling inside a worker (N-13).
- Phase 6 gains: the doc-comment warning for tools, `--emit tools`, models pinned and named, stop reasons as an enum, opaque types in schemas, a scripted model in tests, fallback chains, `ModelText`, hand-offs within the caller's grant, the schema grammar for local servers, and the bill of materials in `--emit reach`.
- Phase 7 gains: a trace as an eval case, and the `trace` tool. Phase 8 gains: the `packages` tool, and before the first publication the plugin's overlay errors, new-file watch and filters, the tests under Vitest and the dev server, the opt-level measurement, and `cargo auditable` with an SBOM.

## Open

- Report O, the wedge: its own record, with the maintainer.
- Four sources unread (BAML's two pages, zod-stream, the Cloud Security Alliance paper). None carries a verdict alone.
