# Phase 7 readiness score

Date: 29 December 2026. Scored: release v0.1.9, commit c3f3921. Scored by an independent general-purpose agent, Claude Opus 5.6 (`claude-opus-5-6`), launched at effort `xhigh`, with no part in the phase's work. The agent can't see its own effort setting; the launch setting is the record.

Method:

- **What I used:** `cairn-lang` 0.1.9 from npm, on Node 24.20 on an Intel Mac. npm's registry signature and its provenance attestation both verified. For the commands that package doesn't have (`why`, `cairn mcp`), I used a debug build of bf5ab0e, a later commit. I didn't download the released native command.
- **Followed in fresh folders:** the quick start's steps 1 to 3, "your own program" steps 1 to 6, and the database guide's steps 1 to 7 with its backup and query-plan commands. All of it printed what the pages say. I also restored a backup after a `kill -9`, and started a built service as the deployment page describes, in commands of my own.
- **Wrote:**
  - a help-desk agent: a database whose rows have owners, two tools, approval, a typed answer, a page that streams, tests from recordings, a hostile test and an eval;
  - a tool server over MCP, called by a code-mode program;
  - a program that reads a 200,000-line log from a file or from piped input, with options;
  - programs that try to leave their folder, reach private addresses, read a key back and run past a budget;
  - 19 of the LeetCode sample, 16 of which the last scorer only judged.
- **Ran:** the film application's checks, 43 tests, evals and page, under 0.1.9; and programs from v0.1.0 to v0.1.9 under 0.1.9.
- **Models:** only a local stand-in for each of the two providers' formats. No real model was called.
- **I rely on CI for** `cargo test`, the fuzzer, Node 22 and 26, Deno, Bun, `workerd`, Chromium, Firefox, Safari, Windows, the editors and the native builds. `ci`, `fuzz` and `codeql` passed on 098ba47, the phase branch's commit that the release merged. `release`, `site`, `pages` and `codeql` passed on c3f3921. `mac-smoke` was still queued there when I looked.
- **Not checked:** any real model, `cairn lsp`, the page kit, the GitHub Action, the native downloads, and the phase's security audit, which I haven't seen.

`docs/phase-7.md` predicts 68 "if the next scorer agrees with the last". I read that before I scored. I set each level from its description and from what I ran, and the total came out the same.

**Score: 68 / 100** (Production for a team that accepts the risk)

I kept the earlier reports' rule for level 4: everything in level 3 runs, and so does part of level 5. Two levels are close calls, and a stricter reader would give 64 in all:

- **Observability, 3.** The level asks for "every capability call". A call to the project's own JavaScript isn't in the trace, and the decision record says so.
- **Language, 3.** The level asks for a library that "covers ordinary programs". This one has no calendar and no regular expressions.

