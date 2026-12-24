# 0113: `Std.Db`'s first release is SQLite on Node, and smaller than 0043's

- Status: accepted (v0); it corrects parts of [0043](0043-databases.md), listed below
- Date: 2026-12-24

## Context

[0101](0101-the-database-comes-first-after-v0-1.md) put the database first after v0.1. [A plan](../research/2026-12-23-database-plan.md) tried 0043 against today's SQLite and Node and found seven places where it was wrong or too big to start with. The maintainer accepted the plan's five recommendations on 24 December 2026.

## Decision

1. **The first cut.** Checked `select`, `insert` (with `on conflict`), `update`, `delete` and `returning`; `in {list}`; transactions; migrations and `cairn db migrate`; `Db.Read` and `Db.Write`; a fresh database for each test; the `schema` tool. Previews, row caps, grants that name tables, `Fork`, `Bytes` columns, recording, Postgres and vectors come later.
2. **Promised on Node 24.15 or later.** The authorizer and the limits that hold `Db.Read` arrived by then. Deno and Bun are tested and not promised. An edge worker or a browser is told it has no database yet.
3. **One `Db`, inside a transaction too.** The lambda is handed a `Db`, so a helper is written once. A transaction inside one is a savepoint. While a transaction is open, a statement on the `Db` it was started from waits, and gives `Busy` when the wait is over: it never joins the transaction.
4. **`Db` and `DbError` may grow in `0.1.x`.** `DbError` by [0110](0110-the-librarys-errors-may-grow.md); `Db` because a program may not `extend` it.
5. **What is stored.** `bool` is 0 or 1 and `Instant` whole milliseconds since 1970, both in an `integer` column, since a `strict` table has no type for either. This can't change once people have data.
6. **A slow statement can't be stopped,** and the documentation says so: Node offers no way to. `with recursive` is refused, since it is the easiest way to write one that never ends. A process for each database can follow.

## What this changes in 0043

- **Read-only mode isn't enough.** A read-only connection still ran `vacuum into`, which writes a copy of the whole database to a new file. An authorizer refuses everything but reading and the functions on the list.
- **The lambda is `tx => ...`**: Cairn has no `async` lambda.
- **Transactions nest**, and there is no second type for one.
- **`cairn db migrate --apply` copies the file first.** "Restoring is the provider's job" doesn't fit a file on one's own disk.
- **The hashes of the migrations don't show a schema changed by hand.** A hash of the real schema is kept as well, and compared when the database is opened.
- **`BrokenReference` carries nothing,** since SQLite doesn't say which key it was, and there is no "cancelled" case.
- **Rows changed by a cascade aren't in the usual count.** A row cap will have to count them.

## How the parts meet

The compiler writes a section `cairn.db` in the module: JSON, version 1.

```json
{"v":1,"dialect":"sqlite",
 "migrations":[{"number":1,"name":"0001-orders","sha256":"..."}],
 "statements":[
  {"sql":"select id, name from users where id = ?1","kind":"read","tables":["users"],
   "params":[{"type":"long","list":false}],
   "columns":[{"key":"id","type":"long","null":false},{"key":"name","type":"string","null":true}]}]}
```

- `type` is one of `long`, `int`, `double`, `string`, `bool`, `instant`. `key` is the record field's name in JSON. A `list` parameter is bound as one JSON text and read with `json_each`, so a statement's text never depends on a value.
- **No import takes SQL.** The program calls a statement by its number, and the host prepares every statement when the database is opened, under the authorizer. A module that was changed can't say `read` of a statement that writes: the engine decides.
- The host's module is `cairn:db`: `open()`, `query(db, statement, values)`, `first(db, statement, values)`, `execute(db, statement, values)`, `begin(db)`, `commit(db)`, `rollback(db)`. `values` is a JSON array and rows come back as JSON text. A failure is an error whose `name` is `DbError`'s case and whose message is what the case carries.
- Names that start with `_cairn` are the tool's own, and no statement may use them.
- **A migration's `sha256`** is of its text in UTF-8, with each `\r\n` turned into `\n` first: git on Windows writes one for the other, and the database would then say that a migration was changed after it was applied.

## Consequences

- A `long` column can fill an `Instant` field, and the compiler can't tell a time from a count. It is the price of storing both the way SQLite does.
- The compiler carries a SQL parser: an estimated 85 to 130 KB more to download, compressed.
- An `Instant` loses what is below a millisecond when it is stored, so the one read back may not equal it.
- A statement on the outer `Db`, awaited inside its own transaction, can only end in `Busy`, after the whole wait: the transaction waits for the statement and the statement for the transaction.
- Text in the file that isn't valid UTF-8, which another tool can write, is read with `U+FFFD` in its place.
- Nothing recorded can be replayed against a database yet.
