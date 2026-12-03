# 7. Runtime and hosts

Status: v0 draft.

## Compilation model

- `cairn build` compiles a whole program, including dependencies, into one Wasm module plus a small JS loader (decision 0004).
- Generic code is instantiated per type and deduplicated. Unused code is removed.
- Binaryen's `wasm-opt` then optimises the module with its Wasm GC passes: the highest level for release builds, a fast one for development (decision 0011).
- From Phase 3, CI tracks benchmarks against TypeScript, Kotlin/Wasm and Rust, next to the size budget.
- The module carries a custom section with the program's capabilities (chapter 3). A development build also carries `cairn.lines`, a table of which line each instruction came from, so a panic's stack names the file, line and column of every frame (decision 0034); a release build leaves it out.

## Mapping to WebAssembly

| Cairn | Wasm |
|---|---|
| `record`, `class` | GC `struct` with a field per declared field. Record fields are immutable; class fields are mutable |
| `enum` | A base GC struct holding a tag (the case's position). Each case with data is a final subtype that adds its fields; a case without data is the base struct |
| tuple | GC `struct`, one type per list of element types |
| `List<T>` | GC struct holding a GC array and a count |
| closures | GC struct with a function reference and captured values |
| interface values | GC struct: object reference plus vtable reference |
| `string` | `externref` JS string, or GC `i16` array (decision 0006) |
| `Buffer<T>`, `Bytes` | Linear memory region plus length |
| capabilities | Imported host functions, grouped by capability |

All struct types of a module are in one recursive type group, so they can refer to each other. References to them are nullable in Wasm, so locals and globals can start empty, but Cairn code never sees a null: the checker makes sure every field is set before it's read (decision 0017).

## Hosts

| Host | v0.1 | Notes |
|---|---|---|
| Browsers | Yes | Chrome/Edge 119+, Firefox 120+, Safari 18.2+ (Wasm GC) |
| Node, Deno, Bun | Yes | V8 or JavaScriptCore with Wasm GC |
| Edge workers (for example Cloudflare Workers) | Yes | V8-based |
| Wasmtime and other standalone runtimes | To be checked | Depends on Wasm GC maturity there (roadmap Phase 4) |
| iOS and Android, web view | Yes | A web app, or an app that wraps a web view (Capacitor) |
| iOS and Android, native apps | Phase 13 | A Cairn module inside a SwiftUI or Compose app, run by an embedded Wasm runtime (decision 0010) |
| Smart TVs | Device-dependent | Tizen, webOS and Android TV web apps, where the browser engine supports Wasm GC |
| Apple TV, smart watches | Not planned | No Wasm GC engine available to apps |

A host provides the imports for the capabilities it grants, chooses model providers for `Llm` and a directory for `Fs`, and refuses to load a program that declares capabilities it won't grant.

## Cryptography

Encryption, hashing and signing are done by the host's Web Cryptography API, which each host in the table offers (not yet confirmed for every algorithm on every one), and reached through `Std.Crypto` ([decision 0036](../docs/decisions/0036-cryptography-from-the-platform.md)). No keyed algorithm is written in Cairn or compiled into a program: WebAssembly can't promise that code takes the same time whatever the key; the platform's native code is written to, and keeps the key behind a handle the program can't read.

- A key is an opaque value (`AeadKey`, `SigningKey`, `KeyPair`): it has no bytes to read, and prints as `AeadKey(***)`.
- `key.Seal(data)` draws its own nonce and returns one `Bytes`; `key.Open(sealed)` returns a `Result`, and never part of the plaintext.
- What draws randomness declares `uses Random`. Hashing and verifying are host calls with no capability.

Designed, not built: the parts that hold no key arrive with `async` in Phase 4, and keys with `Secret<T>` in Phase 5.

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
- A `.d.ts` importer that generates `extern` declarations for a subset of TypeScript comes after v0.1 (decision 0033). Until then `extern` declarations are written by hand, and a tool checks them against the `.d.ts`.

## Size

The size budget in [decision 0007](../docs/decisions/0007-size-budget.md) applies to every build: 20 KB compressed for hello world.
