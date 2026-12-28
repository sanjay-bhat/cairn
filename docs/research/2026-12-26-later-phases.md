# Phases 9 to 13: what to remove, shrink and add

*An independent agent's report, 26 December 2026, kept as it was handed back. [Its review](2026-12-26-later-phases-review.md) disagrees with parts of it, and [decision 0130](../decisions/0130-phase-9-is-dolmen.md) says what was decided.*

26 December 2026. Repository read at `42220f3`. Nothing there was changed, and nothing was built or run.

How to read this:

- **[V]** I read it myself, in the code, the docs or the linked page.
- **[S]** It comes from a search extract or a second-hand page. Check it before quoting it.
- **[I]** It is my inference.
- Most web pages were read through a tool that summarises, so check the wording before quoting.
- Sizes are for one person with an AI agent: **small** is days, **medium** weeks, **large** months.

## Short answer

Drop all five as phases. None is needed by the line ("the language your model writes and your product can safely run"), and none moves the readiness score, except that native apps could count towards the last level of the scale's Runtime part. Three small pieces are worth keeping, and each fits inside work that already has a place.

| Phase | Verdict | What survives | Confidence |
|---|---|---|---|
| 9 Notebook | **Remove** | Nothing new. The playground already runs, stops and shares programs | 95% |
| 10 UI with signals | **Replace** | `Std.Dom` as it is, `.crn` rules inside React or Svelte (built), and later a tool that shows a page inside a chat (MCP Apps) | 85% |
| 11 WebGPU and Rust | **Remove WebGPU; shrink Rust** | One tested recipe for calling a `wasm-bindgen` package, when somebody asks | 90% / 70% |
| 12 Data tables | **Remove; move one piece to Phase 7** | `Dataset.Csv<T>`, already in Phase 7's design, plus JSONL | 90% |
| 13 Native apps | **Remove from the plan; keep a written condition** | The web view route that decision 0010 already names | 88% |

**The strongest case against me.** These phases block nothing, so leaving them costs nothing today. That was decision 0033's argument (`docs/decisions/0033-roadmap-after-phase-3.md:129`). I disagree for three reasons:

- They are public promises, on the README, the roadmap and the guide.
- Each carries two independent audits at its end (`docs/roadmap.html:556`), so five phases means ten.
- They hide work that has no phase at all and does move the score: files, arguments and standard input, and approvals that can wait.

## What sizes rest on

- **Pace [V, `git log`].** About 680 commits in four weeks. The formatter, the playground and the language server were each built on 1 December. The npm package, the Vite plugin and the edge host took about three days with their reviews. The database took about three days, and is 2,467 lines in `db.rs` and 991 in `db.mjs`, plus its SQL parser.
- **So typing isn't the cost [I].** Reviews, the matrix of hosts in CI, audits, a hot laptop, a small budget and upkeep are. A feature on someone else's yearly schedule (iOS, Android, JupyterLab, WebGPU) keeps costing after it ships.
- **The score today is 59 of 100** (`docs/audits/phase-6-readiness.md`, 26 December). It names five steps to the next band, plus two with no phase. **None comes from Phases 9 to 13.** The only link is Runtime level 5, "Plus server hosts, native, speed and size within budgets", worth 2.0 at most.

---

## Phase 9: Notebook. Remove.

**1. Promise, users, demand.** Cells, rich displays and re-running in a page. The users would be learners and data people. Decision 0001 moved the focus away from them.

Evidence of demand is poor, and what exists points the other way:

