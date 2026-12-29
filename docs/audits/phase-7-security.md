# Phase 7 security audit

29 December 2026. Release v0.1.9, commit bf5ab0e. Done by an independent general-purpose agent, Claude Opus 5.6 (`claude-opus-5-6`), with no part in the phase's work. Effort: `xhigh`, as it was launched (the agent can't see its own setting).

The report below is kept as it was handed back. Its programs aren't in the repository: what they show is held by the tests the table names. Two things were added afterwards, both marked: the Status column, and rows 7-7 and 7-8, which the project's own agent found the same day in what this audit names as not covered.

**Result: 1 High, 3 Medium, 1 Low, 1 Info. No Critical.** Nothing got out of a granted folder, past a network grant, past code mode's grant, or to another owner's rows through SQL. What failed: the database's own copies aren't kept from `Std.Fs`; an answer that comes in parts brings a key past the clearing, which is the pattern of 5-4, 6-1 and 6-4 a fourth time; and two parts new in this phase have no limit on the time they take.

## Scope and method

**What was read**
- **Files:** `files.mjs`, all of it, and `std/fs.crn` in part.
- **Tests and evals:** `evals.mjs`, `hostile.mjs`, `recordings.mjs`, `testing.rs`, `eval_cmd.rs`, `test_cmd.rs`.
- **The database:** `sql/owner.rs`, `check/owner.rs`, `db-engine.mjs`, most of `db-command.mjs`.
- **Models:** the adapters, the clearing of keys and the code for answers in parts in `llm.mjs`; the trace in `loader.mjs`.
- **Supply chain:** the Action's files, and what changed since b76a698 in the workflows, the npm command, the playground and the native `main.rs`.
- **Claims:** SECURITY.md, the threat model, `promises.md`, decisions 0129, 0132, 0133, 0134 and 0137, chapters 5, 7 and 8 of the spec in part.

**What was run**, on Node 24.20.0 on an Intel Mac, with a release build and an npm package both made here from this commit. The published packages were not downloaded. Every program named below is in the scratch folder handed over with this report.

| What | Result |
|---|---|
| `own/sql.mjs`: 64 statements and schemas that try to reach another owner's rows; `own/make.mjs`, `own/make2.mjs`: about 30 ways to come by an owner that isn't yours | none reached a row, none made an owner. Many statements were refused because Cairn's SQL leaves the form out, not by the owner check |
| The project's `test-owners.mjs`, seeds 70701 to 70703 | 120,000 statements, 14,023 tied, 0 reached others' rows |
| `test-sql.mjs` (seed 70701), `test-files.mjs` (two ways), `test-db.mjs`, `test-llm.mjs`, `test-action.mjs`, `test-codemode.mjs` | all passed |
| The fuzzer, seed 70729 | 18,903 changed programs, no broken promise |
| `fold/`: 17 paths and 7 other calls against `Fs.In` and a grant, links among them | none got out |
| `keys/run.mjs`, `keys/openai.mjs`: a stand-in for a provider that repeats its key in every place of an answer, whole and in parts, over 10 programs | 7-2 |
| `keys/http.mjs`: 5-4 and 6-1 again, 10 mixes of libraries, a model's key and a `--secret` | held |
| `keys/record.mjs`: what `cairn test --record` and `cairn eval --live` keep | held |
| `cm/run.mjs`: 31 programs in code mode, nearly all hostile | none reached past its grant; those that ran ended in their budget. 5 were badly written and only met the checker |
| `web/`: 22 hostile requests, 2,000 half-sent ones, and 13 ways to keep one caller's state for the next | held. `Llm.Used` compiles in a handler, as the spec says it may |
| `mcp/attack.mjs`: 19 messages to a tool server over standard input | held |
| `host/`: a copied project whose database, migration, dataset and `cairn.toml` lead outside by a path or a link | all refused |
| `evjs/`: a project with JavaScript of its own under `eval --no-grants`, `eval`, `test`, `check`, `build` and `cairn mcp`'s `test` | not run by any |
| `tr/`: file names, paths, a query, text and an argument, looked for in a trace; a trace in a granted folder, and over another file | none in it; both refused |
| `gen.mjs`, `dos/gen2.mjs`, `dos/falls.mjs`, `genplans.mjs`, `slow/`: projects large in one way each | 7-3, 7-4 |

Every stand-in was on 127.0.0.1. No real model, key or outside service was used.

