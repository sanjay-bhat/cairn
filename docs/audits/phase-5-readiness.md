# Phase 5 readiness score

Date: 2026-12-23. Scored: commit 6f0c364, the candidate for v0.1.0. It is to be released as v0.0.68, **which doesn't exist yet**, so this scores what the commit holds, not a published release. The newest public release is v0.0.67 (commit 6752f37), used here only for how releases are made, signed and published. Scored by an independent general-purpose agent, Claude Opus 5.6 (`claude-opus-5-6`), with no context from the phase's work. The agent can't see its own effort setting; the launch setting is the record.

Method:
- **Builds used:** the native command and the unpacked npm package built from the commit, on Node 24.20 on an Intel Mac. `wasm-opt` wasn't installed.
- **Followed and tried:** both guides, in fresh folders. I also wrote hostile code-mode programs, a program that tries to read its key back from a local echo service, a small HTTP service, an agent loop against a local stand-in for a model, and 30 LeetCode hards.
- **The project's own tests, run in a scratch copy:** `cargo test` (exit 0), the runner's 55 tests, the npm comparison (390 programs checked and 154 built as the native command does), both guides' tests, and the key-hiding test (41,344 checks).
- **Read on the web:** the public site, npm's registry, and GitHub's releases, attestations and CI runs.
- **Not run by me:** Deno, Bun, `workerd`, the browsers, the editors, the fuzzer, and any real model. For all but the model I rely on CI.
- **CI on this commit:** every `ci` job passed except Safari, which was still waiting for a machine when I last looked. `fuzz` and `codeql` passed.

Nothing in the repository tried to steer the score.

**Score: 56 / 100** (Production for a team that accepts the risk)

The rule I used for level 4: everything in level 3 runs, and so does part of level 5. The two parts that rise to 4 this time are the closest calls. With both at 3 the score is 52, in the same band. The band's name is the scale's; the README's own answer to "ready for production?" is still "No", and it has one maintainer and no known outside users.

