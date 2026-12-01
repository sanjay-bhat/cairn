# 0027: Benchmarks: three languages in one engine, and a guard measured side by side

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Decision 0011 promised a benchmark suite in CI from Phase 3: four benchmarks, each in Cairn, TypeScript, Kotlin/Wasm and Rust, with a Cairn result more than 10% slower than the previous release failing CI. Phase 3 milestone 7 builds it. Two things had to be settled to build it honestly: how to compare with a previous release on machines whose speed changes from run to run, and what to do about Kotlin/Wasm.

## Options for the guard

| Option | Why not |
|---|---|
| **Build the benchmarks with the new compiler and with the newest release's, and time both in the same run** | Chosen |
| Keep the last release's times in a file and compare | CI machines differ from run to run by more than 10%, and the developer's machine is a different one again: the check would fail at random, or the file would be regenerated until it passed |
| Compare Cairn's ratio to TypeScript with a stored ratio | Better, but a ratio still moves with the CPU and the Node version |

## Decision

**The programs** are in `bench/`, one folder each: the three from decision 0011 (shortest paths on a grid, parsing JSON by hand, building prompts and reading replies) and the start-up of hello world. Each is written the way that language would write it, to do the same work.

**One engine.** Cairn and Rust are compiled to WebAssembly (Rust for `wasm32-unknown-unknown`), TypeScript runs as JavaScript, and all three run in the same Node. So the comparison is between compilers and languages, not between runtimes.

**Rust is written for speed**, since it's the measure of what the engine can do: full optimisation, one code generation unit, link-time optimisation, the simple hasher rustc itself uses in place of the default (which is built to resist chosen keys, and is two times slower here), and `wasm-opt` afterwards when it's installed, as Cairn's release builds get.

**Where the versions differ, the page says so**, beside the benchmark: TypeScript's set of visited cells holds numbers, because JavaScript's `Set` compares objects by identity; the JSON parser is hand-written in all three; start-up has no TypeScript version.

**Sizes count what ships**: for Cairn, the module and the loader beside it (about 16 KB of JavaScript that every Cairn program shares); for Rust, the module, which carries its own allocator and formatting.

**Answers first.** Every version returns one number for the work it did (for start-up, the line it prints), and the runner (`scripts/bench.mjs`) refuses to time anything until they agree. Inputs come from the same small generator in each program, so there are no files to read.

**Start-up** is timed from a module's bytes, already in memory, to its line printed. The bytes are made different each time, because the engine keeps the code of a module it has seen.

**Times** are the best of 15 runs (5 for the website; four times as many for start-up), with the versions taking turns, and who goes first moving on each round, so that whatever else the machine is doing falls on all of them alike. The best is used because noise only ever makes a run slower.

**The guard.** CI downloads the newest release's compiler, builds the Cairn benchmarks with it and with the new one, and runs both side by side. If the new compiler's program is more than 10% slower, the benchmark is measured again, twice at most and each time in a fresh process; it fails only if it's slower every time. A commit since that release with a line `Bench-slower(<benchmark>): <why>` turns the failure for that one benchmark into a warning: that's the "unless the commit explains why" of decision 0011. Differences under 0.02 ms are ignored, which matters only for start-up.

The guard fails, not passes, when it has nothing to compare: a release that can't be downloaded, or a baseline compiler that can't build a benchmark. CI also requires all three languages to have run.

**The website** has a page, `/bench/`, with the numbers from the build of the site, the machine they were measured on, and how to read them.

**Kotlin/Wasm is left for later** (the maintainer's choice, 2026-12-01). It needs a JDK, Gradle and the Kotlin toolchain in CI, and couldn't be built or checked where this was written. It will come with its own CI job.

## Why

- **Side by side** is the only comparison a shared machine can make reliably: both programs meet the same CPU, the same engine and the same noisy neighbours within seconds of each other.
- **The same engine** for every language keeps the result about what the compiler emits. Rust built natively would be faster again, and would say nothing about Cairn.
- **Agreement before timing** stops the easiest way for a benchmark to lie: versions that quietly do different amounts of work.

## Consequences

- TypeScript is the fair comparison (same engine, same garbage collector); Rust in WebAssembly, which manages memory by hand, is the yardstick for what the engine can do.
- The first numbers (an Intel laptop, Node 24, no `wasm-opt`): against TypeScript, Cairn takes about 1.1 times as long on the grid search, 1.2 times on prompt handling, and 2.4 times on parsing, where each character is a call into the host for a one-character string. Rust takes about a quarter of Cairn's time on the grid and on parsing, and 60% on prompts. Start-up is about 0.1 ms for Cairn, under Rust's 0.17 ms.
- What ships is about the same size: 19 KB for Cairn's grid search (a 2.7 KB module and the 16 KB loader), 20 KB for Rust's.
- A benchmark that the last release's compiler can't build (it uses something newer) fails the guard until a release that can build it exists. Adding or changing a benchmark therefore needs a `Bench-slower` line or a release in between: the price of a guard that can't pass by having nothing to check.
- A failure of the `bench` job on `main` stops the release, as any failed check does.
- The guard compares with the newest release, so a slowdown spread over many releases, each under 10%, isn't caught. The page keeps the absolute numbers in view.

## Open

- **Kotlin/Wasm**, with its own CI job.
- **Reading a string a character at a time** has no direct way in Cairn yet (`s.Slice(i..i + 1)` makes a string per character). The parsing benchmark is the measure for whatever replaces it.
- **Start-up in a browser** (download and compile of a real page) isn't measured: only compiling and starting the module in Node.
- **The guard looks at the best time only**, so a change that makes runs more uneven (longer pauses, the same best case) isn't caught.