**Not covered**
- **How the native commands write their own files** (`cairn fix`, `fmt`, `init`, `new`, `build`). This was begun by reading and left unfinished: a safety check on the auditing agent stopped its work there, and it didn't go back. Nothing is claimed about it either way. *(Looked at afterwards: 7-7. `fmt` and `fix` change no file that a folder only links to, `init --agent` refuses a link, and `new` writes only into a folder that is new or empty.)*
- Linux, Windows, Deno, Bun, workerd and any browser. The playground's and the site's changes were read, not run. The Linux way of holding folders was read, not run.
- The published npm package and native releases, and the release workflow as it runs.
- `check/tool.rs`, `check/evals.rs`, `sql/looks.rs`, `services.rs`, `lsp.rs` and most of the SQL parser weren't read closely. `db.mjs`, `db-sqlite.mjs` and `mcp.mjs` were run, not read.
- 5-2, 5-3 and 5-5 to 5-10 weren't tried again.

## Findings

| ID | Severity | Where | What, and how to reproduce | Status |
|---|---|---|---|---|
| 7-1 | High | crates/cairn-compiler/src/codegen/files.mjs:121-122 (`FILES_BESIDE`, `filesDatabaseIs`) | **A program granted only a folder reads everybody's rows from the database's copy, and can write over the copy or delete it.** `Std.Fs` holds back the database and its `-wal`, `-shm` and `-journal`. `cairn db backup`, and `cairn db migrate --apply` on a database that is there, leave `shop.db.backup-<time>` beside it, which isn't held back. With `Fs.Read(./data)` and no `Db`, the program was refused `shop.db` and read all 16,384 bytes of the copy, another customer's row among them. `7-backup-run.sh`, `7-backup-output.txt`; `dbcopy/del.crn` for writing and deleting. | Fixed in 45d8dbf, test `a copy of the database beside it isn't reached either` (scripts/test-files.mjs), whose `--defences` takes each part of the fix away |
| 7-2 | Medium | crates/cairn-compiler/src/codegen/llm.mjs:577 (`gives` of `LLM_STEPS`), 874 (`llmStreamed`) | **With `chat.Stream`, a key in a tool call's arguments, or in thinking that is kept, isn't cleared.** The same answer through `chat.Text` gives `***`. The tool is handed the key whole, and `chat.Save()` writes it out. Both adapters. `keys/openai.mjs` (output in `keys/openai.out`); `ONLY=chatstream,chatplain MODES=cut3,thinking node keys/run.mjs`. | Fixed in 31b00ce, test in scripts/test-llm.mjs that puts the key in every place of an answer, for every way of asking, whole and in pieces of 1, 5 and 1,000 characters; `--defences` takes the fix away |
| 7-3 | Medium | crates/cairn-compiler/src/sql/owner.rs:838 (`owe_falls`) | **A project of 293 KB holds the compiler for 30 seconds.** Each `delete` or `update` of a table walks every foreign key that leads to it again. 300 owned tables with 10 keys each, and 1,000 one-line deletes, took 32 s; with no owners 5.3 s, and with one delete 0.1 s. `cairn mcp` answered a `ping` after 30.4 s. `dos/falls2.mjs`, `dos/mcp.mjs`. | Fixed in 5cadd49, test `thousands_of_statements_over_thousands_of_foreign_keys` (crates/cairn-compiler/tests/hostile.rs) |
| 7-4 | Medium | crates/cairn-compiler/src/codegen/db-command.mjs (`dbPlans`) | **`cairn db plans` runs a project's migrations with no limit on time, and what it started outlives it.** 1.3 KB of SQL that joins a table of 100 rows to itself 8 times never ended. After SIGTERM or SIGKILL to `cairn`, its Node process went on at 100% of a core with nobody to stop it. Ctrl-C in a terminal does end both. `slow/run.sh`, `slow/out.txt`. | Fixed in a49292d, tests `what_a_command_started_is_over_when_it_is` and `plans_that_take_too_long_are_given_up_on` (crates/cairn/tests/db/plans.rs) |
| 7-5 | Low | action/README.md:28, 36, 42 | **The Action's instructions pin it to v0.0.68.** That release's `action.yml` has no `evals` input, which the same page documents, so whoever copies the example gets no evals. It is also from before the fixes of 6-1 and 6-2, first released in v0.1.4. Read, and checked against the tags. | Fixed in dbeb615, held by scripts/check-install-version.py, which now reads the Action's pages too |
| 7-6 | Info | files.mjs (`FILES_PROJECT`); decision 0132, point 6 | **A grant to write may hold `evals` and `recordings`.** A program with `Fs(./evals)` and `Fs(./recordings)` changed both; `Fs(./tests)` is refused. What is there decides whether the next `cairn test` or `cairn eval` passes. The host has to grant those folders by name, so this is a choice to write down more than a hole. `ev/`. | Accepted: they are data and not code, a host names them by hand, and refusing them would break programs that work. Written down in the threat model and in chapter 7 of the spec |
| 7-7 | High | crates/cairn/src/main.rs (`write_program`, `types_command`, `tools_command`); npm/cairn-lang/cli.mjs | *Added afterwards.* **Building a copied project could write a file outside it.** The three files of `cairn build` go beside `cairn.toml`, under the package's name, and a copied project may bring a link of that name. A link to a file that wasn't there yet, or was empty, was written through. What is written holds the program's own text, so `p.wasm` as a link to a list of SSH keys gave a file that `ssh-keygen` reads the author's key from. `cairn tools` did the same, and `cairn types` wrote over whatever was there. The npm command too. High and not Critical, because it takes a list of keys that isn't there yet, and a machine that lets people in with one. | Fixed in 438403e, test `nothing_made_goes_through_a_link` (crates/cairn/tests/links.rs), and the same for the npm command in scripts/test-npm.mjs |
| 7-8 | Low | crates/cairn-compiler/src/testing.rs (`RUNNER`); crates/cairn/src/snippet.rs | *Added afterwards.* **More that outlived its command, as in 7-4.** A `cairn test` that was killed while a migration ran for a test left its Node process at 100% of a core, and so did a `cairn mcp` that was killed while a snippet looped, whose limit only the server kept. | Fixed in a49292d, tests `killing_the_command_stops_the_migration_a_test_was_waiting_for` and `killing_the_server_stops_the_snippet_it_was_running` (crates/cairn/tests/mcp_process.rs) |

