# 0137: a copy, slow queries, and what the rest of research Q and R comes to

- Status: accepted (v0)
- Date: 2026-12-28

## Context

[Research Q](../research/2026-12-26-database-next.md) and [R](../research/2026-12-26-ai-library-next.md) made fifteen proposals that Phase 7 owes a verdict. Three are built ([0134](0134-evals.md), [0135](0135-answers-as-they-are-written.md)). For the other twelve the sources were opened again on 28 December 2026, and where they say less than the research did, that is said here.

## Decision

| Proposal | Verdict | Why |
|---|---|---|
| **Q-2**, approve the rows a tool will change, not the call | **Adopted, for Phase 9** | People do stop reading prompts (Anthropic: 93% are approved). SQLite's change recorder does the undoing, but it passes over tables with no primary key, rows whose key is null, and virtual tables, and it sees a row as changed only in the columns it would write. So a tool that writes such a table isn't rehearsed, and Cairn compares whole rows itself |
| **Q-3**, jobs saved in the same transaction as the data | **Deferred to Phase 9**, which chooses between this and resuming a run ([0131](0131-phase-7-plan.md)) | The sources hold, but for one: Solid Queue doesn't retry a dead worker's job on purpose, since the job may be what killed it. Whoever builds this has to choose |
| **R-2**, a yes that comes days later | **Adopted, for Phase 9**, with Q-2 | OpenAI's and Pydantic's own pages say an approved call can run twice. The yes is claimed once, in the transaction that saves what it did |
| **Q-4**, `cairn db plans` | **Adopted and built** | Below |
| **Q-5**, `cairn db backup` | **Adopted and built, the command alone** | The guide had everybody write the same script. Litestream isn't promised: it wants to be the only one that checkpoints, restores to whole files and not to any moment, and nobody has tried it beside Cairn's processes |
| **Q-6**, whether a migration breaks the running version | **Deferred** until somebody runs two versions at once | Trying the old statements on the new tables finds a missing column. It doesn't find a new constraint or a changed meaning, so "safe" would be too much to say |
| **Q-7**, search by words | **Deferred** until somebody needs it | The film recommender was to be the reason, and searches 4,803 films in memory well enough. The index would have to be kept in step by the program, since Cairn has no triggers |
| **Q-8**, live answers | **Declined** for now | SQLite's hook misses replaced and truncated rows, and other processes' changes. Nobody has asked |
| **Q-9**, vectors | **Deferred** until somebody needs it | The film recommender doesn't. A plain function is enough up to some ten thousand rows |
| **R-4**, `Llm.Extract` with enums, which wouldn't set the outside mark | **Declined** | Microsoft's own paper keeps the mark in its strict policy. Whoever wrote the text still picks the case, and a case can be "refund" |
| **R-5**, the provider clears old tool results | **Deferred** | Beta, and it rewrites the cache; the provider now recommends summing up instead. A conversation in the film recommender is one question long |
| **R-7**, OpenAI's Responses API | **Adopted, for Phase 8** | Since GPT-5.4 its newer models take tools on the older API only with reasoning off, so an agent on them is worse here than elsewhere. It has to be told not to keep what it is sent |

### `cairn db backup`

It copies the database while programs use it, beside itself or to the file or folder that `--to` names.

- **The copy is the database at one moment.** It is made inside one read. SQLite's own backup, as the guide's script used it, begins again each time another process saves: on a database of 47 MB, with one saving without a pause, it wasn't done after 15 seconds. Inside one read it took 0.17.
- **It has its name only once SQLite has read it through** (`quick_check`). Until then it is `<database>.<letters>.partial`, and one that fails leaves nothing. Neither does one that is stopped, by a signal or because the command that began it is gone: half a copy holds people's data. Only `kill -9` and a power cut can leave one.
- **The database is let go of before the copy is read**, which takes as long again. SQLite can't tidy a WAL that somebody reads, and in a database that keeps a journal nobody could save.
- **It never takes a file's place**, one that appears while it works included, and it refuses the names SQLite keeps files of its own under.
- **It reads the migrations no more than the program.** A project that doesn't build is one whose owner may want a copy, so neither is looked at. The database isn't changed.
- It asks for the project's folder, and reads only `cairn.toml` in it. A server with only the built program needs that file beside the database's folder, or copies with SQLite's own tools.
- **`quick_check` doesn't compare an index with its table.** `integrity_check` does, for several times the wait, and the guide names it.

It isn't on a clock, and it sends the copy nowhere: `cron` and the owner's own storage do that, and a schedule inside a command is one nobody sees fail.

### `cairn db plans`

It says which of a program's queries do more work the more rows there are: one that reads a whole table to find a few rows, reads it again for each row it is joined to, sorts all of it to give the first few, or has a foreign key looked for in every row. It opens no database. The tables are made in memory by the migrations, and SQLite is asked how it would run each query there.

- **It warns and never fails.** SQLite says its wording of a plan is for people and may change with any version. So the exit code is 0, and a SQLite that words a plan it is known to make in another way stops the command, rather than having it say that all is well.
- **An index is named only if it was tried.** Each is made in that memory, and the query asked about again. If none that was tried ends it, that is what is said. Two are tried together where neither helps alone, as for the sides of an `or`.
- **An index that is read whole ends nothing.** SQLite's plan says `USING INDEX` of one it reads from end to end and then sorts, so what is looked at is whether it still sorts, not whether an index is used.
- **Nor does one that moves the reading to another table.** With an index on both columns of `day = ? and person_id in (select person_id from bans)`, SQLite finds the visits at once and reads every ban to do it. So fewer tables have to be read whole than before, whichever they are, and here the index named is the one on `day`.
- **What it can't tell of, it doesn't call well.** It looks through a plain query in brackets or in a `with`, and not through one that groups, or takes its first few. Nor does it speak of a sorted `union`. So it says that it found none, not that there is none.
- **A query that wants every row is let be**: with no `where`, or none but `true`, reading them all is the job.
- **It is about shape, not time.** It can't know that a table will only ever have twenty rows, and says so.

It isn't a warning of `cairn check`, which would put it before everybody on every save, and would have the compiler's answer depend on which SQLite is there.

## Consequences

- Neither needs a change to a program, and nothing in a program's own loader grew: both are the command's.
- Both need Node 24.20 or later, as `cairn db migrate` does.
- Phase 9 begins with two adopted ideas about work that waits for a person, and one choice about work that waits for a machine.
- Every row of research Q and R has its verdict.
