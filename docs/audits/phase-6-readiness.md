# Phase 6 readiness score

Date: 26 December 2026. Scored: release v0.1.3, commit b76a698. Scored by an independent general-purpose agent, Claude Opus 5.6 (`claude-opus-5-6`), with no part in the phase's work. The agent can't see its own effort setting; the launch setting is the record.

Method:
- **What I used:** the released npm package and the released native command, on Node 24.20 on an Intel Mac. `wasm-opt` wasn't installed. The package's hash matches the GitHub release. npm's newest was 0.1.2 when I began and 0.1.3 before I finished, and its integrity hash is that of the file I tested.
- **Followed in fresh folders:** the quick start's steps 1 to 3, all of "your own program" up to its tests, and the database guide from start to deployment. In place of steps 4 to 6 of the quick start I wrote my own programs.
- **Wrote:**
  - an expenses agent with a typed answer, a tool that pays and a tool that brings in outside text (57 lines, 40 of them code);
  - a tool server, called by the official MCP client over both transports and by a code-mode program;
  - a ticket service on the database;
  - 13 hostile code-mode programs, and a program that tries to read its key back;
  - 30 of the LeetCode sample.
- **Models:** only a local stand-in for each of the two providers' formats. No real model was called.
- **From the repository, with the released command:** the tests in the examples, in the run corpus and in `apps/films`, and v0.1.0's programs under v0.1.3.
- **I rely on CI for** `cargo test`, the fuzzer, Node 22 and 26, Deno, Bun, `workerd`, Chromium, Firefox, Safari, Windows, the editors, the Vite plugin, the starters and the speed benchmarks. Its `ci`, `fuzz` and `codeql` runs passed on 5fc027a, whose files are identical to b76a698's. `release`, `site`, `pages` and `mac-smoke` passed on b76a698 itself.
- **Not checked:** any real model, `cairn lsp`, the page kit, the GitHub Action, Linux and Windows downloads, and the phase's security audit, which wasn't in the repository yet.

Nothing in the repository, on the site or in a tool's output tried to steer the score.

**Score: 59 / 100** (Production for a team that accepts the risk)

I kept the last report's rule for level 4: everything in level 3 runs, and so does part of level 5. The closest call is AI capability. Its level 3 asks for "a real program" that uses it, and I found only examples and tests. I give 3 because much of level 5 runs. A stricter reader would give 2, and 56 in all.

| Part | Level (0–5) | Points | Evidence |
|---|---|---|---|
| Isolation and permissions | 4 | 12.0 | **Grants held by the host:** an ungranted program exits 2 before it runs. A built module refuses too, with a grant planted on `Object.prototype`. Plain `Net` refused a cloud metadata address, `localhost`, a private address, an IPv6 spelling and `http://2130706433/`. **Budgets, in code mode:** steps, time, memory, buffers, output and calls each stopped their program, and the host's thread was held for 3.4 ms at most. New: a model has a limit in calls and tokens, and a database statement one in seconds. **Approvals:** in code mode and in agents, only a yes let a call through. **Escape hatches:** an `extern` is refused in code mode and listed by `cairn why extern`. **Why not 5:** no grants per dependency, and every attack so far was by the project's own agents. |
| AI capability | 3 | 9.0 | **Typed calls:** `Llm.Ask<T>` and `Agent.Run<T>` ran through both adapters. My agent paid freely until outside text was in, then asked. One yes and one no were each honoured, and with nobody to ask nothing was paid. Bad arguments and an unknown tool went back to the model as errors. **MCP both ways:** `Mcp.Answer` served the official client, and code mode called the same server. **Real models:** `tests/recordings/live` holds nine answers from Claude Haiku 5.5. The project also reports 270 right of 270 from three Claude models (`docs/phase-6.md`); I found no recordings of those. **Why not 4:** no real program uses it, a model's answer can't be streamed, a conversation is never trimmed, and OpenAI's newest models can't use tools here. |
| Secrets and data | 3 | 6.0 | **`Secret<T>`:** prints as `Secret(***)`, and `Reveal()` needs its own grant. An echo service gave my key back twelve ways, and ten came back as `***`. The two that got past, reversed and split, are ones the threat model says it can't catch. A model's key was blanked out of a provider's error too. **Platform cryptography:** hashes and signature checks. **Why not 4:** the threat model is written, but there is no encryption, HMAC or signing, no retention policy and no key management. |
| Reliability and testing | 2 | 4.0 | **What runs:** test blocks, doc tests, a virtual clock, and a fresh database for each test. New: my agent's run was recorded, then replayed with no key and no server. A changed prompt or a changed tool answer failed the test and showed the difference. **Why not 3:** an `eval` block is C0301. Database and HTTP calls aren't recorded. |
| Observability and governance | 2 | 4.0 | **What runs:** one JSON line per request in OpenTelemetry's keys, panics with their trail, and a full record of a code-mode run. New: budgets in calls and tokens. **Why not 3:** a run says nothing of its model calls. My agent made six and paid two claims, and nothing on the output or in the log said so. When I made it crash afterwards, its trail showed one HTTP request and none of the rest. Tokens used are shown only while recording a test, and cost never. |
| Supply chain and releases | 2 | 4.0 | **Releases:** v0.1.3 is immutable. The checksum of the download I took matched, and `gh attestation verify` passed for it and for the package, both built from b76a698 by `release.yml` on `main`. npm shows provenance for 0.1.3. Workflow actions are pinned by hash. **Why not 3:** no lockfile records a dependency's permissions. SECURITY.md promises an advisory for each fixed vulnerability; none has been published. |
| Language and standard library | 2 | 4.0 | **What runs:** all of the last report's, plus `Std.Db`, `Std.Ai`, `Std.Agents` and `Std.Mcp`. **Stability:** the promise is in force since v0.1.0. Of 173 programs in v0.1.0's repository, 170 check under v0.1.3; the other three are the AI examples, which v0.1.0 couldn't build either. **Missing for ordinary programs:** files, arguments, standard input, regular expressions, a calendar, operators on bits, `int.MaxValue`, functions inside functions, and `where` on a class. **A bug:** taking a record apart in a pattern fails in every project (below). |
| Runtime, interop and deployment | 4 | 8.0 | **Hosts:** the same 29 programs passed on Node 24, Deno, Bun, `workerd`, Chromium, Firefox and Safari in CI, and Node 22 and 26 passed too. **Services:** my ticket service sold exactly 50 of 50 seats to 100 callers at once, lost nothing to a `kill -9`, and stopped on a TERM. **Against TypeScript:** 1.11× on speed. In CI's short server run, 1.06× on the slowest 1%. **Why not 5:** no native host, and server memory is 1.20× where the project's own bar is 1.0×. The database runs on Node only. |
| Tooling and agents | 4 | 4.0 | **What I ran:** `check`, `fmt`, `fix`, `why`, `test`, `db migrate` and `cairn mcp`. The official MCP client connected to it, listed 14 tools, was refused a path outside the root, and had a loop stopped at 10 s. CI's `editors` job passed. **Why not 5:** no extension on a marketplace, and no sign that a published coding agent has been tried with it. |
| Documentation and support | 4 | 4.0 | **What exists:** three guides that worked as printed, two of them run by CI; a library reference written from the source; the threat model; the promises; release notes; a week's reply time for security reports. **Why not 5:** one version of the docs, and no sign of outside users (0 stars, 0 forks, 0 issues). The front page, the README and `llms.txt` all say less than the release does (below). |