| Part | Level (0–5) | Points | Evidence |
|---|---|---|---|
| Isolation and permissions | 4 | 12.0 | **Grants held by the host:** an ungranted program exits 2 before it runs, and so does the built module. `Net` refused a cloud metadata address, `localhost`, a private address and the IPv6, decimal and hex spellings I tried. **New, files:** a grant of one folder refused `..`, links out, absolute paths, `.env`, an ungranted write and a write to `cairn.toml`. **Budgets, in code mode:** steps, memory, output and calls each stopped their program. **Approvals:** in code mode only `true` let a call through, and in my agent only a yes did. **Why not 5:** no grants per dependency, and nobody outside the project has attacked it. |
| AI capability | 4 | 12.0 | **A real program:** the film application (22 files, its own public repository and site) asks a model, runs tools and streams its answer; I ran it against the stand-in. **Several formats:** my agent ran unchanged through the Anthropic and the OpenAI adapter. **Streaming, MCP both ways and an agent loop** all ran: a loop stopped at 8 steps, and wrong arguments, an unknown tool and another customer's order each went back to the model as errors. A code-mode program called the tool server I had written in Cairn, and was refused the tool I hadn't granted. **Why not 5:** no application by anybody else uses it, OpenAI's Responses API isn't supported, and a long conversation is never trimmed. |
| Secrets and data | 3 | 6.0 | **`Secret<T>`:** prints as `Secret(***)`, and is refused in a log and in JSON when compiling. An echo service gave my key back seven ways; six came back as `***`. The one that got past, reversed, is of the kind the threat model says the host can't catch. **Platform cryptography:** hashes and signature checks. **Data:** a table can say whose its rows are, and my agent couldn't read another customer's. **Why not 4:** the threat model is written, but there is no encryption, HMAC or signing, no retention policy and no key management. |
| Reliability and testing | 3 | 6.0 | **Evals:** mine scored 0.86 against the stand-in, then the same from its recording with no key, no server and no cost. A changed prompt failed as "not measured". The film application's scored 0.998 over 40 recorded rows. **Record and replay:** my agent's run replayed offline, and a changed prompt failed and showed the difference. **`[Hostile]`:** 500 runs of a model that has been taken over made 3,795 tool calls and found nothing in my tools. In a tool I had made careless, it found the hole and cut it to one call. **Why not 4:** HTTP calls can't be recorded, there are no injected faults, no property tests outside `[Hostile]`, and a run can't resume from its trace. |
| Observability and governance | 3 | 6.0 | **Traces:** `--trace` wrote a line for each model, tool, database, file and web call, with what it was made for, its time and how it ended. **Costs:** tokens and dollars per call and in total. Neither the key nor the prompt was in it. **Budgets:** in calls and tokens, per model. A served request's trace carries the id its log lines have. **Why not 4:** `Manager` isn't built, and the trace doesn't say that a person approved a call, or who. A model's budget is for a server's whole life, with none per request or per tenant. The project's own JavaScript isn't traced. |
| Supply chain and releases | 2 | 4.0 | **Releases:** v0.1.2 to v0.1.9 are immutable, with checksums and native builds for three systems. npm shows provenance for 0.1.9. Pinned npm modules have hashes. **Advisories:** six were published on 29 December, three of them High; the last report found none. **Why not 3:** no lockfile records a dependency's permissions, because there are no packages. |
| Language and standard library | 3 | 6.0 | **Ordinary programs:** files, arguments and piped input run. My log program read 200,000 lines (15 MB) in 1.0 s, refused an unknown option, and ended quietly under `head -1`. **Stability:** the promise has been in force since v0.1.0, and older releases' programs still pass under 0.1.9. **Why not 4:** no regular expressions, calendar, error output, operators on bits, `int.MaxValue`, filled lists, or functions inside functions. New library methods wait for 0.2, because adding one can break a program. |
| Runtime, interop and deployment | 4 | 8.0 | **Hosts:** CI passed on Node 22, 24 and 26, Deno, Bun, `workerd`, Chromium, Firefox and Safari. The edge starter checked and passed its tests. **A service:** 100 callers after one item gave one 200 and 99 refusals; a `kill -9` lost nothing; a TERM exits 0. **Against TypeScript:** 0.99× on speed in CI. **Why not 5:** no native host. The server's last committed measurement, of 14 December, is 1.25× TypeScript's memory and 1.22× on the slowest 1%, where the bar for each is 1.0×. The database runs on Node only. |
| Tooling and agents | 4 | 4.0 | **What I ran:** `check`, `test`, `eval`, `db migrate`, `db backup` and `db plans` from the package, and `why` and `cairn mcp` from the debug build: 14 tools, and an endless loop stopped at 10 s. CI's `editors` job passed. **A public benchmark:** five open-weight models, 98% right first time, on tasks that aren't hard. **Why not 5:** no extension on a marketplace, and the npm package has no language server, `cairn mcp`, `fix` or `why`. |
| Documentation and support | 4 | 4.0 | **What exists:** three guides, printed right in every part I followed, a one-page language guide for TypeScript and C# readers, a library reference, the threat model, the promises, release notes, and a security policy that has now been used. **Why not 5:** I found one version of the docs, and no sign of outside users (1 star, 0 forks). The front page and the README are again behind the release (below). |

## Since the last score

From 59 to 68, +9. No level went down.

- **AI capability 3 → 4 (+3.0).** A real program uses it, and answers stream. These were the first of the last report's five.
- **Reliability 2 → 3 (+2.0).** Evals run, and run offline from recordings.
- **Observability 2 → 3 (+2.0).** A run now says what it called, what that cost and what led to what.
- **Language 2 → 3 (+2.0).** Files, arguments and piped input.
- **Supply chain 2 → 2.** Better: the advisories SECURITY.md promised are published.
- **Isolation, Secrets, Runtime, Tooling and Documentation** are where they were. Files opened a new way out of the sandbox, and it held against what I tried.

One thing is worse without costing a level: **three of the six advisories are High, and all three are flaws in earlier 0.1.x releases** (up to 0.1.3, 0.1.3 alone, and up to 0.1.6). The README still tells people to install v0.1.3, which all three affect.

## What stands between this and the next band

The next band starts at 75, 7 points away. These five add 12, to 80. Packages alone don't reach it.

1. **An attack by someone outside the project, and grants per dependency.** Isolation 4 to 5: +3.0. Grants come with Phase 8. No phase has the outside attack; the road to 1.0 asks for two audits in a row with no new High, but not for an outsider.
2. **Applications by other people.** AI capability 4 to 5: +3.0. Step 3 of the road to 1.0 names people outside the project, with no phase or plan for finding them. OpenAI's Responses API, which their applications may need, is Phase 8.
3. **A lockfile with each dependency's hash and permissions.** Supply chain 2 to 3: +2.0. Phase 8.
4. **Encryption, HMAC and signing with a `Secret` key, and a rule for how long data is kept.** Secrets 3 to 4: +2.0. No phase. It needs no packages and nobody else, so it may be the cheapest of the five.
5. **A model budget per request or per tenant, and approvals written in the trace.** Observability 3 to 4: +2.0. No phase has either. Phase 9 has approvals that arrive days later, and `Manager` waits until somebody asks.

