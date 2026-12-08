# 0069: `extern` as built, first cut: checked bindings, and what crosses first

- Status: accepted (v0)
- Date: 2026-12-07

## Context

Decision 0048 designed `extern`; decision 0063 said where a run's JavaScript modules come from; decision 0068 said how values must cross. Milestone 6 builds them. This record says what building the first part settled, as decision 0061 did for the `uses` check: the builder's calls, each the stricter reading where there were two, and what is left for the next part.

Before this, an `extern` was parsed and then ignored: a call to one was "unknown name", and the code generator refused it.

## Decision

### Checking

- **An `extern` is a function like any other to the checker**: collected with the program's functions, so calls to it are checked and its `uses` clause is charged to its callers, and held by the rest of the program as a value like any function.
- **`[Js(...)]` says what it binds**: the JavaScript name, or the Cairn name when it is left out; `module:`, the module that exports it; and `true` for `signal:` (only on an `async extern`), or for one of `method:`, `get:` and `set:`. A global's name may have dots (`"Math.hypot"`). The errors are C0270 (no attribute) and C0271 (one written wrong). `module` is a reserved word, and a label may be one, since a label declares nothing.
- **C0272**: an `extern` with no `uses` clause. **C0273**: one with no module, or one that binds a member, without `Ffi`. Both fixes write `Ffi`, as a guess, since a narrower capability may be right.
- **C0274**: a type that can't cross, checked when the program is: a `Task` or a `Stream` (an `async extern` gives what its promise settles to), a function that never returns, and a field named `__proto__`, or `kind` on an enum case (decision 0068).
- **C0275**: a function that comes from JavaScript, in the result or passed by JavaScript to a function Cairn handed it, whose type doesn't say it uses at least what the binding does.
- **C0276**: in a project, an `extern` whose module `cairn.toml`'s `[modules]` doesn't list. The compiler's project layout carries the list, so the language server and `cairn mcp` say it too.

### Crossing, first cut

- **Each `extern` is an import, in a namespace of its own module**: `js:shapes` for the module `shapes`, `js:` for a global. The loader fills a namespace only with what the host handed over, so the engine refuses a module that wasn't given, whatever the program's own sections say (decision 0068).
- **A `cairn.externs` section** lists each binding: its import, module, JavaScript name, and the kinds of its parameters and result. `cairn build` keeps it through `wasm-opt`, as it does `cairn.uses`.
- **This cut crosses `int`, `byte`, `long`, `float`, `double`, `bool`, `string` and `void`.** A value coming back is checked as it is, never converted: an `int` is a whole number in range, a `long` a `bigint` that fits, a `bool` a real boolean. One that isn't stops the program, naming the binding: `parseInt("x")` bound as an `int` is `NaN`, a panic where a conversion would have made it 0. A JavaScript exception does the same. A `Result<T, JsError>` result, which would make both an `Err`, comes with the next cut.
- **A global is reached through own properties** from `globalThis` (`Math`, then `hypot`), and called with its owner as `this`. A module's export must be its own property and a function.
- **While a binding runs, the program can't be entered again**: the loader's `call` refuses. The built-ins the loader relies on are taken when it loads (decision 0068).
- **`cairn run` hands modules over**: in a project, those `[modules]` lists that are files in the project (`./js/shapes.mjs`, which can't lead out of it); for a file on its own, `--module shapes=./shapes.mjs`. A module the program binds and the run wasn't given stops it before it starts, with the line to write. The loader's `run()` takes `--module name=url`, so a built program started from a command line takes the same.

### Left for the next cut

Records, lists, options, tuples, maps, enums and `Result<T, JsError>` crossing, with each value read once and only own properties (decision 0068); `Bytes` copied; functions handed to JavaScript and revoked after the call; `async extern` and `signal:`; `extern class` and member bindings; `JsValue`; npm packages in `[modules]`, pinned by version and hash; Node's permission model for `cairn run`. Each is refused today with C0301, which names it, and the fuzzer lists them as known gaps until they are built.

## Why

- **One function to the checker** keeps every rule of 0061 working for bindings with nothing new: what an `extern` uses is charged where it is called, as for any function.
- **The namespace per module** makes the grant something the engine enforces, not only what the loader compares; a tampered section can't reach a module the host didn't hand over.
- **The narrow first cut** is the whole path, from a declaration to a value checked in the loader, for the simplest values. Every later type goes through the same section, the same wrappers and the same refusals.
- **Files first, npm next**: a file in the project is already reviewed in its diffs; an npm package needs the pinning of decision 0068, which comes with milestone 7's npm work.

## Consequences

- Spec chapter 7 names the codes; chapter 6's `[modules]` says files are handed over now and packages from milestone 7.
- `run/extern-globals` runs on every host CI promises; `run/extern-wrong-shape` holds the panic; `projects/bindings` runs a project with a module from a file; `projects/C0276-unlisted-module` holds C0276.

## Open

- Whether a binding's wrong shape should be a panic, or always a `Result`, when the next cut makes `Result<T, JsError>` possible: kept a panic, as chapter 7 says, unless that cut finds otherwise.