### More on each

**7-1, the database's copies**
- **Who:** whoever wrote the program, a model or a package's author, where the host granted a data folder and not the database.
- **Why High:** the threat model says "The database is `Std.Db`'s alone", so a host has a reason to think that `Fs.Read(./data)` is safe beside `data/shop.db`. That is where the examples and the guide put it, and every `migrate --apply` after the first makes a copy. It goes round `Db`, and round `EveryOwner`, which decision 0129 rests on.
- **Against it:** the threat model does say that the copies hold everything and should be kept as carefully. It says so of git and of other people's accounts, not of a program's grant.
- **Fix:** hold back every name in the database's folder that starts with the database's own name and a dot, `.backup-` and `.partial` among them, for reading, listing, writing and deleting. Say in chapter 8 that a copy put elsewhere with `--to` isn't known for one.

**7-2, a key in an answer that comes in parts**
- **Who:** a provider, or a gateway to one, that repeats what it was sent. The program then has the key without `Reveal`, and can send or store it.
- **Why:** an answer sent whole is cleared as it arrives. In a stream, each event holds a few characters of the arguments, so there is no key to find until they are joined, and nothing looks again after that. The comment at `gives` says so: "A call isn't."
- **Why Medium and not High, as 6-1 was:** 6-1 needed a log page that a program could read by itself. This needs the model's own endpoint to put the key into a tool call.
- **Fix:** clear the whole answer that `llmStreamed` puts together before it is read, as one sent whole is. Then add the stand-in's test for each place in an answer and each way of asking, so that the next way of asking is held to it from the start.

**7-3, the time an owner check takes**
- **Fix:** what a deletion or a change reaches depends on the table, the columns and the schema, and not on the statement. Work it out once for each and keep it, and build the list of keys that lead to each table once a schema.

**7-4, `cairn db plans`**
- **Who:** whoever wrote a project that somebody, or an agent, then looks at. The command says it never opens the database, so it reads as safe to try.
- **Fix:** run it under the watch that `Std.Db`'s own process has: a limit on time, and an end when whoever started it is gone. `cairn db migrate --apply` also outlives a `cairn` that is stopped by a signal; there a person chose to run it, but the same watch would serve.

**7-7, a build that writes through a link** *(added afterwards)*
- **Who:** the author of a project that somebody copies and builds. `cairn build` runs nothing of it, so it reads as safe to try.
- **What held already:** a file that is there and that no build wrote was refused, whatever the link, since v0.1.4. The database's file, `AGENTS.md` and recordings were never written through a link that leads out.
- **Fix:** no command writes what it makes through a link, wherever that leads.

## Since the last audit

- **6-1 and 5-4** (keys left in answers): hold in all 10 mixes of libraries tried, with a model's key and with a `--secret`. The pattern is back in 7-2.
- **6-2** (wide records asked for): holds. 200 questions for a record of 1,000 fields took 0.07 s.
- **6-3** (tools that call each other): holds. 2,000 took 0.19 s.
- **6-4** (`chat.Save()` keeps a key in two parts): holds for an answer sent whole. 7-2 is the same for one that comes in parts.
- **6-5** (a project grants itself what it likes): SECURITY.md and the threat model now say so.
- **5-1** (long names): holds. Two names of 20,000 letters took 0.01 s.
- **Got worse:** nothing that was sound at the last audit was found broken. 7-1 to 7-4 are all in parts built since then: `Std.Fs`, `chat.Stream`, tables with an owner and `cairn db plans`.
