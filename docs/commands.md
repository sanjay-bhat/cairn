# What a command's exit code means

For scripts, CI and agents. The native `cairn` and the one from npm end the same way, and [v0.1 promises](promises.md) that it stays so.

| Code | Means | Such as |
|---|---|---|
| **0** | It did what was asked | No errors; every test passed; the program ended by itself |
| **1** | It looked, and something is wrong | An error in the program; a failed test; `fmt --check` found a file to format; a file that isn't there |
| **2** | It can't be done as asked, so nothing was begun | A command or an option there isn't; a value missing; nothing named; a program that uses what this run doesn't grant; a server whose address is taken |

A warning alone is still 0.

## `cairn run`

Until the program starts, the table holds. From then on, the code is the program's own:

- **0** when it ends by itself.
- **1** when `?` stops it with an `Err` or a `None`, or when it is out of the steps `--steps` allows.
- **101** when it panics, which is a bug in the program and not an answer from it. Rust ends a panic with the same number.
- **What `Main` returns**, when it returns an `int`. A `Main` that returns 2 looks like a grant refused, so pick another number for a mistake a script should tell apart.
- **130 or 143** when Ctrl-C or a request to stop ends it before it could finish cleanly. A service that computes without pausing can't hear either, so `cairn run` ends it ten seconds after the first, or a second after the second, and says so.

## `cairn test --record`

It asks a real model, which costs money, so nothing but this option does it. Every test that names a recording gets the answers its file lacks, and `--record=all` asks for all of them again ([chapter 5](../spec/05-ai.md#tests-with-recorded-model-calls)). The codes are `cairn test`'s: a test whose question got no answer has failed.

`--model "fast=anthropic/<model> key <NAME>"` names a model the project doesn't, or another for this run, as it does for `cairn run`.

## What the npm command leaves out

`cairn lsp`, `mcp`, `why`, `fix` and `init` are the native command's, and so are `check --emit` and `--watch`, `build --release`, `--no-opt` and `-o`, and `run --release` and `--no-opt`. Asked for one, the npm command says where to get it and ends with 2. `cairn audit` is npm's alone, and the native command ends with 2 there too.

## `cairn check` means it builds

"No errors" from `cairn check` says that `cairn build` and `cairn test` will compile it too ([decision 0106](decisions/0106-no-errors-means-it-builds.md)). Named one file of a project, it speaks for that file. An error in a test file doesn't stop it from building the program without the tests.

With no path it checks the project it is run in. In a folder that is no project's, or given one, it checks every `.crn` file under it, each as a program of its own, as `cairn test` does; both leave `node_modules` alone.

It doesn't look at the examples in your doc comments: `cairn test` compiles and runs those.
