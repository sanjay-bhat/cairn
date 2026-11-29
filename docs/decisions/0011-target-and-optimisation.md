# 0011: WebAssembly as the target, optimised with wasm-opt and tracked by benchmarks

- Status: accepted
- Date: 2026-11-28

## Context

Decision 0003 chose Wasm GC for memory. This record writes down why WebAssembly is the compile target at all, compared with the alternatives, and how Cairn keeps its output fast and small.

## Options for the target

| Approach | Used by | For | Against |
|---|---|---|---|
| **WebAssembly GC** | Kotlin/Wasm, Dart, MoonBit | One output for browsers, servers and edge; a real sandbox; the engines' optimising compilers and collectors for free; small downloads | Somewhat slower than native; needs a Wasm GC engine; native mobile and watches are hard (decision 0010) |
| Native code through LLVM | Rust, Swift, C++ | Top speed; runs anywhere | A very large compiler; no browser without a second backend; no built-in sandbox |
| Compile to JavaScript | TypeScript, Gleam, ReScript | Simplest; perfect JS interop; every browser | No real integers; permissions can't be enforced as strongly |
| Own bytecode VM | Python, Lua | Easy to start | Slow; a VM to ship and maintain |

## Decision

**WebAssembly GC is the only target for v0.1.**

- The sandbox is what makes `uses` permissions enforceable (decision 0005): a module without network imports can't reach the network. No other option gives that on every platform.
- One backend covers browser, server and edge.
- Cairn's main workloads, AI apps, spend their time waiting on model and network calls, so the gap to native rarely matters. Number-crunching is out of scope (decision 0001).

Compiling to JavaScript stays a possible second backend, only if older browsers ever matter.

**Every build runs Binaryen's `wasm-opt`** after Cairn's own code generation, from Phase 1, using its Wasm GC passes: type refinement, inlining and removing unused code and types. Release builds use the highest optimisation level; development builds use a fast one.

**A benchmark suite runs in CI from Phase 3**, next to the size budget (decision 0007):

| Benchmark | Measures |
|---|---|
| BFS on a large grid | Allocation, records, collections |
| JSON parsing | Strings, recursion, enums |
| String-heavy AI-style work: building prompts and parsing structured replies | Strings across the JS boundary |
| Start-up time of hello world | Download, compile and start |

Each benchmark has Cairn, TypeScript, Kotlin/Wasm and Rust versions. A Cairn result that gets more than 10% slower than the previous release fails CI unless the commit explains why.

## Consequences

- v0.1 aims for correct and reasonably fast. Deeper optimisation (escape analysis, unboxing, calling methods directly instead of through tables) follows, guided by the benchmarks.
- `wasm-opt` is a build dependency of the compiler. The playground's in-browser compiler needs a Wasm build of Binaryen, which counts toward the 3 MB compiler budget.