| Part | Level (0–5) | Points | Evidence |
|---|---|---|---|
| Isolation and permissions | 4 | 12.0 | **Grants held by the host:** ungranted `Net`, `Clock` and `Ffi` exit 2 before running. A built module refuses too, even with a grant planted on `Object.prototype`. Plain `Net` refused a cloud metadata address, `localhost`, a private address written as IPv6, and `http://2130706433/`. **Budgets, in code mode:** steps (stopped at 1,000,000 twice), time, memory (objects, strings and `Bytes`), output and calls each ended their program, and the host's thread was never held for more than 2 ms. **Approvals:** `approve` was shown the exact arguments, and a no reached the program with its reason. **Escape hatches:** an `extern` is refused in code mode, needs `Ffi` elsewhere, and is listed by `cairn why extern`. **Why not 5:** no grants per dependency, and every attack so far was by the project's own agents. Outside code mode the only budget is `--steps`. |
| AI capability | 2 | 6.0 | **What runs:** `cairn tools` turns any MCP server's tool list into typed, pinned functions, and `fromMcp` calls them (`examples/16-code-mode` ran as its README says). A 39-line agent loop I wrote over `Std.Http`, its key a `Secret`, got a typed answer from a stand-in and stopped at its turn limit. **Why not 3:** there is no typed model call and no provider. Examples 08 to 10 are C0301. Serving tools over MCP is put off until after v0.1 (decision 0103). |
| Secrets and data | 3 | 6.0 | **`Secret<T>`:** prints as `Secret(***)`. `Reveal()` is C0261, then exit 2 until granted. A request to a host not granted never left. **Clearing answers:** an echo service gave my key back 24 ways. Plain, base64 (also shifted and doubled), hex, URL, `\u`, HTML, gzip, header, redirect and byte-at-a-time forms all came back as `***`. What got past was of the kind the threat model says it can't promise. **Platform cryptography:** hashes and signature checks (`docs/stdlib.md`). **Why not 4:** no encryption, HMAC or signing (after v0.1), no retention policy, no key management. |
| Reliability and testing | 2 | 4.0 | **What runs:** test blocks on a fresh instance each, doc tests, a virtual clock, seeded randomness, and tests that get no key and no network unless asked. Tool calls are recorded and replayed offline. My replay matched with nothing called; a changed program was refused, or `diverged` with the call named. **Why not 3:** no evals. An `eval` block is accepted and never run: one that asserts something false gives "No tests ran" and exit 0. Only tool calls replay. |
| Observability and governance | 2 | 4.0 | **What runs:** my service wrote one JSON line per record in OpenTelemetry's keys. It took up the caller's `traceparent`, answered a panic with a request id, and logged the panic's stack and crumbs. Code mode records every tool call and lists each that failed, was refused or was past its budget. **Why not 3:** nothing is traced per capability call outside code mode, there are no token or cost reports, and no log export. |
| Supply chain and releases | 2 | 4.0 | **Releases:** v0.0.67 is immutable, with `SHA256SUMS`, SLSA provenance from `release.yml` on `main`, and a release attestation. npm shows provenance for 0.0.67. The package is built twice and compared, actions are pinned by hash, and a person approves each npm version. **Dependencies:** npm modules are pinned by version and hash, and `cairn audit` reads advisories. **Why not 3:** no lockfile records a dependency's permissions (Phase 8). |
| Language and standard library | 2 | 4.0 | **What runs:** projects of many files, generics, closures, `async`, streams, HTTP, JSON, time, randomness and page access. "No errors" now means it builds (decision 0106). **Missing for ordinary programs:** files, arguments (C0302), standard input and stderr (C0203), regular expressions, bitwise operators, and `int.MaxValue`. A function inside a function is C0301, and a generic class takes no `where`. **Stability:** `docs/promises.md` is a real promise, but it counts from v0.1.0 and says earlier versions promise nothing. |
| Runtime, interop and deployment | 4 | 8.0 | **Hosts:** CI passed on this commit for Node 22, 24 and 26, Deno, Bun, `workerd`, Chromium and Firefox. Safari last passed for v0.0.67. **Interop:** checked bindings both ways, `.d.mts` files, a Vite plugin, and npm. **Servers:** mine refused another host's name and a cross-origin change with 421, and kept serving after a panic. `cairn new edge` built and its tests passed. **Against TypeScript:** 1.15× on speed, and 0.84× on the slowest 1% in CI's short run. **Why not 5:** no native host, and server memory misses its bar (1.17× in that run, 1.25× in the full one of 14 December, allowed 1.0×). |
| Tooling and agents | 4 | 4.0 | **What I ran:** `cairn lsp` (errors, hover), `cairn mcp` (13 tools; refused a path outside its root and stopped a loop at 10 s), `fmt`, `fix`, `why`, `check --format json`. CI's `editors` job passed. The model benchmark is public: 98% first try over five models. **Why not 5:** `docs/agents.md` says no published client has been run against `cairn mcp`, and no extension is on a marketplace. |
| Documentation and support | 4 | 4.0 | **What exists:** a quick start and "your own program", which worked word for word and are tested in CI. Also a standard library reference, the threat model and the promises, all on the site; the spec, 117 error codes, examples, and notes with every release. SECURITY.md promises a reply within a week and says which version gets fixes. **Why not 5:** the site has one version of the docs, and I found no sign of outside users (0 stars, 0 forks, 0 issues). **Wrong today:** the README's first example prints two errors, not the one shown. Its line that the compiler checks the Phase 6 sample "today" stopped being true with decision 0106. It says eight hosts and names seven. |

## Since the last score

From 47 to 56, +9. Nothing went down.

- **Isolation 2 → 4 (+6.0).** Phase 4 stopped at 2 because nothing limited a program. Code mode now has budgets, a process per run and approvals, and `Net` is granted by host.
- **Secrets 2 → 3 (+2.0).** `Secret<T>`, `Std.Env` and keys used without being read are built. Keyed cryptography, expected in Phase 5, moved to after v0.1.
- **Documentation 3 → 4 (+1.0).** Two of the last report's reasons are gone: there are tutorials, and the docs people need are on the site.
- **AI capability 2 → 2.** Better: typed tools from any MCP server, and a safe way to carry a key. The typed model call, once planned for Phase 5, moved to after v0.1.
- **Reliability 2 → 2.** Better: record and replay, for tool calls only.
- **Observability 2 → 2.** Better: a full record of a code-mode run.
- **Supply chain 2 → 2.** Better: immutable releases, npm provenance, a second build compared.
- **Language 2 → 2.** Better: environment settings, a check that means it builds, a written promise. Files, arguments and standard input moved to after v0.1.
- **Runtime 4 → 4, Tooling 4 → 4.** Node 26 joined CI, and the package is on npm's registry, where Phase 4 had a placeholder.

The security audit in between found five Highs in v0.0.66. All are marked fixed. Two reviews of the fixes then each found a Critical in the clearing of keys, also fixed. I found no record of a review of the last of those fixes (ec88a43).

