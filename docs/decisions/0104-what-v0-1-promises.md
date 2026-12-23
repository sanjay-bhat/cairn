# 0104: what v0.1 promises, and the Cairn a project is for

- Status: accepted (v0)
- Date: 2026-12-23

## Context

0096 asks v0.1 for a statement of what may change, a Cairn version in `cairn.toml`, and an answer for every gap in `cairn build` that names Phase 5. The rules for version numbers exist (`CONTRIBUTING.md`, `scripts/next-version.sh`): from v0.1.0, a release with a new feature or a breaking change moves the minor number, and one with only fixes the patch.

The gaps were found by trying about fifty small programs. Six shapes could be met, all in bindings to JavaScript; the other places that named Phase 5 are nets under the checker, which refuses that code first.

## Options

For the version in `cairn.toml`:

**A. A range,** as npm has (`^0.1`, `>=0.1 <0.3`). It can say what nobody knows: that a version not yet written will work.

**B. One exact version.** It repeats what `package.json` pins already, and each update touches both.

**C. The oldest that works.** One number, checked by the older compiler, which is the one that can't know what a later one added.

For a `Deque` handed to JavaScript: build it as an array, or refuse it for good. JavaScript has nothing that is one, and an array read back is a `List`.

## Decision

1. **The promise** is [docs/promises.md](../promises.md): in `0.1.x` a program that builds keeps building and means the same; what may change in any release (messages' words, step counts, a build's bytes, traces, the primer); and what may change in `0.2` (anything, listed with what to write instead). Two things hold in every version: a grant is never exceeded, and an error code keeps its meaning.
2. **`cairn = "0.1"` under `[package]`** is option C, and optional. It is read before the rest of the file, so an older Cairn says that it is too old and not that it can't read a line. A build of no release refuses nothing. `cairn new` writes its own line: `0.1`, or the whole version before 0.1.
3. **A `Deque` doesn't cross to JavaScript** (C0274): hand over a `List`.
4. **Five kinds of binding wait until after v0.1**, and their error says so: a `Buffer` of numbers other than bytes, a function JavaScript keeps, a function that waits, a function lent to a stream from the host, and a function inside another type or coming from JavaScript. The maintainer chose this on 23 December 2026. The buffers come first, since embeddings are made of them.

## Why

- **A promise someone can check.** "Things may change" gives a reader nothing to plan with.
- **Only the older compiler has to know the key now.** A 0.1 that is already installed is what will meet a 0.2 project. What a later Cairn says about an old project can be added when there is something to say.
- **The nets now say no phase brings them,** so the fuzzer reports a program that reaches one, where before it was let pass as planned work.

## Consequences

- A `feat:` commit merged after v0.1.0 makes a `0.2`. Fixes to `0.1.x` have to be fixes.
- Steps and traces aren't promised between releases, so a budget needs room and a trace needs its version kept.

## Open

- A check that holds `0.1.x` to its first promise: the corpus as v0.1.0 has it, run by every later `0.1.x`. It can only be made once v0.1.0 is tagged.
