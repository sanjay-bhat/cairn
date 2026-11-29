# 7. Runtime and hosts

Status: v0 draft.

## Compilation model

- `cairn build` compiles a whole program, including dependencies, into one Wasm module plus a small JS loader (decision 0004).
- Generic code is instantiated per type and deduplicated. Unused code is removed.
- The module carries a custom section with the program's capabilities (chapter 3) and a source map for debugging.

## Mapping to WebAssembly

| Cairn | Wasm |
|---|---|
| `record`, `class` | GC `struct`. Record fields are immutable; class fields are mutable |
| `enum` | A GC struct per case, all subtypes of one base struct with a tag field |
| `List<T>` | GC struct holding a GC array and a count |
| closures | GC struct with a function reference and captured values |
| interface values | GC struct: object reference plus vtable reference |
| `string` | `externref` JS string, or GC `i16` array (decision 0006) |
| `Buffer<T>`, `Bytes` | Linear memory region plus length |
| capabilities | Imported host functions, grouped by capability |

## Hosts

| Host | v0.1 | Notes |
|---|---|---|
| Browsers | Yes | Chrome/Edge 119+, Firefox 120+, Safari 18.2+ (Wasm GC) |
| Node, Deno, Bun | Yes | V8 or JavaScriptCore with Wasm GC |
| Edge workers (for example Cloudflare Workers) | Yes | V8-based |
| Wasmtime and other standalone runtimes | To be checked | Depends on Wasm GC maturity there (roadmap Phase 4) |

A host provides the imports for the capabilities it grants, chooses model providers for `Llm` and a directory for `Fs`, and refuses to load a program that declares capabilities it won't grant.

## Feature detection

The loader checks once at start-up and picks code paths:

| Feature | Used for | Fallback |
|---|---|---|
| JS String Builtins | Zero-copy strings | GC `i16` array, copied at the boundary |
| JSPI | `await` without rewriting functions | Compiler-generated state machines |

Both paths are always compiled in for JS targets, so a program behaves the same everywhere. Only speed differs.

## JavaScript interop

- **Typed bindings** for the DOM, `fetch`, canvas and timers ship with the standard library. Each binding declares its capability (`Dom`, `Net`, `Clock`).
- **`extern` declarations** bind other JS functions with a Cairn signature and a `uses` clause:

  ```cairn
  [Js("confetti", module: "canvas-confetti")]
  extern void Confetti(ConfettiOptions options) uses Dom;
  ```

- **`JsValue`** is the untyped escape hatch, and needs `Ffi`.
- A `.d.ts` importer that generates `extern` declarations for a subset of TypeScript comes after the hand-written bindings (roadmap Phase 4).

## Size

The size budget in [decision 0007](../docs/decisions/0007-size-budget.md) applies to every build: 20 KB compressed for hello world.