Also worth 2 points each: recorded HTTP calls with property tests or injected faults (Reliability to 4, no phase), and a native host with the server's memory at TypeScript's (Runtime to 5; the memory is Phase 8, the host has no phase).

## Goals

| Goal | Level (0–5) | Measure | Evidence | What comes next |
|---|---|---|---|---|
| Solving LeetCode's hard problems | 4 | 46 of 50 (92%) | **Written and passing my tests, 19, at least one of each kind:** 68, 336; 312, 354; 778; 23, 295; 1611; 315, 968, 1028; 432, 715; 65, 149; 76, 992; 4, 51. **Judged, 27:** 10, 32, 214, 115, 123, 174, 127, 329, 332, 1192, 407, 502, 630, 124, 297, 352, 381, 460, 224, 233, 273, 42, 84, 239, 37, 410, 719. Every feature they need ran in the 19, and the last scorer wrote all 27. **Time against the same algorithm in JavaScript, 10 problems, without `wasm-opt`:** from 0.41× (149) to 2.50× (76), a geometric mean of 1.05×. **By kind:** nothing blocks nine of the ten. **Bit manipulation, 1 of 5:** 847, 943, 1125 and 1879 need operators on bits, which are C0130. | Operators on bits, "if a milestone ends early" in Phase 7, would make it 50 of 50 |
| Creating packages | 1 | Programs of several files | My solutions are a project of eight files, and the film application has 22. `cairn add` and `cairn publish` are unknown commands. | Phase 8 |
| Clients for existing services | 1 | HTTP and JSON from types | The book service of "your own program": a `Secret` key and a grant of one host. I found no Stripe client in the examples. | A Stripe client written by hand: level 2. Nothing it needs is missing |
| A working AI agent, end to end | 4 | Budgets, and an offline replay | A model that never stops ended at 8 steps. A budget in calls stopped the next question. The run replayed offline from its recording. | The same, in 50 lines, by someone outside the project. I was asked by its owner, so mine doesn't count |
| Running code a model wrote, safely | 4 | Approvals, and every tool call recorded | `cairn-lang/codemode`: refusals, budgets and `approve`, all run by me. Approval is a function the host gives; `Manager` isn't built. | A red team from outside the project |
| Models write it, on hard tasks | 1 | A benchmark, but not of hard tasks | The results are from 3 December: 30 tasks, 6 of them rated hard, 98% right first time. The site itself says harder tasks are next. | A set on which the best model fails often enough to measure |
| A real application in Cairn | 4 | Its model calls and tools run | Under 0.1.9 the film application checked, passed 43 tests, scored 0.998 on its evals, served its page, and answered a sentence with two tool calls, streamed and costed. Up from 2. `docs/phase-7.md` says nobody uses it yet. | Its owner uses it every day |
| Speed against TypeScript | 4 | 0.99× (geometric mean) | CI's page for this release, with `wasm-opt`: grid 0.73×, JSON 0.99×, prompts 1.35×. My own run of the npm package's build, which has no `wasm-opt`, on a busy laptop: 1.08×, 1.39× and 1.27×, a mean of 1.24×. The last report's was 1.11×. | Prompts alone decide level 5. The mean a user of the npm package gets isn't measured anywhere |

## Wrong today

Of the last report's six bugs, I retried four and all four are fixed: the record pattern in a project, `cairn build` over a file of yours, a broken `eval` under `cairn test`, and `head -1`. The guide's restore now moves the `-wal` file too; my own restore came back right, but no `-wal` was left to test it with. I didn't retry `cairn fix`.

Documents that say something untrue, the worst first:

1. **The README installs v0.1.3** (line 94). All three of the published High advisories affect that version. It also lacks files, traces and evals.
2. **The home page** calls files and evals "soon", shows "Phase 7 · 0 of 4", and lists files and arguments, traces and costs, evals and a real application as still to come. All of it runs. The text comes from `scripts/build-site.py`. The last report found the same fault for Phase 6.
3. **`llms.txt`, which agents read,** says evals aren't built (`site/llms.txt`, line 32).
4. **The README** puts "a reply that arrives as it is written" under Later (line 156). `Llm.Stream` and `chat.Stream` run.
5. **`docs/threat-model.md`'s introduction** says it covers Phase 5's first three milestones; it covers more.

Behaviour that surprised me, the worst first:

6. **A server whose model budget is spent answers 500 to everything that asks the model, until it is restarted.** `calls` in `cairn.toml` counts for the whole run, and a server is one run. The log does say why.
7. **`[0, ..xs]` is refused with "a range needs integers",** which sends a reader the wrong way. There is no list spread, and the message could say so.
8. **One wrong word on a class's field** (`let`) gave about twelve errors.
