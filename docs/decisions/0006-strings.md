# 0006: Strings have UTF-16 semantics and a host-dependent representation

- Status: accepted (v0); its rule against indexing a string, and its description of `Runes()`, are superseded by [0042](0042-a-character-is-a-string.md)
- Date: 2026-11-28

## Decision

`string` is an immutable sequence of UTF-16 code units, the same model as C#, Java and JavaScript.

- `s.Length` counts UTF-16 code units, as in C# and JS.
- `s.Runes()` iterates Unicode scalar values, and `s.Graphemes()` (planned) iterates user-perceived characters.
- Indexing a string by integer is not allowed. Use `Runes()`, `Slice` with a range, or `Split`.

The representation depends on the host:

| Host | Representation | Cost at the JS boundary |
|---|---|---|
| JS with JS String Builtins (Chrome 130+, Firefox 134+) | A JS string held as `externref` | None |
| JS without builtins (Safari support is new or disputed) | A Wasm GC `i16` array | One copy each way |
| Standalone runtimes | A Wasm GC `i16` array | Not applicable |

The compiler emits both paths and picks one with feature detection at load time.

## Why

- Strings cross into the DOM, `fetch` and model APIs constantly. Using JS strings directly makes those calls free on the main browsers.
- UTF-16 semantics match what C# and TypeScript developers already expect from `.Length`.

## Rejected

- **UTF-8 everywhere** (Rust, Go): a copy and transcode on every JS call, and `.Length` would surprise the target audience.
- **Different semantics per host:** a program must behave the same in every runtime.
