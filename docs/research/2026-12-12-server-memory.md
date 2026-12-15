# Research M: the server's memory

- Date: 2026-12-12
- By: an independent research agent, read-only, asked by the maintainer
- Asked: 204 MB against Rust's 3.9 MB is unacceptable: how can the server's memory come down?
- Status of each proposal: [README.md](README.md)

This is the agent's report as it was handed back, unedited. It is a model's output: its sources were found by the agent and are marked by it as read, seen in search results, from memory, or its own estimate, and nothing in it is true for Cairn until it has been checked. It ran nothing: every figure it gives for Cairn is an estimate.

---

# Research M: the server's memory, 204 MB against Rust's 3.9 MB

- Date: 2026-12-12
- By: an independent research agent, read-only, asked by the maintainer
- Asked: what can be done about the server benchmark's peak memory, in what order, and what floor can each route reach?

## What I read in the repository

- In full: `bench/serve/README.md`, `bench/serve/results/2026-12-12.json`, decision 0064, the journal entry for the benchmark.
- In part: `spec/07-runtime.md` (hosts, serving, feature detection), `loader.mjs` (the `json`, `serve` and string/UTF-8 parts), `tests/hosts/package.json`, the research README and report H for the shape.
- I ran nothing, changed nothing, and put nothing about the project into a search or URL.

## Source key

- [read]: I opened the page. Pages come to me through a fetch tool that summarises and quotes, so V8 source lines below are its quotes, not my own reading of the file.
- [search]: seen only in search-result summaries. Treat as unverified.
- [memory]: mine, not checked.
- "Estimate" and "judgement" are mine. No estimate here was measured.

## The short version

- **No route on a JavaScript engine reaches twice Rust (7.8 MB).** Node is at 53 MB before a request. Published numbers for every JS host I found are in the tens of megabytes or more.
- **Most of the 150 MB of growth is probably V8 being given no budget, not need.** On a 64 GB machine with no limit, V8 13.6 as Node builds it appears to let each young-generation semi-space reach 64 MB (two of them is 128 MB), and V8 from Node 22 keeps freed pages until an idle moment. Neither is confirmed for this run; a ten-minute measurement settles it (proposal 1).
- **Floor on Node, estimate: about 70 to 95 MB peak**, which is TypeScript's 93 MB or a little under, with a young-generation cap plus the loader allocating less. Never below the 53 MB at rest.
- **Floor on a native host, estimate: about 10 to 20 MB**, unmeasured, on Wasmtime, which since version 47 (July 2026) has WebAssembly GC on by default. That is 2.5 to 5 times Rust. I found no evidence that twice Rust is reachable there either, but it is the only route within the same order of magnitude.
- **The bar itself needs a decision.** In published benchmarks, Go and native-AOT languages sit at 1 to 3 times Rust; everything on a JS engine or JVM sits at 5 to 20 times.

## Proposals, in the order I would do them

| # | Proposal | Expected peak | Sure? | Cost |
|---|---|---|---|---|
| 1 | Find which part of the heap grew | none (diagnosis) | n/a | an hour |
| 2 | Give V8 a budget: cap the young generation, state the limit | 204 to roughly 80 to 100 MB | medium | a launcher change; some CPU |
| 3 | Allocate less in the loader | small on memory, real on the slowest 1% | high on time, low on memory | loader and code generator work |
| 4 | Run the same benchmark on Bun, Deno and `workerd` | unknown; Bun may be lower | low | CI already runs them |
| 5 | Trim the instance | 64 KB or more an instance | medium | small; matters at 256+ |
| 6 | A native host on Wasmtime, as a time-boxed spike | 10 to 20 MB (estimate) | low | large: strings, JSON, HTTP, every host function |
| 7 | Restate the bar by kind of host | n/a | n/a | a decision record |

### 1. Find which part of the heap grew

**What.** Three places can hold the 148 MB, and the fix differs:
- The young generation at its maximum size.
- The old generation, allowed to grow before its first full collection.
- Memory outside the heap: array buffers from `TextEncoder.encode`, and freed pages V8 has not returned.

