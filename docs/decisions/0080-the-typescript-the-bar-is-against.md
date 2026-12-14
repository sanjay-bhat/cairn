# 0080: The TypeScript the server's bar is against

- Status: accepted (v0); it amends the yardstick of [0079](0079-the-servers-bars-by-host.md) on a JavaScript engine and nothing else in that record
- Date: 2026-12-14

## Context

Decision 0079 holds Cairn's server, on a JavaScript engine, to "the same service in TypeScript on the same host, under the same load, started as `node` starts it": the slowest 1% of requests at most 1.25× TypeScript's, and peak memory no more than TypeScript's. The benchmark took that literally and started the TypeScript version as `node service.ts`.

On 13 December 2026 the record put Cairn inside both halves for the first time: 1.17× on the slowest 1%, and 82.8 MB against 91.9, which is 0.90×.

An independent review of that work, on 14 December, found what the memory half was being measured against. Node runs a `.ts` file by taking its types out when it loads it, and the code that does so stays in the process for as long as it runs. It is no part of the service. Measured the same day, 20 seconds of the benchmark's load each, memory read ten times a second:

| | At rest | Peak |
|---|---|---|
| TypeScript, `node service.ts` | 73.9 MB | 92.1 MB |
| The same file with its types taken out first, `node service.mjs` | 48.6 MB | 67.1 MB |
| Cairn | 52.7 MB | 81.8 MB |

About 25 MB of the TypeScript figure was Node's type stripper. Against TypeScript compiled to JavaScript first, Cairn is 1.22× on memory, over the bar, and about 1.18× on the slowest 1%, inside it. Capping the young generation as `cairn run` does changed neither TypeScript figure (91.2 and 68.3 MB).

A service in TypeScript is deployed compiled: by `tsc`, a bundler, or a build step that strips the types. Running the source directly is how one is tried out.

## Options

1. **Keep `node service.ts`**, as 0079's words have it. Cairn stays inside both halves, by a margin that is Node's tooling and not the service: a result a reader would take for something it isn't.
2. **The TypeScript version compiled to JavaScript first.** What a team would be choosing between. The memory half goes back to a miss.
3. **Both, as two bars.** Two verdicts for one question, and the kinder one would be the one quoted.

## Decision

Chosen by the project's owner, on the recommendation put with the review ("OK let's do it"): the second.

- **On a JavaScript engine, the yardstick is the same service in TypeScript, compiled to JavaScript before it runs**, on the same host and under the same load, started with `node`. The benchmark takes the types out of `service.ts` with Node's own `stripTypeScriptTypes` and starts the result.
- **The two numbers stay**: the slowest 1% at most 1.25× its, peak memory no more than its.
- **The memory half misses again, and the record says so.** What was written on 13 December, that both halves were inside the bar, was true of 0079's words and is not true of this yardstick. The first record against it, [bench/serve/results/2026-12-14.json](../../bench/serve/results/2026-12-14.json): the slowest 1% at 1.22× (0.59 ms against 0.49), inside the bar, and peak memory at 1.25× (84 MB against 67), over it.
- **Closing the memory gap waits for Phase 8.** The maintainer, shown 1.25× the same day: "its not bad, we can optimize this later on in at phase 8 when we got all the working parts in". The bar is not lowered and the miss stays on the page; the work on it is not this phase's.
- **TypeScript run from its source stays on the page**, measured in every run beside the compiled one, as a fact to read and no bar: a reader who runs `node service.ts` should find the number they will see.
- Nothing else in 0079 changes: the cap `cairn run` passes, Rust staying on the page, the native host's target and the spike before it.

## Why

- **A bar is for the comparison a reader takes it to be.** "No more memory than TypeScript" is read as "than the TypeScript service I would deploy". Meeting it by 9 MB, 25 of which were a tool the other side doesn't ship, says nothing about Cairn.
- **It was found by someone told to doubt the result.** The arithmetic of the record was right and its claim was not; that is what an independent review is for, and the answer to it is to move the bar to where the claim would be true, not to add a footnote.
- **One bar, because two would be chosen between.** The from-source figure is kept visible so nothing is hidden, and it isn't given a verdict.

## Consequences

- `scripts/bench-serve.mjs` measures four versions (Cairn, TypeScript compiled, TypeScript from source, Rust), judges against the compiled one, and a results file's `bar` says which it is against (`against: "typescript-compiled"`) with the from-source ratios beside it. The site's `/bench/` card draws both and says which is the bar.
- `bench/serve/README.md`, chapter 7, the phase note, the roadmap and the histories say the memory half is a miss against this yardstick, and when it stopped being called met.
- The results before 14 December are left as they were measured, against `node service.ts`; they are not restated.
- Of the work 0079 said goes on, what is for memory (`Split` and `Trim` inside the module, a cheaper log record, and finding the 13 MB more that Cairn grows by under load) moves to Phase 8, on the roadmap. The benchmark on Bun, Deno and `workerd`, and the spike on Wasmtime, stay where 0079 put them.

## Open

- **Where Cairn's extra memory under load is.** It grows by about 31 MB under the benchmark's load where compiled TypeScript grows by 18. On 13 December the two heaps were measured at 18 MB (Cairn's, after that day's fix) and 22 (TypeScript's, from source), which would put the difference outside the JavaScript heap; that was not measured against the compiled version. Phase 8.
- **A bundled or minified TypeScript build** was not measured; types taken out and nothing else is the least a build does.
- **The numbers 1.25× and "no more than"**, open in 0079, stay open.
