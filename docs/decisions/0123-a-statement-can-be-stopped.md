# 0123: The database is asked from processes of its own, so a statement can be stopped

- Status: accepted (v0); it settles point 6 of [0113](0113-sqlite-first-and-smaller.md)
- Date: 2026-12-26

## Context

SQLite did its work on the program's own thread. While a statement ran, nothing else did: no other request, no timer, no Ctrl-C, and nothing could stop it. On a laptop, a join of 10,000 rows to 10,000 with no index took 5 seconds of everybody's time, and one that sorts what it joined wrote 4.7 GB to a temporary file in 8 seconds. The guide and the threat model said so, and the maintainer asked what other languages do about it.

Most can stop the statement. C#'s client for SQL Server gives every command 30 seconds unless told otherwise, though its SQLite one only waits that long for a lock. Python's `sqlite3` and Rust's `rusqlite` can interrupt a statement from another thread. Node's `node:sqlite`, which Cairn uses, can't, and has no setting that would.

## Options

1. **Leave it,** and warn where a join has no index. The warning is worth having, but it stops nothing.
2. **A thread for the database.** The program would go on meanwhile. The statement still couldn't be stopped: Node can't end a thread that is inside SQLite.
3. **Another SQLite,** compiled to WebAssembly or as a native addon, that can be interrupted. It adds a large dependency, or one that is compiled for each system, and the files are no longer opened by the SQLite that Node keeps up to date.
4. **A process for the database.** The system can end one at any moment, and SQLite is made to survive that.

## Decision

The fourth, on Node.

- **A statement may run for 10 seconds.** `seconds` under `[database]` in `cairn.toml` changes that, from 1 to 3600; a built program is told with `--database-seconds`. One that takes longer is stopped and gives `DbError.TimedOut(After)`.
- **Cancelling a task stops its statement,** so `WithTimeout` on a query is a shorter limit for that one.
- **A statement may make its process grow by 512 MB.** Sorting stays in memory (`temp_store`), where that limit sees it, and no temporary file is written. More is `TooLarge`.
- **What was stopped wasn't saved,** nor was anything of the transaction it was in. The limit is on statements and never on the `commit`, so nobody is left wondering which it was.
- **A program has up to four such processes,** shared by all that it is doing. One serves one statement at a time, or one transaction, so stopping it takes nothing from anybody else. A second is started when somebody has waited 25 ms for the first.
- **The process holds nothing it could leak.** It has an empty environment, is told the file's path in a message and not on its command line, and gets its code from the program's loader, so there is still no extra file to deploy. It ends when the program does, however that ends, and in the middle of a statement too.
- **A new database keeps what is being saved in a file beside it (WAL),** which SQLite puts back when the last program closes it. A program waits for that before it ends, so whoever copies the file next has everything. Otherwise one long read would keep everybody from saving until it was over, and being able to run others beside it would be worth little. A database made before stays as it was, and works as it did.

`cairn test` asks its databases in its own process, as before: they are in memory, and one process for each test would cost more than the tests do. So do Deno and Bun, where the database isn't promised. There a statement can't be stopped.

## Why

Only a process can be ended from outside. Something has to do that even when the program's own thread is busy or the program is gone, so a second thread in the database's process watches the first, and it sleeps while nothing runs.

Ten seconds, because a person has left by then and a report rarely needs more. It is shorter than the 30 of C#'s client for SQL Server, which is asked over a network.

## Cost

Measured on the maintainer's laptop, the old way and the new:

| | In the program | In its own process |
|---|---|---|
| One row by its key | 0.03 ms | 0.06 ms |
| 10,000 rows in one answer | 18 ms | 15 ms |
| 300 writes, each saved by itself | 238 ms | 218 ms |
| 20,000 writes in one transaction | 116 ms | 800 ms |
| Opening the database | 10 ms | 122 ms |

Each process holds about 38 MB to begin with. The loader of a program with a database is 138 KB unpacked.

## Consequences

- **Four slow statements at once still hold everybody up,** until one is stopped. A fifth waits, and is `Busy` after 5 seconds. This is a limit on the damage and not a cure: an index is.
- **What is saved can still fill a disk,** one save at a time.
- **512 MB is for one statement.** Four at once may take four times that.
- An answer of 64 MB, the largest allowed, made the process grow by 225 MB, which is why the limit isn't lower.
- `DbError` gains a case, as [0110](0110-the-librarys-errors-may-grow.md) lets it. `Busy` is also what a cancelled statement gives, and `TooLarge` also what one that needed too much memory does.
- Somebody who starts a built program with Node's own `--permission` has to add `--allow-child-process --allow-worker`. The error says so.
- A network drive that can't share memory between two processes keeps the old way of saving.
- `with recursive` stays refused. It could come now, and nobody has asked.

## After the review

An independent agent attacked the first version on the same day, before any release had it. The decision stands. What changed, and what is said above that isn't so:

- **"What was stopped wasn't saved" is true of the limit, and wasn't of cancelling.** A cancelled statement has 50 ms to end by itself, and one that writes saved what it wrote in that time. It asks now, just before it saves, whether anybody still wants it to, which costs a write by itself 0.08 ms. What is left is a write whose time is up while it is being saved: `WithTimeout` says `TimedOut` and it is saved. Cancelling a save half way leaves the same doubt in C#, Python and Rust. The spec, the guide and the threat model say so.
- **The limit and the end of a statement could cross.** The watching thread looked, and then ended the process; a statement that was over in between was being saved. The two settle it with one atomic step now, so whichever comes first decides.
- **Undoing a transaction takes its turn like everything else.** It hadn't, so once a transaction inside another gave up, two things could be asked of one process at once, and each could get the other's answer. A process that is ever asked two things at once is ended, and nothing of either is kept.
- **A process that was told to close counts as gone from that moment.** Node doesn't say that one has gone when it was this end that closed the line. Four of those, and nobody was answered again.
- **A transaction left open by a request that ended is undone,** and its process goes on to the next. It used to be ended, which cost everybody 120 ms.
- **A stopped process is replaced at once,** even where others are idle. In a database made by v0.1.1, what a stopped write left keeps out a program that may only read until somebody who may write opens it. So "works as it did" is too kind to such a database: change it as [the guide](../database.md#11-one-slow-question) says.
- **Opening a database waits for no process to be free.** It could wait for ever behind four open transactions, which no limit ends.
- **Each process is 50 to 60 MB,** not 38, and the loader is 141 KB.
- **They close the database one after another.** Two that did it at the same moment each found the other there, and could leave the files beside it.
- **A database kept with a WAL can't be read from a folder that can't be written to.** One without can.

A second agent attacked those changes. No answer went astray and nothing said to be saved was missing, but a process's start and end weren't right yet:

- **A process that was ended is handed to nobody.** It may still answer, if it had just done what it was asked, and was then lent to the next request, which failed.
- **What is asked of one `Db` is done in the order it was asked, also while another program is saving.** A statement that waited for the lock let those behind it go first, so an update could run before the insert of its row.
- **What was saved goes into the one file as each process that may write closes,** and not only as the last does. SQLite leaves it beside the file when the last to close may only read. It still stays there if somebody is in the middle of reading at that moment.
- **With no file left to open, `Db.Open` and statements give `Unavailable`,** and work again once there is one. It ended the whole service.
- **A process that ends before anybody has asked it anything isn't replaced until somebody does.** On a machine short of memory they were started for ever.
- **One the system can't end, stuck on a drive that went away, holds up nobody for more than some seconds.**