**Evidence.**
- V8 13.6 flag definitions: `scavenger_max_new_space_capacity_mb` defaults to 32, with the description "When pointer compression is disabled, twice the capacity is used"; `semi_space_growth_factor` is 2. https://raw.githubusercontent.com/v8/v8/13.6-lkgr/src/flags/flag-definitions.h [read]
- `heap.h`: `kPointerMultiplier = kTaggedSize / 4` (2 on Node, which has no pointer compression); `kMaxInitialOldGenerationSize = 256 * MB * kHeapLimitMultiplier`. https://raw.githubusercontent.com/v8/v8/13.6-lkgr/src/heap/heap.h [read]
- `heap.cc`: the default maximum semi-space is that flag times `kPointerMultiplier`, so 64 MB on Node 24 by my arithmetic. New space grows by the factor when `survived_since_last_expansion_ > TotalCapacity()`, a running total that is only reset on growth. https://raw.githubusercontent.com/v8/v8/13.6-lkgr/src/heap/heap.cc [read]
- Old generation: growth factor between 1.1 and 4.0, target mutator utilisation 0.97, limit at least current size plus 8 MB plus new-space capacity. https://raw.githubusercontent.com/v8/v8/13.6-lkgr/src/heap/heap-controller.cc and https://raw.githubusercontent.com/v8/v8/13.6-lkgr/src/heap/heap-controller.h [read]
- Node 22 onward: V8 "caches free pages until an idle period or a memory-reducing garbage collection cycle occurs"; under constant load RSS stays high by design. https://cribl.io/blog/understanding-node-js-22-memory-behavior-and-our-upstream-contribution/ [read]
- `external_memory` is "array buffers and external strings", outside the heap figure. https://nodejs.org/api/v8.html [read]
- Judgement: two semi-spaces of 64 MB plus about 20 MB of everything else is 148 MB, which matches what was measured. Node's own documentation still describes a 16 MiB ceiling, so my reading of the source may be wrong.

**Measure locally.**
- `v8.getHeapSpaceStatistics()` once a second under load: is `new_space` near 128 MB?
- `--trace-gc`: scavenges against mark-compacts, and the sizes on each line.
- `process.memoryUsage().arrayBuffers` and `external` under load.
- Run for 5 minutes, not 25 seconds: is 204 MB a plateau or still climbing? The same for TypeScript, whose young generation may only be growing more slowly.

### 2. Give V8 a budget

**What.**
- Cap the semi-space (`--max-semi-space-size`, try 4, 8, 16) and the old space (`--max-old-space-size`) where the program is launched.
- Run the benchmark under a stated limit and report the limit beside the result. A collected runtime's peak is largely what it is allowed.

**Evidence.**
- Node documents both flags, says an increase of 1 MiB of semi-space adds 3 MiB of heap, and that the default "depends on the memory limit". https://nodejs.org/api/cli.html [read]
- Both flags, and `--max-heap-size`, are allowed in `NODE_OPTIONS`. Same page [read].
- A worker thread takes `resourceLimits: { maxYoungGenerationSizeMb, maxOldGenerationSizeMb }`, so the loader could set them without flags; V8 flags in a worker's `execArgv` are not supported. https://nodejs.org/api/worker_threads.html [read]
- `v8.setFlagsFromString` after start "may result in unpredictable behavior ... or it may simply do nothing". https://nodejs.org/api/v8.html [read]
- The cost of going too small: a service whose new space fell from about 32 MB to about 8 MB after a Node upgrade saw CPU go from 24% to 30% and mean response from 23 to 28 ms; setting `--max-semi-space-size=16` restored it. The same author's lab run: a 512 MB container gave Node 20 a 2 MB new space. https://newsroom-deezer.com/2024/09/node-js-20-upgrade-a-journey-through-unexpected-heap-issues-with-kubernetes/ [read]
- The gain from going larger: 128 MiB gave 20% more requests a second on an allocation-heavy route; no memory figures. https://nearform.com/digital-community/optimising-node-js-applications-the-impact-of-max-semi-space-size-on-garbage-collection-efficiency [read]. About 18%, with peak memory rising linearly: https://github.com/nodejs/node/issues/42511 [read]

**Saving.** Estimate: with an 8 MB semi-space, peak about 80 to 100 MB. Medium confidence; it depends on proposal 1.

**Cost and risks.**
- More scavenges: some CPU, possibly a worse slowest 1%, which already misses.
- A program started as `node app.mjs` gets no flags. Options: `cairn run` passes them, the loader re-runs itself, a worker with `resourceLimits` (a second isolate, more at rest), or documentation only.
- An old-space cap turns a leak into a crash.

**Measure locally.** The slowest 1%, CPU and peak at 4, 8, 16 MB, and once with `--max-old-space-size=64`.

### 3. Allocate less in the loader