- **Microsoft** deprecated Polyglot Notebooks on 27 March 2026 and .NET Interactive on 24 April, and archived the repository ([dotnet/interactive](https://github.com/dotnet/interactive)) [V].
- **JetBrains** ended Kotlin Notebook on 29 June 2026, because it "didn't reach the level of adoption we expected" ([JetBrains](https://blog.jetbrains.com/idea/2026/06/kotlin-notebook-sunset/)) [S: the page refused me; two searches agree].
- People use JupyterLab (30.4M PyPI downloads last month) and marimo (2.8M) [V]. Both are Python first.
- I found no notebook kernel for MoonBit, Gleam or Grain [one search, so weak].

What Cairn would add: a real stop and a permission list per cell. The playground gives both without a notebook.

**2. Feasible today?** Yes. JupyterLite documents custom kernels ([guide](https://jupyterlite.readthedocs.io/en/latest/howto/extensions/kernel.html)) [S].

**3 to 6, by milestone.**

| Milestone | Size | Line and score | Smallest useful version | Verdict |
|---|---|---|---|---|
| 9.1 `Display` trait and renderers | Medium, then endless: every type wants one | Dilutes; 0 | `Json` out, drawn by any page | Remove |
| 9.2 Each cell its own module | Medium. Sharing live values between modules is the hard part | Dilutes; 0 | None | Remove |
| 9.3 Cells re-run on change | Medium | Dilutes; 0 | None | Remove |
| 9.4 A stop button that works | **Built** | Serves the line | The playground ends its worker after 5 seconds (`site/play/`); code mode has a step budget | Already done |
| 9.5 JupyterLite plugin | Small to build, then follows JupyterLab's releases for ever | Dilutes; 0 | None | Remove |

The phase's own test, a LeetCode walkthrough running on a page, is already promised by Phase 8's course: "worked LeetCode problems that run live beside their walkthroughs" (`docs/roadmap.html:866`). It needs the playground, not a notebook.

**What would change my mind:** several people outside the project asking for one.

---

## Phase 10: UI with signals. Replace.

**1. Promise, users, demand.** A Solid or Leptos style framework for web front ends. No evidence that anyone wants another one: react had 1,231M npm downloads last month, solid-js 59.0M, svelte 48.0M [V].

The better evidence is about what models do with a framework they don't know. Nolan Lawson had an agent build the same small app in 12 stacks, five runs each ([28 October 2026](https://nolanlawson.com/2026/10/28/the-ai-cost-of-javascript-frameworks/)) [V]:

- The cheapest was Hono with htmx, at a median of $2.67. Vanilla JavaScript cost $2.98, SvelteKit $4.28, and Gracile with Lit $4.65.
- The agents knew Gracile poorly and read its source to work.
- It is one small app with a wide spread, so take the direction and not the numbers.

A UI framework that no model has seen works against "your model writes".

**2. Feasible today?** Yes, technically. Leptos and MoonBit's Rabbita show the shape. Two facts count against it here:

- **Crossing to the page isn't free.** The journal measured 35 to 49 ns for an empty call and about 0.83 µs for a three-field record (`docs/history/journal.md:4551-4580`) [V]. Fine-grained updates are many small crossings.
- **It may not run in the newest place AI products put UI.** MCP Apps' default policy for a page is `script-src 'self' 'unsafe-inline'` ([draft spec](https://raw.githubusercontent.com/modelcontextprotocol/ext-apps/main/specification/draft/apps.mdx)) [V, but the last sixth of the page wasn't read]. That normally blocks WebAssembly unless the policy also has `'wasm-unsafe-eval'`, which I didn't see mentioned [I, not tested]. Cairn would serve the page and its data; the page itself would be plain HTML and JavaScript.

**3 to 6, by milestone.**

| Milestone | Size | Line and score | Smallest useful version | Verdict |
|---|---|---|---|---|
| 10.1 Signals and `view` blocks | Large. New syntax touches the parser, the formatter, the language server, five editors' grammars and the guide models read | Dilutes; 0 | `Std.Dom` (174 lines, built 15 December) and `examples/14-chat-page.crn` | Remove |
| 10.2 Components with typed props and events | Medium, after 10.1 | Dilutes; 0 | Cairn rules imported into any framework through the Vite plugin: built, `examples/15-shared-rules/` | Remove |
| 10.3 A small library inside the size budget | Upkeep without end | Dilutes; 0 | None | Remove |
| **Replacement:** a tool that shows a page (MCP Apps) | Small to medium | Serves; may help AI capability, no named points | One `ui://` resource per tool, HTML from any framework | **Include**, in the second new phase below |

**About the replacement:**

- MCP Apps is Final as SEP-1865 ([spec](https://modelcontextprotocol.io/seps/1865-mcp-apps-interactive-user-interfaces-for-mcp)) and official since 26 January 2026. It launched in Claude, ChatGPT, Goose and VS Code Insiders ([announcement](https://blog.modelcontextprotocol.io/posts/2026-01-26-mcp-apps/)) [V].
- `@modelcontextprotocol/ext-apps` had 54.0M downloads last month [V].
- Cairn's tool server can't do it: it announces only `capabilities: { tools: {} }` (`crates/cairn-compiler/src/codegen/mcp.mjs:101,104`) [V]. It needs `resources/read`, the tool's `_meta.ui.resourceUri` and the extension's negotiation.
- The cost to watch is bytes in the loader. An agent has about 2 KB left of its unpacked limit, and a conversation 1 KB (`docs/phase-6.md:27`).

**What would change my mind:** two or three real apps in Cairn repeating the same page code. Extract a library from them then, which is decision 0044's own rule for the server framework.

---

## Phase 11: WebGPU and Rust interop. Remove WebGPU, shrink Rust to a recipe.

**1. Promise, users, demand.** Typed GPU buffers, Rust libraries, and a tiny transformer as a showcase. The test, chunkfetti's mesher drawn with WebGPU, is the owner's own side project. That is a fine reason to do it for fun and a poor reason for a phase.

People who want models in a page use `@huggingface/transformers` (20.3M downloads last month) or `@mlc-ai/web-llm` (1.0M); people who want 3D use three (188M) [V]. Transformers.js v4 has a WebGPU runtime in C++ covering about 200 architectures ([Hugging Face, February 2026](https://huggingface.co/blog/transformersjs-v4)) [V]. Cairn would add nothing to these. Decision 0001 already says number-crunching doesn't drive the design.

**2. Feasible today?** Mostly. Chrome and Safari 26 ship WebGPU. Firefox has it on Windows and on Macs with Apple chips, with Linux and Intel Macs only in Nightly ([status page, edited 2 October 2026](https://github.com/gpuweb/gpuweb/wiki/Implementation-Status)) [V].

**3 to 6, by milestone.**

| Milestone | Size | Line and score | Smallest useful version | Verdict |
|---|---|---|---|---|
| 11.1 Typed GPU buffers | Medium to large: a wide API to bind and keep up with | Dilutes; 0 | JavaScript draws, Cairn computes, as the home page's landscape does (`site/art/landscape.crn` with `site/art.js`) | Remove |
| 11.2 Call Rust built with `wasm-bindgen` | **Small.** Such a package is a JavaScript module, and `extern` with `module:` is built (`spec/07-runtime.md:281`) | Neutral; 0 | One recipe page with a test, a tokenizer such as npm's `tiktoken` being the natural example | **Shrink**, and only on request |
| 11.3 A clear error where WebGPU is missing | Small, pointless without 11.1 | 0 | None | Remove |
| Roadmap's showcase: a tiny transformer | Medium | Dilutes; 0 | None | Remove |

**A limit on 11.2, so nobody oversells it.** Bytes are copied each way through an `extern` (`spec/07-runtime.md:333`), and a `Buffer` of anything but bytes is refused there. That is fine for a tokenizer and wrong for a mesher in a hot loop. I read this route in the spec and didn't run it.

**What would change my mind:** an outside user with a real program held up by one of these.

---

## Phase 12: Typed data tables. Remove, and let Phase 7 load CSV and JSONL.

**1. Promise, users, demand.** `Table<Row>` from CSV or Arrow, with typed filter, group and join. The users would be people working on data, and people running evals.

- People already use DuckDB (`@duckdb/node-api`, 21.1M npm downloads last month; `duckdb`, 133M on PyPI) and Polars (`nodejs-polars`, 1.2M) [V].
- Evals do need datasets. Langfuse, Google and Braintrust import CSV or JSON [S]. That is a loader, not a table type.

**2. Feasible today?** Yes. The typed join is the hard part, because its result is a new row type. Kotlin's DataFrame needed an experimental compiler plugin for typed columns [S].

**3 to 6, by milestone.**

| Milestone | Size | Line and score | Smallest useful version | Verdict |
|---|---|---|---|---|
| 12.1 A schema from CSV | Small | Serves, through evals | `Dataset.Csv<T>`, already designed for Phase 7 (`spec/05-ai.md`, "Evals"): "A missing or mistyped column is an error when the dataset loads" | **Move to Phase 7** |
| 12.1 A schema from Arrow | Medium | Dilutes; 0 | None; Python or DuckDB writes a CSV | Remove |
| 12.2 Filter and group | **Mostly built** | 0 | `Where`, `Select`, `GroupBy`, `CountBy`, `SortBy` on lists (`crates/cairn-compiler/src/check/stdlib.rs:48,144-151`) | Already done |
| 12.2 Join | Medium as a type, nothing as SQL | 0 | `Std.Db`: SQL checked against the tables at compile time, giving typed rows | Remove |
| 12.3 Eval datasets load as tables | Small | Part of Phase 7's +2.0 | A `List<T>` from `Dataset.Csv<T>`, and `Dataset.Jsonl<T>` beside it | **Move to Phase 7** |

The phase's own test, an eval dataset from CSV with a bad column refused, is Phase 7's work under another name. **One wording to settle:** the roadmap calls a bad column "a type error", and the spec says it is an error when the dataset loads. The spec's version is the one to build.

**What would change my mind:** evals in real use that need grouping and joining which SQL and lists can't express.

---

## Phase 13: Native iOS and Android apps. Remove from the plan, keep the condition.

**1. Promise, users, demand.** One set of rules called from SwiftUI and Compose. The need is real for app teams, but they have mature answers:

- **Kotlin Multiplatform:** its core and Compose are Stable on iOS and Android ([Kotlin docs](https://kotlinlang.org/docs/multiplatform/supported-platforms.html)) [V].
- **Expo and React Native:** 80.1M and 98.7M npm downloads last month [V].

I found nobody asking for a new language here. What Cairn alone would add is running model-written code under a grant inside a phone app, and that is where Apple is strictest. In March 2026 it held back updates of Replit and Vibecode over rule 2.5.2, on code that changes what an app does ([MacRumors](https://www.macrumors.com/2026/03/18/apple-blocks-updates-for-vibe-coding-apps/)) [V].

**2. Feasible today? No.** This is phase step 13.1's check, done on paper:

| Runtime | State | Source |
|---|---|---|
| Wasmtime | GC on by default since version 47 (July 2026). iOS and Android are **Tier 3**, without CI or a full-time maintainer. Its interpreter, Pulley, is about 10 times slower than native | [GC](https://bytecodealliance.org/articles/wasmtime-gc) [V], [tiers](https://docs.wasmtime.dev/stability-tiers.html) [V], speed from version 36's docs [S] |
| WAMR | GC off by default and not fully compliant | [build doc](https://raw.githubusercontent.com/bytecodealliance/wasm-micro-runtime/main/doc/build_wamr.md) [V] |
| wasmi, wasm3 | No GC | [features table](https://raw.githubusercontent.com/WebAssembly/website/main/features.json) [V] |
| JavaScriptCore inside an iOS app | A request for WebAssembly there was closed as won't fix in 2023. I found no later page saying it works | [bug 265151](https://bugs.webkit.org/show_bug.cgi?id=265151) [V] |
| Hermes (React Native) | Core WebAssembly, "not yet ready for production use"; GC isn't mentioned | [author's blog, February 2026](https://tmikov.blogspot.com/2026/02/webassembly-comes-to-hermes_01829874520.html) [V] |
| Android's `JavaScriptEngine` | Runs JavaScript and Wasm through the WebView's V8. The most plausible route, on Android only | [Android docs](https://developer.android.com/develop/ui/views/layout/webapps/jsengine) [V]; GC isn't stated there |

**Two gaps in Cairn as well [V]:** its strings are JavaScript strings (`wasm:js-string` imports, `crates/cairn-compiler/src/codegen/runtime.rs:304-310`), and waiting uses JSPI (`codegen/tasks.rs`). The features table lists neither for any standalone runtime. So the string representation, `async` and much of the 7,243-line loader would need a second version.

**3 to 6, by milestone.**

| Milestone | Size | Line and score | Smallest useful version | Verdict |
|---|---|---|---|---|
| 13.1 Check the runtimes | Done above; repeat yearly | Neutral | This table | Done |
| 13.2 Swift package and Android library with a runtime | Large to open-ended | Dilutes; Runtime +2.0 at most, and only with its other conditions met | A web view app, which decision 0010 already offers | Remove |
| 13.3 Swift and Kotlin bindings | Medium to large: two generators and two package systems | Dilutes | None | Remove |
| 13.4 Capabilities given by the app | Medium | Would serve the line, if 13.2 existed | None | Remove |
| 13.5 Screens stay native | Nothing to build | None | None | Goes with the rest |

**Upkeep:** two operating systems a year, two stores' rules, and Macs in CI.

**Reopen when all four hold:** a host outside JavaScript exists for Cairn; a GC runtime supports iOS and Android with CI (Wasmtime at Tier 2, or JavaScriptCore running GC Wasm in an app); `async` works without JSPI; and an app team outside the project asks.

---

## What is missing, and would serve the line better

All five come from the task's list of candidates, regrouped and ranked. The points are the Phase 6 report's own.

| Rank | What | Has a phase? | Size | Score | Why, and the doubt |
|---|---|---|---|---|---|
| 1 | **A trace of every model, tool and database call, with tokens; then evals that run from recordings** | Phase 7 | Medium | **+4.0** (2 + 2) | The report made an agent take six model calls and pay two claims, and "nothing on the output or in the log said so". It calls the trace perhaps the cheapest step of all, so build it first. In LangChain's survey of 1,106, 87% run evals and only 12% are very confident they'd quickly notice a drop in quality ([survey](https://www.langchain.com/state-of-agent-engineering?report=2027)) [V]. **Doubt:** an eval from recordings tests your code, not a new model or prompt. The docs must say so and offer a live run |
| 2 | **Streamed answers, finished with one real program** (the film engine) | Streaming slipped from Phase 6; the program has no phase | Small, then medium | **+3.0** | The largest single step. Streaming alone doesn't earn it: the report also wants a real program. HTTP already streams. **Doubt:** the program needs its owner to use it |
| 3 | **Files, arguments and standard input** | **None** | Small | **+2.0** with the promise already in force | The README says "No date yet" (`README.md:159`). It is the most ordinary gap in the language, and a script or CI job can't be written without it. `uses Fs` is also the permission people understand first. **Doubt:** paths and symbolic links are where sandboxes leak. NDSS's study of Deno found just that ([paper](https://www.ndss-symposium.org/ndss-paper/welcome-to-jurassic-park-a-comprehensive-study-of-security-risks-in-deno-and-its-ecosystem)) [V], so budget a security review |
| 4 | **A lockfile with permissions, then a grant for each dependency** | Phase 8 | Medium | **+2.0**, and part of another +3.0 | I found no mainstream language that ships it. Deno gives all code on a thread the same privileges ([Deno](https://docs.deno.com/runtime/fundamentals/security.md)) [V], and 2026's npm attacks hid in dependencies [S]. **Doubt:** Cairn has no packages yet, so today it protects nobody. Keep Phase 8 small |
| 5 | **Jobs saved with the data, and approvals that can wait** | **None** | Medium | No named points | A paused run you can save is standard elsewhere. OpenAI's SDK says an approved call may repeat after a crash, and leaves idempotency keys to the author ([docs](https://raw.githubusercontent.com/openai/openai-agents-python/main/docs/human_in_the_loop.md)) [V]. Cairn holds the database and the permission, so it could record both in one transaction. **Doubt:** the jobs half is on firmer ground than the approvals half. The repository's own research cites users approving 93 to 97% of prompts. No language can promise "exactly once" for an outside service; it can promise to say "unknown" |

**One thing to settle first.** The trace and streaming both add code to the loader, and an agent has about 2 KB left of the 160 KB it may be unpacked (`docs/phase-6.md:27`). Either the limit moves, which is the owner's decision, or something else comes out. Compressed, which is what travels, there is more room.

**Judged and left out:**

- **Postgres:** not until a real user asks. `Std.Db` is days old and runs on Node only.
- **Durable execution by replay** (as Temporal does): no. It is large, and saved jobs give most of the value.
- **An attack by someone outside** and **keyed cryptography:** both worth points (+3.0 together with grants per dependency, and +2.0) and neither has a phase. The first needs a person or a budget more than code. The second is small, and should follow a real need such as signing a webhook.
- **Code mode from Python:** my own addition, not found in the repository's research. It is in the new row below.

**The arithmetic.** 59 + 4 + 3 + 2 + 2 = 70. Grants per dependency with an outside attack add 3, and keyed cryptography 2, which reaches 75, the next band. Phases 9 to 13 add none of it.

---

## A replacement for the "Later" row

I propose two phases, not three. A phase nobody can start isn't a phase.

**Before them:** streaming finishes Phase 6. Files, arguments and standard input go at the start of Phase 7, then the trace, then evals. Phase 8 stays small.

1. **Phase 9: Work that waits.** A job is saved in the same transaction as the data that caused it, an approval can come the next day and after a restart, and a change is made once or reported as unknown.
2. **Phase 10: Where AI teams already are.** A Python program runs a model's Cairn code under a grant through the same runner, and a Cairn tool can show a page inside a chat (MCP Apps).

**Why Python.** Last month PyPI served 412.5M downloads of `openai` and 413.1M of `mcp`; npm served 281.9M and 423.1M of their JavaScript twins [V; downloads include CI and mirrors]. The runner today is JavaScript only (`npm/cairn-lang/codemode.mjs`). The smallest version is a thin package that starts the Node runner and talks to it, small to medium. My confidence is about 60%: Pydantic's Monty is already there, and a Python user would need Node. Ask three Python teams before starting.

**Below the table, a "Not planned" line:** notebook, UI framework, WebGPU, a table type, native phone apps, and a host outside JavaScript, each with its condition for reopening. Decision 0046's two conditions for the last still hold: GC types across a component's boundary, which had no date in June 2026 ([road to 1.0](https://bytecodealliance.org/articles/the-road-to-component-model-1-0)) [V], and a WASI release the named runtimes all run.

A row that fits the README:

```
| 9 | Work that waits | An approval given the next day, after a restart, makes its change once or says it doesn't know |
| 10 | Where AI teams already are | A Python program runs a model's Cairn code under a grant, and a tool shows a page inside a chat |
```

---

## Public promises to change

Line numbers are at `42220f3`.

**Must change**

| File and line | What it says |
|---|---|
| `README.md:205` | The "9–13, Later" row |
| `docs/guide.md:364, 366, 368-386, 388` | "Phases 9 to 13 come after it", the diagram and the critical path. **Already wrong today:** they say Phases 0 to 8 lead to v0.1, which ended at Phase 5 |
| `docs/guide.md:633-701` | The five phases |
| `docs/roadmap.html:428` | iOS and Android, "Phase 13", in the platform table |
| `docs/roadmap.html:441, 445, 526-545` | The text, the label and the boxes of the diagram |
| `docs/roadmap.html:556` | "through Phase 13", on audits |
| `docs/roadmap.html:729-730, 883-957` | The heading, its introduction and the five cards |
| `docs/roadmap.html:1075` | The risk row, "Check before Phase 13 starts" |
| `spec/07-runtime.md:43` | iOS and Android, "Phase 13" |
| `site/index.html:1327, 1337` | The comment, and "phases 6 to 13, after v0.1" in the picture |
| `scripts/build-site.py:590` | "Cairn roadmap: phases 0 to 13" |
| `docs/research/README.md:83` | A-M15's markup rendering, "(Phase 10)". This is a safety rule for model text, so **give it a new home instead of dropping it** |

**One new decision record**, since old ones aren't rewritten. It supersedes or amends:

- `0001:20`, `0010:17,19,22,36-37`, `0033:129` and `0096:38`
- `0044:35` (option C, server and browser together, waits for Phase 10)
- `0046:58`, `0075:105`, `0089:34`, and `0076:36` (the name Lintel)

**Leave as they are:** `docs/roadmap.html:331-332` (its change log), `docs/history/`, `docs/site-redesign.md:102`, and `scripts/check-audits.py:25,117`, which uses "9–13" only as a sample of a span.

**Nothing breaks for users.** `docs/promises.md` mentions none of the five. New README rows numbered 9 and 10 will be read by `scripts/build-site.py`, which takes their names from the roadmap page and draws only phases up to 8 (line 829).

---

## What I couldn't check

- **JavaScriptCore running GC Wasm inside an iOS app without a JIT.** The 2023 answer was no, and WebKit has since fixed some no-JIT pieces. A yes would weaken the case against Phase 13, but not remove the string and `async` gaps.
- **Android's `JavaScriptEngine` with GC and JSPI.** It follows the WebView's V8, so it may already work. A half-day spike would tell. It wouldn't help iOS.
- **WebAssembly under MCP Apps' default policy.** Not tested in any client.
- **A `wasm-bindgen` package through `extern`.** Not run.
- **MCP Apps support outside the launch clients.** The official table came through empty.
- **JetBrains' post and The New Stack's article.** Both refused me.
- **Absence of demand** is only that I found none. Cairn has no outside users yet (0 stars, 0 issues, by the Phase 6 report), so nobody has been asked. Before spending on either new phase, ask.