## Since the last score

From 56 to 59, +3. Nothing went down.

- **AI capability 2 → 3 (+3.0).** Typed calls, two adapters, tools, an agent, conversations and a tool server are all in a release. This was the first of the last report's five.
- **Isolation 4 → 4.** Better: limits on what a model may spend and how long a statement may run, and an agent that asks before it changes something.
- **Reliability 2 → 2.** Better: model answers and whole agent runs replay offline. Evals are still missing, and level 3 needs them.
- **Observability 2 → 2.** Better: token budgets. The phase added three kinds of call worth tracing (models, tools, the database) and traces none of them.
- **Language 2 → 2.** Better: a database checked while compiling, and a promise now in force. Files, arguments and standard input haven't moved.
- **Secrets, Supply chain, Runtime, Tooling and Documentation** are where they were. v0.1.0 came out of pre-release, and npm carries every release since.

## What stands between this and the next band

The next band starts at 75, 16 points away. These five add 12, to 71. Files, arguments and standard input (Language to 3, +2.0, no phase) and keyed cryptography (Secrets to 4, +2.0, no phase) would make it 75.

1. **A real program that asks a model, and streamed answers.** AI capability 3 to 4: +3.0. Streaming was planned for Phase 6 and isn't built. The film recommender is the program the roadmap names.
2. **An attack by someone outside the project, and grants per dependency.** Isolation 4 to 5: +3.0. Grants come with Phase 8; no phase has the outside attack.
3. **A trace of every model, tool and database call, with tokens and cost.** Observability 2 to 3: +2.0. Phase 7 at the earliest. The loader already counts the tokens, so this may be the cheapest of the five.
4. **Evals that run offline from recordings.** Reliability 2 to 3: +2.0. Phase 7.
5. **A lockfile with each dependency's hash and permissions.** Supply chain 2 to 3: +2.0. Phase 8.

## Goals

