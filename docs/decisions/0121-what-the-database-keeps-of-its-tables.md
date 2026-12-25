# 0121: The database keeps the list of what its migrations made, and needs Node 24.20

- Status: accepted (v0); it changes two points of [0113](0113-sqlite-first-and-smaller.md)
- Date: 2026-12-25

## Context

[0113](0113-sqlite-first-and-smaller.md) keeps one hash of the database's whole schema and compares it when the database is opened, and promises Node 24.15 or later. Neither has been in a release. An independent review and the first run of the tests on Node 24.15.0 each found one of them wrong:

- **Anything another tool adds stops the program.** An index a person adds to try something, or the two small tables a tool keeps to copy the database elsewhere, change the hash. The program then won't start, and the message says that the tables were changed by hand, and not which.
- **No program with a database runs on Node 24.15.** `Db.Open` is waited for, and Node's 24s can pause a program from 24.20 on. SQLite's side was ready in 24.15, and only that had been looked at.

What the database keeps of itself can't change once people have databases, so this is settled before the first release that has one.

## Options

For the tables:

1. **Keep the hash,** and name what a person may add in `cairn.toml`. Every tool then has to be listed before it is first run.
2. **Look at nothing.** SQLite refuses a statement whose table is gone. It says nothing of a column whose type changed, nor of a trigger.
3. **Keep the list itself,** and ask only that what the migrations made is still as they made it.

For Node: ask for 24.20, or have `cairn run` turn the older ones' own switch on.

## Decision

The third, and Node 24.20.

- **`_cairn_schema` holds the list of what the migrations made,** each table and index with the text SQLite keeps for it. One that is gone or different is `WrongSchema`, and the message names it.
- **Other tables, indexes and views are let be.** The authorizer lets a program use its migrations' tables only, so none of them can be read or written from Cairn, under any grant.
- **A trigger is refused wherever it is.** It changes rows that no statement of the program's names, so the check of `Db.Write` would say less than what happens.
- **A file that has tables and no migration of ours isn't taken over.** It is most likely another program's.
- **`Std.Db` and `cairn db migrate` need Node 24.20 or later,** and CI runs exactly 24.20.0.

## Why

The hash asked whether anything at all had changed. What a program needs to know is whether what it was compiled for is still there, and whether something else acts when it writes. The list answers both, and can say what is wrong.

A switch for older Nodes would work under `cairn run` and not for the file `cairn build` makes, which people start themselves. One number is easier to keep than two.

## Consequences

- An index added by hand goes when a migration makes its table again, as SQLite does. Put one that matters in a migration.
- A unique index added by hand can still make an insert `Duplicate`.
- The pages that said Node 22, or 24, for programs that wait say 24.20.
