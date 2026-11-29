# 0003: Memory is managed by WebAssembly GC

- Status: accepted
- Date: 2026-11-28

## Decision

Cairn objects (records, classes, enum cases, arrays, closures) are WebAssembly GC structs and arrays, collected by the host's garbage collector. Cairn ships no collector and has no borrow checker or lifetimes.

A second, narrow memory model exists for bytes and numbers that must be shared without copying: `Buffer<T>` and `Bytes` live in linear memory and can be viewed from JavaScript as typed arrays, passed to WebGPU, or handed to Rust libraries compiled to Wasm. `T` is restricted to primitive numeric types.

## Why

- Wasm GC is on by default in Chrome and Edge 119+, Firefox 120+ and Safari 18.2+, and in V8-based server runtimes (Node, Deno, Bun).
- Using the host's collector keeps binaries small (see 0007) and lets Cairn objects be passed to JavaScript as references.
- A GC removes the main source of difficulty in Rust while keeping its type system.

## Consequences

- Browsers older than the versions above can't run Cairn. There is no fallback.
- GC arrays can't be viewed as JS typed arrays, which is why `Buffer<T>` exists.
- GC references can't be stored in linear memory, so Rust interop passes buffers or opaque handles.
- Standalone runtimes depend on their Wasm GC support. Wasmtime's support needs checking before it is promised (roadmap Phase 4).
