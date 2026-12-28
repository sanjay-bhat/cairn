# Review: Phases 9 to 13, and the report on them

*A second agent's review of [the report](2026-12-26-later-phases.md), kept as it was handed back. The file of its own verdicts that it mentions isn't kept here. [Decision 0130](../decisions/0130-phase-9-is-dolmen.md) says what was decided.*

27 December 2026. Repository read at `f7aaac2`. The report was written at `42220f3`. I checked its line references there. Another session was editing the compiler in the same worktree while I read. I changed nothing there.

How to read this:

- **[V]** I checked it in the file, the raw page or a run.
- **[T]** I read it through a tool that summarises.
- **[N]** Not checked.

## Verdicts

I wrote my own verdicts before opening the report (`own-verdicts-before-report.md`, beside this file). They didn't change, except that the Rust half got smaller.

| Phase | My verdict | The report's | Agree? | Confidence |
|---|---|---|---|---|
| 9 Notebook | **Remove** | Remove | Yes | 95% |
| 10 UI with signals | **Remove.** Keep `Std.Dom` as it is | Replace, with a tool that shows a page in a chat | On removing, yes. On the replacement, no | 90% |
| 11 WebGPU | **Remove** | Remove | Yes | 90% |
| 11 Rust interop | **Drop the phase, keep one small gap:** numbers in a JavaScript typed array should cross an `extern` | Shrink to a recipe, on request | Partly. The recipe's own example fails today | 80% |
| 12 Data tables | **Remove.** CSV for evals is already Phase 7's | The same, plus JSONL | Yes | 95% |
| 13 Native apps | **Remove** | Remove, with four conditions | Yes, but one reason is wrong, and so is one condition | 90% |
| New 9, "Work that waits" | **Don't add** | Add | No. Phase 7 already holds it | 90% |
| New 10, "Where AI teams already are" | **Don't add** | Add | No | 85% |

**In one line:** the report is right to remove all five, and wrong to put two new phases in their place. End the numbered list at 8, and say in one short list what would bring each thing back.

## What the report got right

I tried to break these and couldn't.

- **Every npm and PyPI count I fetched again matched** [V]: 18 packages, from the registries' own figures.
- **Notebooks.** Microsoft's repository is archived, with both deprecation dates as given [T]. JetBrains' reason and date match in a second search [T].
- **None of the five moves the score.** `docs/audits/phase-6-readiness.md` names five steps and two more with no phase. None is from Phases 9 to 13 [V].
- **What is already built:** the 5-second stop and the share link (`site/play/client.mjs:47`, `site/play/index.html:178`), `GroupBy` and `CountBy` (`check/stdlib.rs:48,144-151`), the page kit (174 lines), and the tool server offering tools only (`codegen/mcp.mjs:101,104`) [V].
- **Phase 12's test is Phase 7's work.** `spec/05-ai.md:451,458` has `Dataset.Csv<T>` and the error for a bad column [V].
- **Line references.** I checked 14 at `42220f3`, and all 14 were right [V].
- **`docs/guide.md:364` is wrong today.** It still says Phases 0 to 8 lead to v0.1 [V].

## Claims that are wrong

### 1. "Jobs saved with the data, and approvals that can wait: has a phase? None"

This is the base of the report's new Phase 9, and it isn't so [V].

- `docs/roadmap.html:831`, on Phase 7's card: durable runs, "after a crash, a deploy or a wait of days".
- `docs/decisions/0045`, item 1: the same, and "after waiting days for `Manager.Approve`". Item 9 has the keys that stop a change being made twice.
- `docs/research/README.md:401`, Q-3: jobs saved in the same transaction as the data. "Validate by Phase 7. To validate."
- `docs/research/README.md:416`, R-2: a yes that comes days later, and a change made once. The same date.

Both research reports are from the day this one was written, and they hold the designs. The report cites "the repository's own research" on approvals, but doesn't say that its new phase is Q-3 and R-2 under a new name.

It also turns down durable runs by replay in one line. That is an accepted decision (0045). Research R makes the same case, with reasons, and it may well be right. It is still the maintainer's to decide, and should be put to him as a change to 0045.

`scripts/check-audits.py` won't let Phase 7 be marked done while those rows say "To validate" [V]. So the question already has a date.

### 2. Phase 13: "Feasible today? No", because of the runtimes