**What.**
- **UTF-8 once.** `utf8_length` and `utf8_write` each call `encode`, making two arrays outside the heap. Use `encodeInto` on a view of the module's memory, sized `length * 3` or measured in one pass.
- **JSON straight into records.** Read the request's bytes inside the module, or read characters there with the `charCodeAt` built-in, and build the typed record directly. That removes the loader's `JsonObject`s, the arrays built item by item with `defineProperty`, and the second walk.
- **`Split` and `Trim` in the module**, not one host call a word.

**Evidence.**
- The benchmark's own timing: JSON reading about 30%, defensive arrays about 23%, double encoding about 12%.
- `encodeInto` writes into an existing array, "potentially more performant ... especially when the target buffer is a view into a Wasm heap"; a string needs at most `length * 3` bytes. https://developer.mozilla.org/en-US/docs/Web/API/TextEncoder/encodeInto [read]. MDN says nothing about resizable buffers, which the loader's comment gives as the reason for not using it; that needs checking per engine.
- The thirteen `wasm:js-string` built-ins include `charCodeAt`, `substring`, `intoCharCodeArray`, `fromCharCodeArray`; the aim is "a tight sequence of inline instructions, not an indirect function call". https://developer.mozilla.org/en-US/docs/WebAssembly/Guides/JavaScript_builtins and https://github.com/WebAssembly/js-string-builtins/blob/main/proposals/js-string-builtins/Overview.md [read]
- UTF-8 built-ins (`wasm:text-encoder`, `wasm:text-decoder`) are under "Future extensions" in that overview, not shipped. Same page [read].
- Shipped: Chrome 130, Firefox 134, Safari 26.2, Deno 2.1. The feature table lists Node as needing `--experimental-wasm-imported-strings`. https://raw.githubusercontent.com/WebAssembly/website/main/features.json [read]. I think that entry is stale for Node 24, but confirm the built-ins are active there: without them every string operation is a loader call.
- `JSON.parse` with source text is stage 4 and gives exact `long`s through `context.source`, but only for primitive values, and does nothing for a key given twice or for depth. https://github.com/tc39/proposal-json-parse-with-source [read]. So it cannot replace the strict reader.
- stringref is at phase 1; only tools support it. https://github.com/WebAssembly/proposals and the feature table above [read]

**Saving.** Judgement: 73 KB a request toward TypeScript's 18 KB. That helps time and CPU for certain. On peak memory, little by itself unless proposal 2 is in place, because V8 sizes the heap by its limits, not only by the rate.

**Cost and risks.** A JSON decoder in generated code or in Cairn's own standard library is real work, and it must keep the strict rules. The plain-array defence (decision 0069) is security; removing it for JSON only is safe if no JavaScript sees those arrays.

**Measure locally.** Bytes allocated a request (`total_allocated_bytes` before and after), the slowest 1%, peak.

### 4. Run the same benchmark on Bun, Deno and `workerd`

**What.** CI already runs waiting programs on Bun 1.4.5, Deno 2.9.6 and `workerd`. Run `bench-serve` on each.

