# What a command's exit code means

For scripts, CI and agents. The native `cairn` and the one from npm end the same way, and [v0.2 promises](promises.md) that it stays so.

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
- **141** when whoever read its output has gone, as `| head` does: the number a shell gives for that. It says nothing about it, and every other command ends the same way.
- **101** when it panics, which is a bug in the program and not an answer from it. Rust ends a panic with the same number.
- **What `Main` returns**, when it returns an `int`. A `Main` that returns 2 looks like a grant refused, so pick another number for a mistake a script should tell apart.
- **130 or 143** when Ctrl-C or a request to stop ends it before it could finish cleanly. A service that computes without pausing can't hear either, so `cairn run` ends it ten seconds after the first, or a second after the second, and says so.

**What follows `--` is the program's,** as `args`: `cairn run count.crn -- notes.txt`. Nothing after it is read as an option, so a script can hand on a text it was given. The same holds for a built program: `node count.mjs -- notes.txt`.

## `cairn db migrate`

- **0** when it said what is applied and what is waiting, even if something is waiting; and with `--apply`, when all of it is applied, or already was.
- **1** when something stops it: a mistake in a migration, one changed after it was applied, tables changed by hand, a database something else is holding, one that can't be opened; and no `cairn.toml`, no `[database]` in it, or no Node 24.20 or later, as `cairn run` and `cairn test` have it. The database is as it was. The one exception is a disk that fails at the last write: then it names the copy it made, and asking again says what was applied.
- **2** when it was asked wrongly: an option there isn't, two folders, not saying `migrate`.

A script that wants to know whether anything is waiting asks for `--format json` and reads `pending`. `cairn run` ends with 2 on a database that is behind.

## `cairn db backup`

- **0** when the copy is made, and SQLite has read it through.
- **1** when there is none: a file is there already under that name, the folder isn't there or can't be written to, there is no database yet, or something is wrong with it. Nothing is left under the name you gave.
- **Stopped by a signal**, it ends as anything stopped by one does, and takes its half copy with it.
- **2** when it was asked wrongly.

A script that runs it at night should mind the 1. It is the only one who will.

## `cairn db plans`

- **0** when it said what it found, warnings or none. SQLite's words for how it runs a query may change with its version, so nothing here fails a build. A script that wants to mind them reads `warnings` from `--format json`.
- **1** when the project has an error, or no `[database]`, or Node is too old.
- **2** when it was asked wrongly.

## `cairn add`, `update`, `remove` and `fetch`

- **0** when `cairn.toml`, `cairn.lock` and the packages' files are as was asked. `cairn update` with no name also ends with 0 when it left a package as it was because the new version asks for more, and says which.
- **1** when it can't be done: no such package or version, one that isn't Cairn's, one that is younger than the week, two lines that no version fits, a version you asked for by its package's name that wants more than its line allows, an archive that isn't what the registry said, two packages that can't be in one program, no answer from the registry, no Node. Nothing is changed then: neither file, and what was fetched in vain is taken away again.
- **2** when it was asked wrongly.

