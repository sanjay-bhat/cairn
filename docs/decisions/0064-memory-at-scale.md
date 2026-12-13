# 0064: Memory at scale: keep the collector, measure, then allocate less

- Status: accepted (v0); its bar of twice Rust's, for every host, is superseded by [0079](0079-the-servers-bars-by-host.md)
- Date: 2026-12-07

## Context

Decision 0003 gave Cairn's objects to the host's garbage collector and kept a second, narrow model for bytes and numbers: `Bytes` and `Buffer<T>`, in linear memory, freed at the end of their block when the compiler can tell (decision 0023) or by `using`. Rust has no collector, and services move to it for two costs a collector brings at scale: the slowest requests, which wait out its pauses, and the headroom a collected heap needs.

The maintainer asked whether Cairn should do something to line up with Rust here. Cairn can't tune the collector: it is V8's, SpiderMonkey's or JavaScriptCore's. What Cairn decides is how much a program allocates, and in which of its two kinds of memory.

Nothing has measured it yet. The benchmarks (decision 0027) time computation, not a server under load: on their first run Rust, compiled to WebAssembly in the same engine, took about a quarter of Cairn's time on the grid search and on parsing and 60% on prompts, before any collector cost. Milestone 6 builds `Http.Serve`, the first thing a server benchmark can run.

## Options

1. **Measure, then allocate less.** Keep the collector. Benchmark a server against Rust once `Http.Serve` exists, and have the compiler keep objects that never leave a function off the heap. Memory freed when a request ends, or records that skip the collector, only if the numbers miss a bar, each as its own decision.
2. **Memory freed per request, now.** Design it with `Http.Serve` in milestone 6, before measuring. It covers only data outside the collector.
3. **Value records, now.** C#-style `struct` records stored without the collector, as a language change this phase. Two kinds of record to choose between, for people and for models.
4. **Ownership and lifetimes, as Rust has them.** Reverses decision 0003.

And for the bar a server has to meet before anything changes: within 2× of Rust, within 1.5×, or no fixed bar until the numbers are in.

## Decision

Chosen by the project's owner: the first option, and a bar of 2×.

- **The collector stays** for records, classes, enum cases, lists, maps and closures (decision 0003). Cairn takes no ownership or lifetimes.
- **Bulk data keeps its own memory**, freed at a known point (decisions 0022 and 0023): embeddings, tensors, images and raw bytes belong in `Bytes` and `Buffer<T>`.
- **A server benchmark is built in milestone 6, with `Http.Serve`.** One small service, written in Cairn and in Rust (served natively, as a Rust service is deployed), answers the same requests under the same load. Its model is a stand-in that answers at once, so the time measured is the server's own. It reports the slowest 1% of requests and peak memory, and goes on the site's benchmark page beside the others.
- **The bar is 2×**: Cairn's slowest 1% of requests and its peak memory each at most twice Rust's. While it holds, nothing about memory changes.
- **A miss names its cause before anything is built.** Where the time goes is found first: computation the existing benchmarks also show slow is the compiler's to fix there, not a reason for new memory features. A miss that is the collector's, its pauses or its heap, opens a decision between memory freed per request and value records, each weighed then with the numbers in hand.
- **The compiler allocates less where it can, with no change to the language**: an object that never leaves its function needn't be on the heap. Binaryen has a pass for this (`heap2local`); whether the release build's level runs it, and on what Cairn emits, is checked first, and the compiler is changed only where it doesn't.

## Why

- **The collector is what makes Cairn easier to write than Rust.** Decision 0003 chose it for that, and the line Cairn is held to (decision 0032) is "the language your model writes": lifetimes are where people and models struggle most with Rust. Giving that up should take evidence, and there is none yet.
- **Cairn's services mostly wait.** A program that calls a model spends hundreds of milliseconds to seconds on each call; a collector's pause is usually far shorter. That is the expectation the benchmark tests, not a fact until it does.
- **Measure first, because the fixes differ.** Memory freed per request helps a server whose garbage is request-shaped; value records help code that makes many small objects; neither helps slow computation. Building one before knowing which cost is real risks building the wrong one.
- **2× rather than 1.5×**: Cairn already takes 1.7 to 4 times Rust's time on computation, in the same engine, with nothing to do with the collector, and a JavaScript engine starts with a heap of its own that a native binary doesn't have. A stricter bar could be missed for those reasons alone and point at memory work that wouldn't close the gap. 2× leaves room for them, so that a miss is likelier to be about memory.

## Consequences

- Milestone 6 gains the server benchmark beside `Http.Serve`: a service in Cairn and in Rust, a load generator, and the two numbers on `/bench/`. The 10% guard of decision 0027 doesn't apply to it until its numbers are steady from run to run.
- Chapter 7's compilation model says where Cairn's memory comes from and what is measured.
- The record of the allocation pass's check goes in the journal, with what it found.

## Open

- How the benchmark's load is shaped (requests a second, how many at once, how long) and how many runs make a number steady: settled when it is built, and written down there.
- Memory freed per request and value records: each waits for a miss that is the collector's.
- Hosts other than Node: the benchmark runs on Node first, as the others do.
