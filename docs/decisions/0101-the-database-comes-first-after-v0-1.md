# 0101: the database is the first work after v0.1

- Status: accepted (v0); it settles what [0096](0096-v0-1-ends-at-phase-5.md) left open, the first theme after v0.1. The design of the database ([0043](0043-databases.md)) doesn't change
- Date: 2026-12-22

## Context

0096 ended v0.1 at Phase 5 and moved `Std.Db` past it. It expected the typed model call to come first afterwards, and said that wasn't settled.

An idea for a showcase raised it again: an atlas of the human body with Cairn behind it ([the note](../research/2026-12-22-body-atlas.md)). The maintainer asked whether the database should come before v0.1 after all.

## Options

**A. Before v0.1.** A larger first release. 0043's design holds a SQL parser and a model of the schema in the compiler, migrations, permissions the engine enforces too, previews, caps on rows and a fresh database for each test: several milestones, where one that is certain and one that may be dropped are left. It wouldn't help v0.1 pass its test, which is running a model's program safely.

**B. First after v0.1, before the typed model call.** v0.1 keeps its size and its date. Anything with accounts or saved work waits for one release and no longer.

**C. When a user or a measurement asks**, as 0096 has it for everything it moved.

## Decision

**B**, chosen by the maintainer on 22 December 2026.

- v0.1 is unchanged: the newcomer's test, M4 if it stays small, and M5.
- The first work after it is `Std.Db` with SQLite, as 0043 designs it. It gets its milestones, and a look at what has changed since 0043, when v0.1 is out.
- The typed model call comes after it. Postgres, `Std.Kv` and the rest of what 0096 moved stay unscheduled.

## Why

- **Most programs people would write next keep something**: accounts, progress, orders. Without a database Cairn can answer a request and remember nothing.
- **A model can be called without a library today**, over `Std.Http` with a key the program can't read (0100). A database has no such way round that Cairn checks.
- **It is the other half of the promise.** "An agent that can't delete production" is shown today with tools a host keeps back; with `Db.Read` the compiler refuses the delete itself.

## Consequences

- The typed model call, the largest part of being a language for AI apps, waits longer.
- What newcomers find in v0.1 can still change this: a fault in what is released comes before anything new.
- The atlas's first version doesn't wait for the database: what it shows seldom changes, and can be files.

## Open

- Whether `node:sqlite` and its equivalents are ready on every host, which 0043 already asks to be checked first.
