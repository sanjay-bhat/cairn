# 0063: What a run is granted, and where its JavaScript modules come from

- Status: accepted (v0)
- Date: 2026-12-07

## Context

Chapter 3 says a host grants capabilities when it loads a program, and refuses one that declares more than it grants. Decision 0048 says a program reaches only the JavaScript modules its host hands it. Both describe a page or a server that embeds a Cairn module and calls the loader's `instantiate()`.

Neither says what happens at a terminal. `cairn run app.crn` is a host too: it starts Node and runs the loader. Until now the question couldn't come up, because nothing a program could run used a capability. Milestone 6 builds `extern` next, and with it the first programs that reach outside themselves, so the two questions need answers before the first binding runs:

1. When someone types `cairn run` and the program declares `uses Net`, who grants it?
2. An `extern` names a module (`module: "canvas-confetti"`). Where do `cairn run` and `cairn test` get it?

## Options

**Grants.**

1. **Nothing unless asked.** `cairn run` grants nothing. A flag or a line in the project's manifest grants a capability, and a program that declares more is refused before it starts.
2. **Whatever the program declares.** As Node or Python run a script. The `uses` check still holds inside the program and against a page or a server.
3. **Whatever it declares, and say so.** The second, with a line at the start naming what was granted.

**Modules.**

1. **Listed in `cairn.toml`.** A table maps each name to an npm package or a file in the project. Only listed modules are handed over.
2. **Resolved as Node resolves them.** Any name an `extern` writes is imported from `node_modules` or a path.

## Decision

Chosen by the project's owner: the first of each.

### Nothing is granted unless the host says so

- **`cairn run` grants nothing by default.** `cairn run --grant Net app.crn` grants a capability; the flag can be given more than once, or with a list (`--grant Net,Db.Read`). In a project, `cairn.toml` can hold the same list, and the two add up:

  ```toml
  [run]
  grant = ["Net"]
  ```

- **A program that declares a capability that isn't granted is refused before any of it runs**, with exit code 2 (the code for "this host can't run this program", as for a program that waits on a host that can't). The message names each missing capability and gives both ways to grant it.
- **A grant covers what is narrower**, as a `uses` clause does: `Db` grants `Db.Read`. A grant the program doesn't declare does nothing.
- **The loader holds the rule, and `cairn run` is one more host.** `instantiate({ grant: ["Net"] })` in a page or a server. A built program started directly takes the same flag: `node app.mjs --grant Net`. `cairn run` passes its own flags and the manifest's list on.
- **What the program declares is in the module**: its list of capabilities, in a custom section (`cairn.uses`), one to a line. It is the entry file's `uses` line and, for a library, the clauses of its exported functions (decision 0048).
- **`cairn test` gives every test its four** (`Clock`, `Random`, `Llm` and `Db`, each a stand-in, chapter 3) with no flag. A test's `[Allow(Net)]` is the test asking; the run still has to grant it, with `cairn test --grant Net` or

  ```toml
  [test]
  grant = ["Net"]
  ```

  A test that allows itself a capability the run doesn't grant isn't run. It is counted and named in the summary with the flag that would run it, and it doesn't fail the run.
- **`cairn mcp`'s `run`** is unchanged: it grants nothing and has no way to.

### A JavaScript module comes from the project's list

- **`cairn.toml` lists the modules the project's bindings may name**, each with where it comes from: an npm package's name, or a file in the project.

  ```toml
  [modules]
  "canvas-confetti" = "canvas-confetti"    # an installed package
  "shapes"          = "./js/shapes.mjs"    # a file in the project
  ```

- **`cairn run` and `cairn test` hand the program the listed modules its `extern` declarations name, and no others.** A file's path starts with `./`, is read from the project's folder and can't lead out of it.
- **In a project, an `extern` that names a module the manifest doesn't list is an error when the project is checked**, with the line to add. So a new JavaScript dependency is a line in a diff before it is a call.
- **A file on its own has no manifest**: `cairn run --module shapes=./shapes.mjs app.crn` hands one over. One that isn't handed over is refused when the program loads, as chapter 7 says of every host.
- **Handing a module over is vouching for it** (decision 0048): the module's section in the program lists what the bindings to it claim to use, and those capabilities are in the program's list like any others, so they need granting too.

## Why

- **The `uses` line is the program's word, and a grant is the host's.** If running a program grants what it asks for, an agent that writes `uses Net` and a person who types `cairn run` have between them given the program the network with nobody deciding to. With the grant separate, the check's promise ("a program with no errors declares everything it reaches") ends in something: what it declared is compared with what somebody allowed.
- **The cost is one line for each project**, written once, in a file that is reviewed. A program that prints and computes needs nothing and runs as before.
- **A list of modules makes a JavaScript dependency visible** where a Cairn one already is (decision 0008). Node's resolution would let any `extern`, in any file or later in any dependency, pull in whatever is installed. Phase 8's lockfile, which approves a module a package adds as it approves a capability (decision 0048), builds on this list.
- **Checked in a project, held at load everywhere.** The manifest is there to read when a project is checked, so the error can come early and name the line. The loader's refusal is the one that can't be skipped.
- **A test that isn't granted isn't run, and doesn't fail**: a contributor without the network grant can still run the suite, and the summary says what was left out. A project that wants them in CI writes the grant in its manifest.

## Consequences

- Chapter 3's "At run time" says what `cairn run` and `cairn test` grant. Chapter 6's manifest gains `[run]`, `[test]` and `[modules]`. Chapter 7's loader takes `grant` and `modules`.
- The loader reads `cairn.uses` when it reads `cairn.needs`, before the program starts.
- `run/uses.crn` in the corpus declares capabilities: the corpus runs it with them granted.
- How `extern` itself is built (its errors, what crosses, `JsValue`) is recorded when it is built, as decision 0061 did for the `uses` check.

## Open

- A grant that is narrower than a capability (which hosts `Net` may contact, which folder `Fs` sees): Phase 5, with scoped capabilities.
- Whether `cairn build` should refuse a project whose `[run]` list doesn't cover the program. Today the manifest's list is read only when the program is run.
