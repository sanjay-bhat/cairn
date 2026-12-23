# 0106: "no errors" means it builds, and nothing is ignored

- Status: accepted (v0)
- Date: 2026-12-23

## Context

An independent review asked what stands between release v0.0.66 and v0.1.0. It found the language and code mode sound, and four things that v0.1's promises ([docs/promises.md](../promises.md), decision 0104) would have frozen while they were untrue:

1. The release script could not make v0.1.0. It gave the next `0.0.x` whatever the commits said, and a tag made by hand starts no build and can't be moved or deleted.
2. `uses = []` in `cairn.toml` read like a limit and was ignored, as was every table and key Cairn doesn't know, misspelt ones among them.
3. The native command and the npm one ended differently for the same mistake, no page said what an exit code means, and the npm `fmt` dropped an option it didn't know and rewrote the file.
4. `cairn check` said "no errors" of programs `cairn build` refuses (C0301), such as one with a function inside a function.

## Options

For the fourth:

**A. Say so in the docs.** "No errors" would mean "the types are right".

**B. Teach the checker each gap.** Fast, and a list that has to be kept equal to what the code generator can't do.

**C. Build it.** `check` runs the code generator over what has no errors, writes nothing, and reports what it refuses.

For the second: a warning for what isn't read, or an error.

## Decision

1. **`cairn check` builds what has no errors** (option C), a program and its tests, and reports what the build would refuse, C0301 among it. `cairn mcp`'s `check` does the same, so an agent isn't told that its work is done when it doesn't build. A project's program is built when none of its own files has an error, whatever its tests have; the tests are built when no file has one. Each refusal is said of the file it is in. Since `check` now makes the code, generic code has a limit on what its copies come to, and not only on how many there are: a file of 60 KB could take it past 40 seconds. Examples in doc comments are `cairn test`'s, and the page says so. The language server doesn't: it answers at every keystroke.
2. **`cairn.toml` may hold only what Cairn reads.** Any other table or key is an error that names it, with the nearest one there is; so are a line that isn't `name = value`, and a key or table that is there twice. `uses` under `[package]`, `[dependencies]` and `[llm]`, which the design has and nothing reads, are refused by name until something does.
3. **Exit codes mean the same everywhere** ([docs/commands.md](../commands.md)): 0, it did what was asked; 1, it looked and something is wrong, in the program or its files; 2, the command can't be carried out as it was given, and nothing was begun. `cairn run` ends with the program's own code once the program has started. `cairn --help` lists only the commands there are.
4. **The npm command** has `check --format json`, formats folders and a project as the native one does, and refuses an option it doesn't have.
5. **A commit names a release** where the rules don't: `Release-As: 0.1.0`, among the trailers that end its message, so a message that only quotes the line names nothing. The newest counts, so a wrong one is put right by the next commit. It has to be one version, later than the last, or CI fails and the release stops before anything is built. No tag is made by hand.

## Why

- **A promise is worth what checks it.** With C, the two commands can't drift: there is no list to forget. The fuzzer already held the compiler to this sentence, with gaps that are planned let off.
- **An ignored line is a lie told quietly.** Someone who writes `uses = []` believes the package is limited. An error now also keeps the name free: reading it later breaks nobody.
- **The version is said in what is reviewed.** `Release-As:` arrives by the pull request the maintainer approves, and the same jobs build v0.1.0 that built every version before it.

## Consequences

- `check` takes longer by the time the code generator does; the numbers are in the journal.
- The examples that ask a model (`examples/08` to `10`) don't check until the AI library is built. Their types are still checked, and nothing else may be wrong with them.
- A `cairn.toml` with a line of its own for another tool is refused.

## Open

- What the design's `uses` under `[package]` will hold a package to, when packages exist.