**Evidence.**
- One benchmark with a stated method (Linux, last updated 2026-12-08; HTTP, I/O and JSON under load; how memory is sampled is not said): Bun.serve 52.4 MB, Bun with Express 75.7, Deno with Express 150.6, Node 22 with Express 228.4, Rust axum 16.5. https://sharkbench.dev/web [read]
- JSPI by default: Chrome 137, Firefox 153, Safari 27, Deno 2.3.2, Node 26.0 by the feature table (the project's spec records it on in Node 24.20). Bun is not in the table; the project's CI is the evidence that it waits.
- Bun has two heaps, JavaScriptCore's and its own allocator's, and a `smol` setting that "reduces memory usage at the cost of performance". https://bun.com/docs/project/benchmarking and https://bun.com/docs/runtime/bunfig [read]
- A Worker isolate may use 128 MB, heap and WebAssembly together. https://developers.cloudflare.com/workers/platform/limits/ [read]. So on Workers the service must already fit in less than Node used here.
- Idle figures of about 18 MB for Bun, 30 for Deno, 40 for Node come from blogs with no method. [search]

**Saving.** Unknown. Judgement: Bun could land near 50 to 80 MB; none of them near 8.

**Cost.** Low. Bun's and Deno's servers differ from `node:http`, so the comparison is of hosts, not of Cairn.

### 5. Trim the instance

**What.** Make the linear memory only for a module that uses `Bytes` or `Buffer`; share the loader's per-instance closures across instances.

**Evidence.**
- The benchmark: 64 KB of memory and 45 KB of loader objects an instance; 256 in flight held 162 MB.
- Custom page sizes (1 byte or 64 KiB) are at phase 3. Wasmtime has them behind a flag, Firefox behind a preference. I found no V8 implementation. https://github.com/WebAssembly/custom-page-sizes/blob/main/proposals/custom-page-sizes/Overview.md and https://docs.wasmtime.dev/stability-wasm-proposals.html [read]; Firefox [search]
- Shared-everything threads: phase 1, unimplemented in Wasmtime. Same pages [read].

**Saving.** About 2 MB at 32 instances, up to 16 to 28 MB at 256. Not the cause of today's number.

### 6. A native host on Wasmtime, as a spike

**What.** A small Rust binary: tokio and hyper for HTTP, Wasmtime running the module precompiled, the loader's functions written in Rust. Time-box it to one endpoint and measure.

**Evidence.**
- Wasmtime 47, 20 July 2026: "The Wasm GC and exceptions proposals are both enabled by default". The collector is a Cheney semi-space copying collector; references are 32-bit indexes into a heap that is a linear memory; it was designed for many small, disposable instances; "Our collector's throughput and latency won't match theirs today" (V8's, SpiderMonkey's). Next milestone: GC with the component model, not done. https://bytecodealliance.org/articles/wasmtime-gc [read]
- `gc`, `function-references` and `exception-handling` are tier 1. Stack switching is tier 3, "only for x86_64 Linux". https://docs.wasmtime.dev/stability-wasm-proposals.html [read]. Search results say nobody is staffed on it. [search]
- Waiting does not need stack switching or JSPI: an async host function runs the module on "a separately allocated native stack" and switches away while pending. `async_stack_size` defaults to 2 MiB. https://docs.wasmtime.dev/api/wasmtime/index.html and https://docs.wasmtime.dev/api/wasmtime/struct.Config.html [read]
- Collectors offered: copying (the default under `Auto`), deferred reference counting ("cannot currently collect cycles"), and null (never collects; "for very short-running instances"). The copying collector uses half its heap at a time and stops the world. GC heaps start at 0 bytes. https://docs.wasmtime.dev/api/wasmtime/enum.Collector.html and the Config page [read]. The same page also calls the copying collector "not yet functional", which contradicts the July article; the development docs are inconsistent.
- Size: the C library built without a compiler is 2.1 MB, 1.2 MB with link-time optimisation; then modules must be precompiled. https://docs.wasmtime.dev/examples-minimal.html [read]
- `externref` can wrap any host value, allocated in the GC heap. https://docs.wasmtime.dev/api/wasmtime/struct.ExternRef.html [read]
- Others, as of what I could open:
  - WAMR: GC behind a build flag; the new exception handling and JS string built-ins unimplemented. https://github.com/bytecodealliance/wasm-micro-runtime/blob/main/doc/stability_wasm_proposals.md [read]
  - WasmEdge: GC from 0.14, on by default from 0.16; the page does not say whether compiled mode supports it. https://wasmedge.org/docs/start/wasmedge/extensions/gc [read]
  - Wasmer: not listed as supporting GC in the feature table; it lists stack switching from 7.0. [read]
- Kotlin/Wasm documents running on Wasmtime and WasmEdge through WASI 0.1. https://kotlinlang.org/docs/wasm-wasi.html [read]. A 2024 thread shows it running out of GC heap on Wasmtime 27 under the old collector. https://bytecodealliance.github.io/zulip-archive/stream/217126-wasmtime/topic/How.20to.20deal.20with.20.22GC.20heap.20out.20of.20memory.22.20errors.3F.html [read]

**What it costs.**
- **Strings.** Cairn's strings are the host's. No standalone runtime has the string built-ins, so either each string is a host value behind an `externref` and every character read is a real call, or the compiler gains a second string representation inside the module. This is the largest item.
- **Everything the engine gives free**: the JSON reader, number formatting and parsing, UTF-8, the clock, random numbers, hashing seeds, the HTTP client and server, logs, tasks and streams. About 96 KB of loader, rewritten and kept in step with the JavaScript one, with the corpus run on both.
- **A younger collector**: stop-the-world, tuned for correctness so far.
- **A fresh instance for each request** fits it well (the article quotes 5-microsecond instantiation with the pooling allocator), and dropping the store frees that request's memory at once. That is "memory freed per request" from decision 0064 without a language change. Judgement.

**Floor.** Estimate, unmeasured: Rust's own 4 MB, plus the runtime and compiled code, plus a small heap for each request in flight: 10 to 20 MB. Old or weak published figures: about 88 to 125 KB an instance (2020), and Wasmtime's peak at 3 to 4 times a native binary's (2021). [search]

**Measure.** The spike itself: at rest, peak and the slowest 1% for one endpoint at 500 a second.

### 7. Restate the bar by kind of host

**Evidence.**
- Under load, same benchmark: Rust 8 to 19 MB, Go 16 to 19, Dart AOT 21 to 30, GraalVM native 95, .NET 102, Java 172 to 323, Node 228. https://sharkbench.dev/web [read]
- Raspberry Pi 5 pilot, May 2026: Rust held 7.8 MB flat; Node 24 "grew by 117 MB without visible GC drops". https://arxiv.org/abs/2609.11932 [read, abstract only]
- .NET 8 minimal API at rest: native AOT 19 to 21 MB on Linux, the JIT build over 50. https://www.thinktecture.com/en/net/native-aot-with-asp-net-core-overview/ [read]
- MoonBit, a WebAssembly-first language, added a native backend in October 2024 "to meet the demand of high-performance applications". https://www.moonbitlang.com/blog/native [read]
- I found no published server memory figures for Kotlin/Wasm, Dart's wasm backend, MoonBit on wasm-gc, Scala.js, OCaml's, Grain or AssemblyScript. Unverified whether any exist.

**Judgement.** Twice Rust is a bar Go roughly meets and nothing on a JS engine or JVM does. A bar Cairn can be held to on Node is "no more than the same service in TypeScript on the same host".

## What I advise against

- **`--jitless` or `--lite-mode`.** Lite mode implies jitless (flag definitions [read]); V8's article says WebAssembly was unsupported in jitless mode, with a median 1.7% heap saving and 40 to 80% slower benchmarks. https://v8.dev/blog/jitless [read, 2019]
- **`--optimize-for-size` as a default.** It sets the semi-space to 1 MB (flag definitions [read]); the Deezer figures show what that costs.
- **`--single-threaded`.** It turns off WebAssembly tier-up (flag definitions [read]).
- **`--gc-interval` or calling `gc()` on a timer.** Node's own guide warns of degradation. https://nodejs.org/en/learn/diagnostics/memory/understanding-and-tuning-memory [read]
- **Requiring a pointer-compressed Node.** It halves the heap at 2 to 4% latency, but only in an unofficial image. https://blog.platformatic.dev/we-cut-nodejs-memory-in-half [read]. Worth a line in the docs, not a default.
- **Replacing the JSON reader with `JSON.parse`.** It still cannot see a repeated key or limit depth.
- **Waiting for stringref, custom page sizes on V8, or stack switching.** Phase 1, phase 3 with no V8 work found, and phase 3.
- **WAMR, WasmEdge or Wasmer as the native host today.** Each lacks something Wasmtime has at tier 1.
- **Changing the memory model for this miss.** The benchmark already showed value records and per-request freeing would not touch this garbage.

## Recommended order

1. Proposal 1 today: it decides whether 2 is the whole answer.
2. Proposal 2, then measure again under a stated limit.
3. Proposal 3, which the slowest-1% miss needs anyway.
4. Proposal 4, because it is nearly free.
5. Proposal 7, so the site states a bar the numbers can be read against.
6. Proposal 6 as a spike only after 1 to 3, and only if the answer below is yes.
7. Proposal 5 when a real program runs hundreds in flight.

## Could not verify

- That the 148 MB is the young generation: inferred from source, not measured.
- What makes up Node's 53 MB at rest. I found no sourced breakdown, and no supported setting that lowers it much. On macOS `vmmap --summary` would show it.
- Any measured resident memory for a Wasmtime-embedding server with GC.
- Idle and loaded memory for Bun, Deno and `workerd` from a source with a method, other than the one benchmark above.
- Whether WasmGC objects share V8's ordinary heap: V8's article says only that they are "managed by the Wasm VM's own GC". https://v8.dev/blog/wasm-gc-porting [read]. That they do is [memory].

## The question for the owner

Is "twice Rust's peak memory" a promise Cairn must keep, which means building and maintaining a second, native host on Wasmtime where about 10 to 20 MB is plausible but unproven, or is the promise "no heavier than TypeScript on the same host", which the Node work in proposals 1 to 3 can probably meet at about 70 to 95 MB?