The runtime table leaves out engines that its own source lists. The [features table](https://raw.githubusercontent.com/WebAssembly/website/main/features.json) it cites for wasmi and wasm3 also has [V]:

- **[Chasm](https://github.com/CharlieTap/chasm)**, a runtime built on Kotlin Multiplatform. Its README lists Wasm GC as supported, with badges for Android and iOS.
- **WasmEdge.** GC in its interpreter since 0.14.0, and on by default since 0.16.0 ([its table](https://wasmedge.org/docs/start/wasmedge/extensions/proposals)). Its CI has an Android build. I found no page for iOS.

Wasmtime's own page also marks GC as supported in Pulley, its interpreter ([tiers](https://docs.wasmtime.dev/stability-tiers.html)).

So "no runtime can" isn't the reason. **The reason that holds is Cairn's own:** its strings are JavaScript strings (`codegen/runtime.rs:304-310`) and its waiting is JSPI (`codegen/tasks.rs`). The features table lists neither for any standalone engine. The report has this too, as a second point. It should be the first.

The reopening condition that names only Wasmtime and JavaScriptCore should go. A better one: *Cairn has a host without JavaScript, and an app team outside the project asks.*

### 3. The Rust recipe's example doesn't work as written

The report says a `wasm-bindgen` package is a JavaScript module, `extern` binds modules, and npm's `tiktoken` is "the natural example". It says it didn't run this.

I ran one small program against a module of that shape:

| What the JavaScript gives | Cairn's type | Result |
|---|---|---|
| A number | `int` | Works |
| An object with methods | `extern class` | Works, with `Ffi` granted |
| `Uint8Array` | `Bytes` | Works |
| An array | `List<int>` | Works |
| **`Uint32Array`** | `List<int>` | **Refused:** "gave an object from JavaScript, where its type says `List<int>`" |

`tiktoken`'s `encode` returns a `Uint32Array`, and its `decode` takes one ([its types](https://unpkg.com/tiktoken/tiktoken.d.ts)) [V]. So the example needs a JavaScript file in between.

This is also the one useful thing inside 11.1, which the report scores as nothing. Decision 0104, item 4, already lists a `Buffer` of numbers across an `extern` as the first binding to do after v0.1, "since embeddings are made of them". `docs/phase-5.md:76` says the same. It has no phase. **Don't let it vanish with Phase 11.**

## Claims that are overstated

- **"A trace ... then evals: +4.0."** The scale's level 3 for observability asks for "traces of every capability call, token *and cost* reports" (`docs/audits/README.md`). The report's trace has models, tools, the database and tokens. Cairn doesn't know what a call cost (`docs/phase-6.md`, known gaps). As described it may not earn its 2 points.
- **"They are public promises."** `docs/promises.md` names none of them. `docs/roadmap.html:730` says their order "can follow what people ask for", and 0096 says adopted means "not scheduled". The better reason to remove them is that the list is longer than the plan.
- **The cost of frameworks.** The report uses the article to say an unknown framework costs a model more, and quotes Gracile at $4.65. It leaves out that the dearest was **Angular, at $4.97** ([article](https://nolanlawson.com/2026/10/28/the-ai-cost-of-javascript-frameworks/)) [T], one of the best known. The article still says the agents struggled with Gracile. The prices don't show why.
- **"The playground gives both"**, meaning a stop and a permission list. I found the stop. I found no list of permissions in `site/play/`.
- **"Native" in the scale.** The report says Phase 13 could count towards Runtime level 5. The scorer read that word as a native *host* (`phase-6-readiness.md`). Phone apps would probably add nothing, which helps the case for removal.

## What it left out

1. **The maintainer has already said no to this once.** Decision 0033, line 129: "The proposal to drop them was not taken", about Phases 10 and 13. The report argues with that line's reasoning and doesn't tell him he would be reversing himself.
2. **The web view route is itself untested.** It is what the report says survives Phase 13. `spec/07-runtime.md:42` says "Yes", with an empty cell where CI should be. The same chapter says a host is promised only when CI runs on it. I found no test, guide or example of it. Say "should work, not tested", or test it.
3. **`ModelText` isn't built.** The report rightly wants a new home for the rule about a model's text as markup (A-M15). But the half placed in Phase 6 is missing too: the word is in three documents and no code [V]. `Std.Dom` writes only text, so I see no hole today. It belongs in Phase 6's known gaps.
4. **The home page says "Phase 6 of 5, to v0.1."** It is live now [V], from `scripts/build-site.py:839`. Fix it in the same change.
5. **Two more lines to change:** `docs/decisions/0004:12` names Phase 9 (for the new record's list), and `spec/07-runtime.md:42`, as above.

## The report's own doubts

| Doubt | What I found |
|---|---|
| MCP Apps' default policy blocks WebAssembly | **Supported, but it may change.** The whole draft has no `wasm-unsafe-eval` [V]. [Issue 605](https://github.com/modelcontextprotocol/ext-apps/issues/605) asks for it and is open. One user there couldn't show a page in VS Code for this reason. A contributor answered the idea with "Sounds good to me". The project's sample host allows `unsafe-eval`, so a test there would mislead |
| `wasm-bindgen`, read but not run | **Run, in miniature.** Works except for typed arrays of numbers, as above |
| iOS's JavaScriptCore without a JIT | **Still open.** [Bug 265151](https://bugs.webkit.org/show_bug.cgi?id=265151) was refused in 2023. [Bug 261403](https://bugs.webkit.org/show_bug.cgi?id=261403) says simple WebAssembly ran without a JIT in April 2024. A [September 2026 report](https://bugs.webkit.org/show_bug.cgi?id=324968) says iOS 27 does it on some web pages. Nothing on GC, or on apps. It doesn't change the verdict |
| "No demand" rests on finding none | **Fair, and it cuts both ways.** There are no outside users, so there is no demand on record for the two new phases either |
| Python, 60% | **I'd go lower, about 30%.** See below |

## Why not the two new phases

**They are new wishes in place of old ones.** The report's own arguments count against them:

- It says each phase carries two audits. Two new phases are four more.
- It says "a phase nobody can start isn't a phase". Then it says to ask three Python teams before starting.
- It says nobody has been asked. That is as true of these as of notebooks.

**The queue is already long** [V]. Phase 7's card has 14 items and Phase 8's has 26. Phase 7 also owes verdicts on 17 research proposals. The report adds files, arguments, standard input and JSONL at the front.

**"Work that waits"** is Phase 7's, as shown. It is a good idea and the strongest thing on the list. Decide it there.

**"Where AI teams already are"** joins two things that don't need each other, so the slower one holds the phase open.

- *Python.* [Monty](https://github.com/pydantic/monty) has about 10,400 stars [T], had 8.6 million downloads last month [V], and needs no Node. Cairn's own test has Monty at 95% and Cairn at 97% (`bench/models/README.md:118-121`), over a few attempts. That is a tie. Cairn's edge is refusing before the run, and nobody outside has said they want it.
- *A page in a chat.* Useful, and about the size of a task. The page would be plain HTML from a Cairn tool server. Put it with Phase 7's proposals and let it wait its turn.

## Is "no phases after 8" more honest?

Yes. The project has one person, little money and no outside users. It can't know what Phase 9 is, and 0096 already says work after v0.1 is scheduled "when a user or a measurement asks for it". A numbered phase says more than that.

It has one risk: things with no phase get forgotten. So the same change should give these a home:

| What | Where |
|---|---|
| Files, arguments, standard input | **The start of Phase 7.** The report is right, and it is its best point. Worth +2.0. Allow for a security review; "days" is hopeful |
| Numbers in typed arrays across an `extern` | Phase 8, beside packages |
| CSV for evals | Phase 7, where the spec has it |
| `ModelText`, and links in a model's text | Phase 6's known gaps |
| Jobs and late approvals (Q-3, R-2) | Stay in Phase 7, for a verdict |
| A page in a chat; Python calling the runner | New rows in `docs/research/README.md`, "To validate" |
| Bit operators, keyed cryptography, an outside attack | A "no date yet" line on the roadmap |

If files come into Phase 7, something should leave it. `cairn test --sim`, shadow replay and contracts are the first I would move.

## What would bring each back

- **Notebook:** people outside the project ask for something the playground can't do.
- **UI framework:** two real applications in Cairn repeat the same page code (0044's rule).
- **WebGPU:** someone's real program is held up by it.
- **Table type:** an eval or an application needs grouping that SQL and lists can't do.
- **Native apps:** Cairn has a host without JavaScript, and an app team asks.

## Does removing them break anything?

- **Promises:** none (`docs/promises.md`) [V].
- **Scripts:** none that I found. `scripts/check-audits.py` uses "9–13" only in its own test, and `scripts/build-site.py:713` reads only rows that start with a single number [V, by reading].
- **People:** I know of nobody counting on them. The one person who might mind is the maintainer. Phase 11's test is his own project, and he kept 10 and 13 once.

## The README row

It replaces line 205:

```
| After 8 | Nothing is planned | What comes next is chosen from what people using Cairn ask for. A notebook, a UI framework, WebGPU, a table type and native iOS and Android apps used to be listed here. The [roadmap](https://cairnlang.ing/roadmap/) says what would bring each one back |
```

The roadmap page has to carry that list in the same change.

## For the maintainer to decide

1. Reverse 0033's choice to keep Phases 10 and 13, and drop 9, 11 and 12 with them.
2. End the numbered phases at 8, or take the report's two.
3. Put files, arguments and standard input at the start of Phase 7, and say what leaves it.
4. In Phase 7: saved jobs and late approvals first, in place of durable runs by replay? That changes 0045.
5. The web view on phones: test it, or say it isn't tested.

## What I couldn't check

- GC WebAssembly inside an iOS app, on a device.
- A Cairn module in Chasm or WasmEdge. It would fail today on strings alone.
- The real `tiktoken` package. I read its types and ran a stand-in.
- The MCP Apps policy in a real client.
- Sources the report marks [S], apart from JetBrains: Pulley's speed, Kotlin's DataFrame, CSV import in eval tools, and the npm attacks of 2026.
- The sizes. They are the report's guesses and mine.
