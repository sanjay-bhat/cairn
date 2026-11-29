# 0013: Code generation writes Wasm directly and checks it before writing a file

- Status: accepted
- Date: 2026-11-29

## Context

Phase 1 milestone 3 turns checked programs into WebAssembly: numbers, booleans, functions, locals, control flow, and enough of `string` to print results. Decisions 0003, 0006 and 0011 already fix the target (Wasm GC), the string representation and the optimiser (`wasm-opt`). This record covers how the compiler produces the module and what a module expects from its host.

## Decision

**The compiler encodes Wasm itself, with `wasm-encoder`, straight from the syntax tree and the checker's types.** The checker records the type of every expression it checks (`check::Analysis`), and code generation reads those types; it doesn't infer anything again. There's no intermediate representation yet: one arrives when Phase 2 needs it for closures, generics and pattern compilation.

| Option | Used by | Why not |
|---|---|---|
| **`wasm-encoder` (chosen)** | wasm-tools, Wasmtime, many Rust compilers | |
| Binaryen as the backend, through its C API | AssemblyScript, older Kotlin/Wasm | A large C++ dependency, and the compiler must fit in 3 MB for the playground (decision 0007). Binaryen stays the optional optimiser |
| Write WAT text, then assemble it | Teaching compilers | Slower, and text loses nothing we need |

**Every module is validated with `wasmparser` before it's written.** Invalid output is an internal compiler error (C0399), never a file that fails later in an engine.

**Integer overflow traps** (spec chapter 2), through small helper functions the engines and `wasm-opt` inline: `int` arithmetic is done in 64 bits and checked to fit, `long` addition and subtraction check the sign bits, and `long` multiplication checks `(a * b) / b == a`. Division by zero and `int.MinValue / -1` trap in Wasm itself. Narrowing conversions such as `int(x)` trap when the value doesn't fit.

**Strings are JS strings held as `externref`**, using JS String Builtins: `wasm:js-string` functions and string constants imported from the `'` module (decision 0006). Node 24, Chrome 130 and Firefox 134 implement them natively. The loader passes JavaScript versions of the same functions, so engines without builtins run the same module, more slowly. The GC `i16` array representation for standalone runtimes comes with them (roadmap Phase 4).

**What a module imports from its host**, under the `cairn` module name: `print`, `write`, `panic`, `trap`, number-to-string conversions, and `fmod` (Wasm has no floating-point remainder). Numbers print the way JavaScript prints them, the shortest text that reads back as the same number (`0.1`, `1e+21`, `NaN`); a `float` prints as the shortest text that reads back as the same `float`.

**What `cairn build` writes:** `<name>.wasm` and a loader, `<name>.mjs`. `node <name>.mjs` runs the program, and JavaScript can `import { run, instantiate }` from it in Node or a browser. The module exports `main`, which runs the top-level statements or the `Main` function (an `int` result becomes the exit code), and every `public` function by name. A panic prints `panic: <message>` and the Cairn functions on the stack, and exits with code 101, as Rust does.

**`wasm-opt` runs when it's installed:** `-O1` and function names for development builds, `-O3` for `--release`. CI installs it, so optimised builds are tested on every push.

**Code that needs a later phase is an error, not a crash:** C0301 says what can't be compiled yet and which phase brings it, once per piece of code. `cairn check` still checks all of it.

## References

- [bytecodealliance/wasm-tools](https://github.com/bytecodealliance/wasm-tools): `wasm-encoder` and the validator.
- [WebAssembly/binaryen](https://github.com/WebAssembly/binaryen): `wasm-opt` and its Wasm GC passes.
- Kotlin/Wasm and dart2wasm: JS String Builtins with a JavaScript fallback in the loader.
- MoonBit: a compiler that emits Wasm GC directly, without Binaryen in the pipeline.

## Consequences

- Top-level `let`s are Wasm globals, so functions can read them. A function called before the top-level code reaches a binding sees zero, `false` or an empty reference. The checker should reject such calls; until it does, this is a known gap.
- Number formatting differs from C# in places (`1e+21` where C# prints `1E+21`). The standard library's formatting (Phase 2) decides whether to match C#.
- Without an IR, code generation is one pass over the tree. That's enough for Phase 1; Phase 2 adds lowering steps for closures, generics and nested patterns.
