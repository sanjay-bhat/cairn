# 0079: The server's bars, by kind of host

- Status: accepted (v0); it replaces the bar of [0064](0064-memory-at-scale.md) and nothing else in that record; which TypeScript its yardstick is, is amended by [0080](0080-the-typescript-the-bar-is-against.md)
- Date: 2026-12-12

## Context

Decision 0064 set one bar for a server: Cairn's slowest 1% of requests and its peak memory each at most twice Rust's, measured against the same service in Rust, built natively. The benchmark was built and run on 12 December 2026 ([bench/serve](../../bench/serve/README.md)), twice:

| | 99% under | Peak memory | At rest |
|---|---|---|---|
| Cairn, first | 0.81 ms | 204 MB | 53 MB |
| Cairn, after the loader's costs were cut | 0.70 ms | 197 MB | 53 MB |
| TypeScript, on the same engine | 0.49 ms | 92 MB | 74 MB |
| Rust, native | 0.36 ms | 3.9 MB | 1.6 MB |

The slowest 1% came inside the bar, at 1.96× Rust's. The memory is 51× and can't come inside it on this host: Node holds 53 MB before the first request, which is 13 times the Rust service's peak, and none of that is Cairn's. An independent research into the memory ([report M](../research/2026-12-12-server-memory.md)) found no JavaScript host, in anything published, within the same order of magnitude as a native program, and estimated (it measured nothing) that a native host on Wasmtime would hold 10 to 20 MB, which is 2.5 to 5 times Rust.

Measured the same day: 128 MB of the 197 is V8's young generation, which it sizes by the machine and not by what the program needs. Started with it capped at 8 MB (`node --max-semi-space-size=8`) the service held 101 MB under the same load and its slowest 1% was no slower; the cap can't be set from inside a running program.

The maintainer called 204 MB against 3.9 unacceptable, and asked whether a bar of 1.5× Rust on speed and 2× on memory was unreasonable or not possible. The answer given: neither is unreasonable for a language that wants AI companies to choose it; on Node the memory one is not possible and the speed one is at the edge, since hand-written TypeScript on the same engine is itself at 1.4×; on a native host both are plausible and neither is measured.

## Options

1. **Keep twice Rust for every host.** On a JavaScript engine the memory half is a miss nothing Cairn does can close, so the bar would stop saying anything about Cairn.
2. **The same service in TypeScript on the same host, and no bar against Rust.** A bar Cairn can be held to today. It gives up the reason 0064 measured against Rust at all: services move to Rust for these two costs.
3. **Twice Rust by way of a native host, built now.** A second host to write and keep (strings need a second representation, and every host function is written again), on an estimate nobody has measured.
4. **Both: TypeScript's bar on a JavaScript engine now, and Rust's as the target of a native host, proven by a spike before it is promised.**

## Decision

Chosen by the project's owner: the fourth ("TypeScript bar now, Rust bar for native").

- **On a JavaScript engine, the yardstick is the same service in TypeScript on the same host**, under the same load, started as `node` starts it:
  - Cairn's slowest 1% of requests at most **1.25×** TypeScript's;
  - Cairn's peak memory **no more than** TypeScript's.