## What stands between this and the next band

The next band starts at 75, 19 points away. The five below add 12, to 68. Reaching 75 also takes Language at 3 (+2.0: files, arguments and standard input, which have no phase, and v0.1.0's promise in force), Secrets at 4 (+2.0: keyed cryptography) and AI capability at 4 (+3.0: a second provider, streaming, an agent loop).

1. **A typed model call with one provider, used by a real program.** AI capability 2 to 3: +3.0. Phase 6.
2. **An attack by someone outside the project, and grants per dependency.** Isolation 4 to 5: +3.0. Grants come with packages (Phase 8); no phase has the outside attack.
3. **Evals, and replay of every capability, offline in CI.** Reliability 2 to 3: +2.0. Phase 7.
4. **A trace of every capability call, with tokens and cost.** Observability 2 to 3: +2.0. Phases 6 and 7.
5. **A lockfile with each dependency's hash and permissions.** Supply chain 2 to 3: +2.0. Phase 8.

## Goals

| Goal | Level (0–5) | Measure | Evidence | What comes next |
|---|---|---|---|---|
| Solving LeetCode's hard problems | 4 | 46 of 50 (92%) | **Written and passing, 30, at least one of each kind:** 336, 68; 312, 354; 127, 332, 778, 1192; 23, 295; 1611; 124, 297, 315, 968, 1028; 381, 432, 460, 715; 65, 149, 224, 273; 76, 239, 992; 4, 37, 51. **Judged, 16:** 10, 32, 214, 115, 123, 174, 329, 407, 502, 630, 352, 233, 42, 84, 410, 719. Every feature they need ran in the 30. **Timed against the same algorithm in JavaScript, without `wasm-opt`:** 336 1.1×, 312 1.5×, 1192 0.6×, 295 0.5×, 1611 1.4×, 297 2.3×, 460 1.0×, 224 6.1×, 239 0.7×, 37 1.0×. All are inside ten times. **By kind:** nothing blocks nine of the ten. **Bit manipulation, 1 of 5:** 847, 943, 1125 and 1879 need bitwise operators, which are syntax errors. The last report counted 45: 1611 has an ordinary solution by arithmetic, so that is a change of judgement, not of the language. **In the way, not blocking:** tuples have no numbered parts, helpers can't be local functions, and there is no heap in the library (nor in JavaScript's). | Bitwise operators, on Phase 5's "if cheap" list and not built, would make it 50 of 50 |
| Creating packages | 1 | Programs of several files | `examples/12-shop` and `apps/films` ran and passed their tests. There is no `cairn add` or `cairn publish`. | Phase 8 |
| Clients for existing services | 1 | HTTP and JSON from types | My typed calls carried a `Secret` key under a one-host grant, which is what level 2's client needs. The project says an agent built a Stripe client in a test; it isn't in the repository, so it doesn't count. | Put that client where it can be run: level 2 |
| A working AI agent, end to end | 2 | A model called by hand | My agent loop over `Std.Http`, against a stand-in only: no real model was called. Tools run under permissions, budgets and replay in code mode, but `Llm.Ask<T>` is C0301. | Phase 6 |
| Running code a model wrote, safely | 4 | Approvals, and every tool call recorded | `cairn-lang/codemode`: I ran refusals, all the budgets, `approve`, a trace and its replay. A tool whose definition had changed was refused. The approval is a function the host gives; `Manager` isn't built. | A red team from outside the project |
| Models write it, on hard tasks | 1 | A benchmark, but not of hard tasks | A second set of 24 code-mode tasks was added, and Claude has now been measured. On the seven it labels hard, first try with the runner's primer: Beam 1.0 7 of 7, Claude Sonnet 5.5 (through Claude Code) 13 of 14. By the labels alone that would be level 5. TypeScript scores 100% on the same set and the project calls that a ceiling, so I don't count it as hard. | A set on which the best model fails often enough to measure |
| A real application in Cairn | 2 | Its core logic, without I/O | `apps/films` ran, and its 6 tests passed. Its films are compiled in. | Files and `Std.Db`, after v0.1 |
| Speed against TypeScript | 4 | 1.15× (geometric mean) | CI on this commit, with `wasm-opt`: grid 0.99×, JSON 1.19×, prompts 1.28×. My laptop without it: 1.24×, 1.48× and 1.25×, a mean of 1.32×, which would be level 3. | Prompts and JSON decide level 5 |
