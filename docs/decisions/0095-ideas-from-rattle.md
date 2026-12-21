# 0095: ten ideas from Rattle

- Status: accepted (v0)
- Date: 2026-12-21

## Context

Anthropic open-sourced Rattle on 17 December 2026: a Rust-like language whose functions carry contracts written in a proof assistant, AnTT, and which doesn't build until every contract is proved, down to the machine code. Its bet is that formal verification becomes affordable when models write most code, since the model can write the proof too and a small checker is all a person trusts. Its threat model is candid about the cost: "a contract can say less than it appears to, without any warning", so an agent needn't fake a proof to cheat, only water down what is proved.

The maintainer asked what Cairn can adopt. [Research P](../research/2026-12-21-rattle.md) read Rattle's guides, threat model and skill and a video about it, and proposed ten things; unlike the earlier reports it was written in the session working on Phase 5, not by an independent agent. Trying one of the threat model's points on Cairn found a gap: the compiler accepts a right-to-left override (U+202E) in a comment without a word, so source can read unlike how it compiles. The second review of milestone 1, the same day, found tag characters passing from a server's tool list into what a model is shown, and four ways to fool the benchmark's judges, all of them a regex over text standing in for a boundary.

## Decision

All ten adopted, by the maintainer on 21 December 2026. Each lands where it fits:

| | Adopted | Where |
|---|---|---|
| P-1 | **A threat model for code mode** (`docs/threat-model.md`): what a run guarantees, the adversary, what is trusted, what isn't claimed (time and memory inline, the standard library's own loops, which `--steps` doesn't count), known holes, and how it has been tested, with the count of each attack campaign | Milestone 1, before its pull request |
| P-2 | **The adversary and the promise named**: the model's program and its own `uses` are untrusted; the host's grant is the promise, and a model can't water it down, since a `uses` wider than the grant is refused | The spec's code-mode section in milestone 1; the site with the AI preview |
| P-3 | **Every reviewer's attack kept as a regression test** of the runner or the benchmark's judges, and each campaign's count recorded in the threat model | Milestone 1, starting with its two reviews' attacks |
| P-4 | **The promise rests on the small check**: the loader's check of each call against the grant, not the compiler's reach report, which is a convenience that may miss a call; a test holds a run when reach misses one | Milestone 1 |
| P-5 | **Never pass by weakening**: agents are told never to get a pass by widening a `uses`, deleting a test or loosening an `Assert`, and to say what fails instead (`cairn init --agent`, the `cairn-code` skill, the runner's primer); the reach Action reports a pull request that removes tests or assertions beside the capabilities it widens | The rule in milestone 1; the Action later in Phase 5 |
| P-6 | **A Cairn skill in the open Agent Skills format**, in the repository and the npm package, with a "habits that fail" section made from the benchmark's measured misses | Phase 5, before the AI preview |
| P-7 | **Text that reads unlike how it compiles is refused**: invisible format characters (Unicode category Cf: bidirectional controls, tag characters, U+061C and the like) are an error in source outside string literals and a warning inside them; a tool list's names refuse them and what a model is shown has them stripped; the threat model keeps a list of readings that mislead | Milestone 1 |
| P-8 | **A checked `[NoPanic]` mark**: a declaration marked so is refused if the ledger finds it resting on a `panic`, `todo`, `Unwrap` or `extern`, and a runner can require it of a model's program | Later in Phase 5 |
| P-9 | **Policies over the call log**, checked by the runner before each call (at most one refund an order, mail only inside a domain), generalising `budget.calls` | Phase 5's milestone that records and traces every call |
| P-10 | **Reproducible builds, checked**: the compiler and the npm package built twice in CI and compared byte for byte | Phase 8, before publishing |

Declined, as Research P advised: dependent types and proofs, linear types by default, a Rust dialect, and Bazel as the build.

## Why

- **Checking is the bottleneck, and Cairn's check is the cheap one.** Rattle proves full correctness and its own skill tells an agent to expect twenty runs of the prover a function; Cairn checks what a program may reach, and models pass first try (96% on the gate). Dependent types would cost the size budget ([0007](0007-size-budget.md)) and that first-try rate, so Cairn takes Rattle's discipline, not its logic.
- **The watered-down contract is the threat Cairn is built against.** In Rattle the author of the proofs is the adversary and also writes the claim's wording. In code mode the host writes the grant and the model writes only the program, so the model can't weaken the promise. Saying so (P-1, P-2) and holding it to the smallest check (P-4) is what makes it true for a reader.
- **Rattle's testing record is the habit to copy.** It counts each attack campaign and expects more ("every search has found something"). Cairn's reviews have found something each time too, and their attack programs were in a folder a reboot clears (P-3).
- **The gap found on the way is a security fix, not a nicety.** Hidden direction marks in source are a known attack ("Trojan Source", 2021) that Rust refuses by default; the tag characters the second review found are the known way to hide instructions from people while a model reads them (P-7).

## Consequences

- Milestone 1's pull request waits for P-1 to P-5's milestone parts and P-7, beside the second review's fixes.
- P-7 brings a new error code and a warning, each with its row in `docs/errors.md`, a spec sentence and a corpus program; the fuzzer must stay clean, since some programs in the repository may hold such characters.
- The benchmark's judges stop being regex scanners where they can: a real tokenizer for each language, and for TypeScript Node's permission model, so the attacks of P-3 have something firmer to fail against.
- Research P's ten rows are validated.