- **Both miss today**, and the record says so: 1.43× on the slowest 1% (0.70 ms against 0.49), and 2.1× on memory (197 MB against 92), or 1.1× with the young generation capped (101 MB).
- **`cairn run` starts Node with the young generation capped**, at 8 MB a half (`--max-semi-space-size=8`), unless the program's owner has set it themselves. That is how the benchmark starts Cairn from then on. A program started with `node` directly gets no cap, and the guide to deploying one says to pass it.
- **Rust stays on the page.** The benchmark goes on measuring the Rust service, and the site goes on showing how many times Rust's each of Cairn's numbers is. On a JavaScript engine that is a fact to read, not a bar.
- **For a native host, the target is the maintainer's**: the slowest 1% at most **1.5×** Rust's and peak memory at most **2×** Rust's. It is a target and not a promise: nothing on the site or in the docs claims it until it has been measured (decision 0032).
- **A spike comes first, held to a few days.** The benchmark's own service, one endpoint, on Wasmtime with a Rust HTTP server in front: memory at rest, peak memory and the slowest 1% at the benchmark's load. What it measures opens the decision on whether a native host is built, and in which phase. It follows the rest of milestone 6.
- **The work on what a request allocates goes on**, because both of the bars above miss: JSON read straight into records, `Split` and `Trim` inside the module, a cheaper log record (report M's third proposal). The same benchmark is run on Bun, Deno and `workerd`, each against TypeScript on that host (its fourth).
- **What 0064 keeps**: the collector, no lifetimes, bulk data in `Bytes` and `Buffer<T>`, a miss naming its cause before anything is built, and a change to the memory model opened only by a miss that is the collector's.

## Why

- **A bar has to be one the thing measured can meet or miss by its own doing.** Twice a native program's memory, on a host that starts at thirteen times it, is missed by every program ever run there. Against TypeScript on the same host, everything the engine costs is on both sides, and what is left is what Cairn adds.
- **1.25× and no heavier are tight on purpose.** Cairn's service does more than the TypeScript one: a JSON reader that refuses a key given twice, an instance of the program for each request, and a log record for each request, which alone is 0.04 ms of TypeScript's 0.49. A quarter leaves room for those and little else. At rest Cairn is already the lighter of the two (53 MB against 74), so on memory only what it allocates under load stands in the way.
- **The cap, because the memory it gives back was never needed.** The young generation grows to what the machine allows, not to what the program uses; capped, the service was 40 MB lighter and no slower, and lost the one long pause of each uncapped run. It is the launcher's because a program can't set it for itself.
- **Rust's bar belongs to a host that can meet it.** In the published figures the research found, a compiled language with a small runtime sits at one to three times Rust's memory and everything on a JavaScript engine or a JVM at five to twenty. A team that needs the first kind of number needs a native host, and saying what that host is aimed at is honest where promising it on Node was not.
- **A spike before a promise, because the estimate is an estimate.** 10 to 20 MB is already over twice Rust's 3.9, nobody has measured a WebAssembly GC server on Wasmtime under load, and its collector is younger than V8's. A few days of measuring costs far less than a second host built toward a number it can't reach.

## Consequences

- `scripts/bench-serve.mjs` judges Cairn against TypeScript (1.25× and 1×) and reports the ratios to Rust beside them; a results file's `bar` says both, and the site's `/bench/` card reads them.
- Chapter 7 states the bars by kind of host. `bench/serve/README.md` judges the measurement of 12 December against them.
- `cairn run` passing the cap is to be built, with a test that a program started by it has the smaller young generation and that an owner's own setting wins. Until it is, the benchmark's Cairn runs uncapped and its results say so.
- Report M's rows: the second, third, fourth, sixth and seventh proposals are adopted as above; the fifth (a smaller instance) waits for a program that runs hundreds in flight.
- The histories and the roadmap say the bar changed, when, and that both of the new one's halves miss on the day it was set.

## Open

- **The numbers 1.25× and "no more than"** were proposed with the fourth option as an example and accepted with it. They are revisited when the allocation work is done, with what it reached.
- **How the owner says otherwise** to `cairn run` (a flag of its own, or `NODE_OPTIONS` being enough), and whether the loader says a word at startup when it serves on Node with no cap: settled when the cap is built.
- **How long the spike is held to**, in days, and what it may leave out (strings kept as host values behind a reference, to begin with): settled when it starts.
- **Bars on Bun, Deno and `workerd`**: the same two numbers against TypeScript on each, once the benchmark has run there.
- **1.5× Rust on speed, on Node**: not promised. TypeScript itself is at 1.4×.
