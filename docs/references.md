# Reference projects

Open-source languages on GitHub to study before building each part of Cairn. Read how they solved it, then decide; Cairn's decision records say why it differs where it does. Don't copy code without checking the licence (most are MIT, Apache 2.0, or both).

## Closest overall

| Project | Why it's close | Look at |
|---|---|---|
| [gleam-lang/gleam](https://github.com/gleam-lang/gleam) | A compiler in Rust with one CLI for build, format, language server and packages, and the compiler built to Wasm for the browser | The crate split (`compiler-core`, `compiler-cli`, `language-server`, `format`, `compiler-wasm`); `exhaustiveness`; error messages; snapshot tests; `RELEASE.md`; `deny.toml` |
| [moonbitlang/core](https://github.com/moonbitlang/core) | Rust-style types on Wasm GC, also aimed at AI development: Cairn's closest competitor | The standard library's shape, Wasm GC output, what they emphasise |
| [JetBrains/kotlin](https://github.com/JetBrains/kotlin) | Kotlin/Wasm targets Wasm GC; a mature compiler and spec | `wasm/`, `spec-docs/`, `benchmarks/` |
| [microsoft/TypeScript](https://github.com/microsoft/TypeScript) | A typed language whose tooling sets the bar for editor support | Baseline tests, `tsserver` (the editor protocol), issue templates, `AGENTS.md` |

## By roadmap phase

| Phase | Part | Study |
|---|---|---|
| 1 | Error messages and JSON diagnostics | [rust-lang/rust](https://github.com/rust-lang/rust) (`--error-format=json`, machine-applicable suggestions); [elm/compiler](https://github.com/elm/compiler) (friendly wording) |
| 1 | Exhaustiveness | Gleam's `compiler-core/src/exhaustiveness`; rustc's pattern analysis |
| 1 | Incremental compiler (milestone 4) | [salsa-rs/salsa](https://github.com/salsa-rs/salsa) and how [rust-lang/rust-analyzer](https://github.com/rust-lang/rust-analyzer) uses it |
| 1 | Test corpus (milestone 4) | rustc's `tests/ui` (each test program next to its expected `.stderr`); TypeScript's baselines; Gleam's snapshot tests |
| 1, 2 | Wasm output and optimisation | [WebAssembly/binaryen](https://github.com/WebAssembly/binaryen) (`wasm-opt`); [bytecodealliance/wasm-tools](https://github.com/bytecodealliance/wasm-tools) (`wasm-encoder`, the validator) |
| 3 | Language server | rust-analyzer; Gleam's `language-server`; TypeScript's `tsserver` |
| 3 | Formatter | Gleam's `format`; rustfmt |
| 3 | Highlighting grammars | [tree-sitter/tree-sitter](https://github.com/tree-sitter/tree-sitter) and existing `tree-sitter-*` grammars |
| 3 | Playground (compiler in the browser) | Gleam's `compiler-wasm` |
| 4 | JS interop, hosts | [denoland/deno](https://github.com/denoland/deno) (a Rust tool hosting JS and Wasm); Kotlin/Wasm's JS interop |
| 5 | Permissions | Deno's `--allow-net` style permissions; WASI's capability model |
| 8 | Packages from git, lockfiles | Gleam's `hexpm` and `dependency`; Go modules; Deno's imports |
| All | Language change process | [rust-lang/rfcs](https://github.com/rust-lang/rfcs); [swiftlang/swift-evolution](https://github.com/swiftlang/swift-evolution) (proposal templates) |
| All | A C#-style compiler | [dotnet/roslyn](https://github.com/dotnet/roslyn) (syntax trees, diagnostics, code fixes as a first-class API) |

## Notes

- [roc-lang/roc](https://github.com/roc-lang/roc) began as a Rust compiler with a Wasm backend and has since been rewritten in Zig; its design notes on compile speed are still worth reading.
- Before starting any phase, skim how two of these projects handle that phase's main problem, and mention them in the phase's decision records.