`cairn fetch` is the one for CI. It gets what `cairn.lock` names and never writes to it ([chapter 6](../spec/06-modules-and-packages.md#packages-from-the-registry)).

## `cairn publish`

- **0** when the package is out, or with `--dry-run` when it could be.
- **1** when something is in the way: a line missing in `cairn.toml`, an error, a failed test, a version that is out already or that says less than what changed, no answer from the registry, a no to its question or nobody there to answer it, or npm refusing it. Nothing is out then.
- **2** when it was asked wrongly.

A script says `--yes` ([how](packages.md#8-from-ci)).

## `cairn test`

Every test it could run has to pass, and every file has to build. A file's evals are built and not run, and it says how many there are. A test that allows itself what this run doesn't grant is counted as not run, and is no failure. A package's own tests are left alone unless its folder is named. Of a package whose folder is in the project that is said, and not counted.

## `cairn test --record`

It asks a real model, which costs money, and sends real web requests, so nothing but this option does it. Requests go only to the hosts that `[run]` or a `--grant "Net(...)"` names ([chapter 5](../spec/05-ai.md#tests-with-recorded-web-calls)). Every test that names a recording gets the answers its file lacks (one that lacks a web request's sends all of its own again), and `--record=all` asks for all of them again ([chapter 5](../spec/05-ai.md#tests-with-recorded-model-calls)). The codes are `cairn test`'s: a test whose question got no answer has failed.

`--model "fast=anthropic/<model> key <NAME>"` names a model the project doesn't, or another for this run, as it does for `cairn run`.

## `cairn eval`

- **0** when every eval was measured and is worth what its `[Pass]` asks, or there were none.
- **1** when one is worth less, a row's question got no answer, a dataset can't be read, or a file doesn't build. A changed prompt is this one, until it is recorded again. An eval that allows itself what this run doesn't grant is counted as not run, and is no failure. `--no-grants` leaves out what `cairn.toml` grants, for code you haven't read.
- **2** when it was asked wrongly.

With `--live` it asks real models what the recordings lack, as `cairn test --record` does, and that costs money; `--live=all` asks everything again. It says how much at the most and waits for a `y`. Where nobody can type one, as in CI, it ends with 1 and asks nothing, unless `--yes` was given ([chapter 5](../spec/05-ai.md#from-a-recording-and-from-the-model)).

## What `--format json` says

One line of JSON, whatever the exit code, but where the command was asked wrongly or a file it was given can't be read: that is said in words, and there is none. Names are in camelCase, and one name is one kind of thing in every command: a count is never a list somewhere else.

| Command | Says |
|---|---|
| `check` | `checked` (how many files), `errors` and `warnings` (counts), and `diagnostics`, each with its `code`, `severity`, `message`, `label` (the words at the place itself), `file`, `span`, `notes` and `fixes`. A `span` has its `line` and `column`, `endLine` and `endColumn`, all from 1, and `start` and `end`, in bytes. A fix has its `message`, whether it is `certain`, and its `edits`, each a `span` and the `replacement`. A `todo()` has its `hole` as well: the `type` it needs, what is `inScope` and `nearby`, the `functions` that give one, the `locals`, the `definitions` of the types and what it is `within`. With `--watch`, `unreadable`: each `file` that couldn't be read, and its `error` |
| `test` | `passed`, `failed`, `broken` (files that don't build) and `notRun` (tests that want more than they are granted), all counts, and `files`: each `file` with its `tests`, or with the `error` that keeps it from building (`skipped`, where it can't be compiled yet). A test has its `name`, `line` and `status` (`passed`, `failed` or `notRun`), and one that ran its `ms` and what it printed, its `output`. One that failed has its `message`, `at`, `left`, `right` and `stack`, and one that wasn't run what it `needs`. `unusedRecordings`, each `file` with its `lines`, and `evalsNotRun`, where there are any |
| `eval` | The same counts and the same `files`, each with its `evals`, and `measures`: `program` on recorded answers, `model` on new ones. An eval has its `status` (also `notMeasured` and `broken`), its `score` with `low` and `high`, the `min` it has to reach, how many `rows` there are and how many were `measured`, how many `runs` each had and how many rows were right `everyTime`, the average of each of its `scores` by `name`, and the `recording`. `answered` and `graded` say which model did it, `by`, and `on` which days. Its `cases` are the rows, each with its `file` and `line`, its `score` and its `notes`. A `change` is there where it was recorded before: how many `rows` both have, how many got `better` and `worse`, the `chance` of that by luck alone, and the `verdict`. `was` is always a score before. One that wasn't run says what it `needs`, and one that is broken its `error` |
| `why` | `declarations` that need the `capability`, each with the name it `uses` it by, and in `narrower` what each of the project's own and its packages' is a narrower one of; or the `places` that rest on what was asked (`rests`), each `calledBy` others |
| `db plans` | `queries` and `warnings` (counts), and `slow`: each query's `message`, `table`, `sql`, `places` and `indexes` |

What `db migrate` and `db backup` say is in [chapter 8](../spec/08-databases.md#the-schema-is-the-migrations).

A script written for `0.1` finds these under other names there: `files` (a count, in `check`), `not_run`, `not_measured`, `unused_recordings`, `evals_not_run`; `evals` and a list called `broken` beside the counts, and an eval's `change` under `was`; `needs` and `reachedFrom` in `why`; `warnings` as the list, and `at`, in `db plans`; and, in a hole, `in` for `within`.

## What the npm command leaves out

`cairn lsp`, `mcp`, `why`, `fix` and `init` are the native command's, and so are `check --emit` and `--watch`, `build --release`, `--no-opt` and `-o`, and `run --release` and `--no-opt`. Asked for one, the npm command says where to get it and ends with 2. `cairn audit` is npm's alone, and the native command ends with 2 there too.

## `cairn check` means it builds

"No errors" from `cairn check` says that `cairn build` and `cairn test` will compile it too ([decision 0106](decisions/0106-no-errors-means-it-builds.md)). Named one file of a project, it speaks for that file. An error in a test file doesn't stop it from building the program without the tests.

With no path it checks the project it is run in. In a folder that is no project's, or given one, it checks every `.crn` file under it, each as a program of its own, as `cairn test` does; both leave `node_modules` alone.

It doesn't look at the examples in your doc comments: `cairn test` compiles and runs those.
