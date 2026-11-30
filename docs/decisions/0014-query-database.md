# 0014: A small query database of our own, keyed by file content, and a test corpus beside it

- Status: accepted
- Date: 2026-11-29

## Context

The roadmap asks for "an incremental, query-based compiler from day one, so the editor, playground and CLI share it". Phase 1 milestone 4 delivers it: re-checking an unchanged file must reuse cached results. The language server (Phase 3) will ask the compiler about the same files many times a second as someone types, and the playground will do the same in a browser tab, so the way they ask has to be settled before either exists.

In Phase 1, a file depends only on its own text: there are no imports between Cairn files yet (they arrive with modules in Phase 2). Parsing a typical file takes well under a millisecond, and checking it a few milliseconds.

## Decision

**All callers go through `cairn_compiler::db::Database`.** It holds inputs, the text of each file, set with `set_file(path, text)`, and answers queries: `parse`, `analysis` (the checker's result), `diagnostics`, `outline` and `build` (the WebAssembly module). A query runs the first time it's asked and its result is kept until the text changes. `cairn check`, `cairn build` and `cairn run` already use it, and so does the test corpus.

**Results are keyed by the file's content, not its path.** Setting a file to the text it already has changes nothing. Two files with the same text share their results. A text no file has any more is kept among the 16 most recent ones, so undoing an edit gets the old results back without any work. A query's key is everything it reads, and in Phase 1 that's one text.

**`cairn check --watch` keeps one database for the whole session.** It polls the files four times a second and, when one changes, checks again. Unchanged files are answered from the database. Polling needs no dependency, behaves the same on every OS, and costs little for a handful of files. The language server will replace it in Phase 3.

| Option | Why not, for now |
|---|---|
| **Our own database, keyed by content (chosen)** | |
| [salsa](https://github.com/salsa-rs/salsa), as rust-analyzer uses | Its strength is tracking which queries read which, across many inputs. With one input per file there's nothing for it to track yet. It also adds a dozen dependencies to a compiler that must fit in 3 MB as Wasm (decision 0007), and its API is still changing between releases |
| A cache on disk between `cairn` runs | Checking a file takes milliseconds, so a disk cache would save little and add invalidation bugs (a new compiler version, a different flag). Worth revisiting for packages in Phase 8 |
| No cache; recompute on every request | Fine for the CLI, but the language server would re-check every open file on every keystroke |

**When files import each other (Phase 2), the key grows.** A query's key becomes the set of inputs it read, and each file gets an *interface* query (its public declarations, without positions). A change inside a function body then leaves the file's interface unchanged, so files that import it aren't checked again. This is salsa's "early cutoff", and the point at which adopting salsa itself gets reconsidered.

**The test corpus lives in `tests/corpus/`**, after rustc's `tests/ui`: each program sits next to the output it should produce.

- `errors/`: at least one program for every error code in `docs/errors.md`, named after it (`C0204-type-mismatch.crn`). A test fails if a code has no program, or a program doesn't produce the code in its name. The exceptions are C0118, which needs an expression 20,000 levels deep (generated in `tests/check_errors.rs`), and C0399, an internal error no program should cause.
- `run/`: programs that build and run in Node, with their expected output. A `//@ exit: N` line sets the expected exit code, and `//@ panic: message` the expected panic.
- `valid/`: programs with no errors that use features Phase 1 can't compile yet, so their only messages are C0301. One that builds fails the test: it belongs in `run/`.
- `perf/`: large or deeply nested programs. Each corpus program must check and build in under 10 seconds in a debug build.

Expected files are `.stderr` (the compiler's messages, exactly as `cairn check` prints them), `.stdout` (what the program prints), and `.fixed` (the source after applying every fix the messages offer). `CAIRN_BLESS=1 cargo test --test corpus` rewrites them, and the diff is reviewed like code. Every program without errors must build or say why not (C03xx), so an internal compiler error anywhere in the corpus fails the build.

## Consequences

- The language server and the playground get a ready-made API, and the CLI already exercises it.
- Results are only as fine-grained as a file. In Phase 1 that's enough. Finer queries (per function) come when profiling the language server says so.
- The corpus is plain files a person can read, and other tools (the language server, the playground) can run it too. The existing Rust tests stay: they check details the corpus doesn't, such as JSON output and specific fixes.
- Writing the corpus found and fixed seven problems:
  - A top-level `let` that can't be compiled yet made later top-level variables take its storage, so they failed too.
  - A function with a tuple parameter or result was reported as using "the standard library".
  - A lone `&` or `|` gave three errors instead of one.
  - A malformed number like `0x` also got "doesn't fit in `int`".
  - "`Area` takes 2 arguments, found 2" for a misspelt named argument. It now says which argument is missing.
  - A function whose last `if` has no `else` got a type mismatch instead of "can reach its end without returning" (C0213).
  - C0116 said "nested more than 1024 levels deep" for about 500 brackets, because each bracket takes two of the parser's levels.