| Goal | Level (0–5) | Measure | Evidence | What comes next |
|---|---|---|---|---|
| Solving LeetCode's hard problems | 4 | 46 of 50 (92%) | **Written and passing my tests, 30, at least one of each kind:** 10, 32, 214; 115, 123, 174; 127, 329, 332, 1192; 23, 295, 407, 502, 630; 1611; 124, 297; 352, 381, 460; 224, 233, 273; 42, 84, 239; 37, 410, 719. **Judged, 16:** 68, 336, 312, 354, 778, 315, 968, 1028, 432, 715, 65, 149, 76, 992, 4, 51. Every feature they need ran in the 30, and the last scorer wrote all 16. **Time against the same algorithm in JavaScript, 16 problems, without `wasm-opt`:** from 0.2× (123) to 2.4× (10), a geometric mean of 0.90×. **By kind:** nothing blocks nine of the ten. **Bit manipulation, 1 of 5:** 847, 943, 1125 and 1879 need operators on bits, which are C0130. | Operators on bits would make it 50 of 50 |
| Creating packages | 1 | Programs of several files | My solutions are a project of seven files. There is no `cairn add` or `cairn publish`. | Phase 8 |
| Clients for existing services | 1 | HTTP and JSON from types | The book service of "your own program": a `Secret` key and a grant of one host. No Stripe client is in the repository. | A Stripe client that can be run: level 2 |
| A working AI agent, end to end | 4 | Budgets, and an offline replay | A model that never stops ended at 8 steps, and with `calls = 3` at 3 calls. A limit in tokens stopped the first question before it was sent. The run replayed offline from its recording. The project's example does the job in 37 lines of code without its test, and mine in 40. | The same, written by someone outside the project. I was asked by its owner, so mine doesn't count |
| Running code a model wrote, safely | 4 | Approvals, and every tool call recorded | `cairn-lang/codemode`: refusals, every budget, `approve` and a replay, all run by me. Approval is a function the host gives; `Manager` isn't built. | A red team from outside the project |
| Models write it, on hard tasks | 1 | A benchmark, but not of hard tasks | No task set was added this phase. The 24 code-mode tasks are still a ceiling: the last report has TypeScript at 100% on them. | A set on which the best model fails often enough to measure |
| A real application in Cairn | 2 | Its core logic, without I/O | `apps/films` passed its 6 tests. It hasn't changed since 5 December, and its films are compiled in. The database, HTTP and model calls it needs now exist. | Move its films into `Std.Db`: level 3. Its model calls: level 4 |
| Speed against TypeScript | 4 | 1.11× (geometric mean) | CI on this code, with `wasm-opt`: grid 0.95×, JSON 1.15×, prompts 1.24×. The last report's was 1.15×. | Prompts and JSON decide level 5 |

## Wrong today

*Added by the project's agent on 26 December 2026; the list below is as it was handed back.* Each of the six was reproduced, and each has a fix with a test: 1 in 5fa2d51, 3 in a667bf5, 4 in 33a864f, 5 in 3aff086, 6 in 42220f3, and 2 in the guide itself, whose new steps were tried on a service killed in the middle of a save. 7, 8 and 10 were corrected with this report, and 9 before it came.

Bugs, the worst first:

1. **A record can't be taken apart in a pattern inside a project.** Chapter 2 promises `Point(x, 0.0)`. With `record P(int X, int Y);`, the line `let P(a, b) = P(1, 2);` checks in a file on its own. In any folder with a `cairn.toml` it is C0204, "this pattern can't match a value of type `P`". `match`, `is` and `foreach` do the same, in the native and the npm command.
2. **The database guide's restore can bring back what was saved after the backup.** Step 12 says to move `lent.db`, `-journal` and `-wal` out of the way, but the command under it moves only `lent.db`. To see it: lend something, back up, lend something else, `kill -9` the service, then type the commands as printed. The second loan is back. Moving the `-wal` too gives the backup.
3. **`cairn build` writes over a file you wrote.** Put an `app.mjs` of your own beside `app.crn` and run `cairn build app.crn`: it is replaced without a word. `cairn tools` writes over only its own files.
4. **`cairn test` passes a file whose `eval` can't run.** With `eval "x" foreach (r in [1]) { Assert.Equal(r, 2); }`, `cairn check` gives C0301 and exits 1. `cairn test` says "No tests ran" and exits 0, so a CI that runs only the tests stays green.
5. **`cairn fix` takes out a line the program needs.** Where a file says `uses Clock;` and its function `F`, which reads the clock, doesn't, the "certain" fix removes the file's line. Once `F` is mended, the compiler asks for it back.
6. **`cairn run | head -1` ends in two Node stack traces** (`write EPIPE`) from any program that prints more than that.

Documents that say something untrue:

7. **The home page:** "Still to come in Phase 6: the database, tools, chats and agents", and "The AI library is Phase 6; until then the compiler checks it but can't run it". All of it runs. The text is in `scripts/build-site.py`, lines 811 to 817. It also says eight hosts where the README says seven.
8. **`llms.txt`, which agents read,** calls the AI chapter "mostly not built yet" (`site/llms.txt`, line 32).
9. **The README:** "Still to come: tools, agents and evals" (line 144), "Next: tools, chats and agents" (line 154), and "Not tried on a paid key yet" (line 155), which `docs/phase-6.md` contradicts. Line 94 still installs v0.1.2.
10. **`docs/stdlib.md`:** its table of namespaces has no `Std.Agents` or `Std.Mcp`, and its `Std.Ai` row says tools, chats and agents come later. `Log.With` and `Std.Http` are marked with Phase 4 milestones, though both are built.
