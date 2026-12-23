# Build plan for `Std.Db`: SQLite first, on Node, shipped as a 0.1.x

An independent agent's plan, 23 December 2026, kept as it was handed back. It is a proposal: what is decided from it gets a decision record. Nothing in it is built.

**Recommendation: yes, with a smaller first cut than 0043.** It fits easily and SQLite on Node is ready enough. 0043 needs seven corrections, marked **[0043]**.

Nothing here needs to change v0.1.0.

## 1. What changed since 0043

All of these APIs are synchronous except D1's.

| Host | State | Can the engine refuse writes under `Db.Read`? |
|---|---|---|
| Node 22 | "Active development" [1] | Read-only open only; no authorizer |
| Node 24, 26 | "Release candidate" [2][3]; "stable" only from the 27 alpha [4] | Yes: read-only open plus authorizer |
| Deno 2.9.6 | Has `node:sqlite`; its source has the authorizer and limits [5] | Should; not run |
| Bun | Lists `node:sqlite` as fully implemented [6] and documents the authorizer [7] | Should; not run |
| Durable Objects | `BEGIN` and `SAVEPOINT` refused; integers limited to JavaScript's precision [8] | No read-only mode or authorizer documented |
| D1 | Async; `batch` instead of `BEGIN` [9] | Not documented |
| Browser | SQLite's own WebAssembly build; stored files need a worker [10] | Not looked into |

**Promise Node 24.15 or later.** The authorizer came in 24.10 and `limits` in 24.15. Programs that wait already need Node 24. Test Deno and Bun in CI without promising them. Leave Workers and browsers for later.

- **[0043] Read-only mode isn't enough.** On Node 24.20 a read-only connection still ran `VACUUM INTO`, which wrote a full copy of the database to a new file. It also made temporary tables. An authorizer stopped both.
- Node 26.11 renamed `DatabaseSync` to `Database`; the old name still works [3]. The loader should accept either.
- Backup exists: `backup()`.

## 2. What fits

The limit is **3,145,728 bytes with Brotli** and 10,485,760 without. `scripts/build-site.py` checks it in CI. I measured today's `compiler.wasm`:

| | Now | Limit | Left |
|---|---|---|---|
| Brotli | 738,584 | 3,145,728 | 2,407,144 |
| Uncompressed | 3,084,393 | 10,485,760 | 7,401,367 |

**Estimate:** a SQL parser, schema model and checks would be 6,000 to 9,000 lines. At the compiler's present ratio that is about 85 to 130 KB with Brotli, a **12 to 17% larger download** for the playground and the npm package. Nothing has to make room. Programs that don't use the database pay nothing, if its loader code is left out as `Std.Env`'s is.

## 3. The smallest useful release

**In:**
- Checked `select` (joins, grouping, subqueries), `insert`, `update`, `delete` and `returning`
- `on conflict`, which 0043 doesn't list
- `in {list}`
- Transactions
- Migrations and `cairn db migrate`
- `Db.Read` and `Db.Write`
- A fresh database for each test
- The `schema` tool

**Later, in 0.1.x:** previews, row caps, grants that name tables, `Fork`, `Bytes` columns, record and replay, Postgres, vectors.

**Example programs.** All three pass today's `cairn check` against a stand-in library I wrote, and their SQL runs on Node's SQLite. The stand-in took plain strings, so no SQL was checked at compile time. I set `Query`'s permission by hand for each program.

```cairn
// Accounts
record Account(long Id, string Email, string? Name);

enum SignUpError { EmailTaken, Store(DbError Why) }

async Result<Account, SignUpError> SignUp(Db db, string email, string? name) uses Db.Write {
    let made = await db.Query<Account>($"""
        insert into accounts (email, name) values ({email}, {name})
        returning id, email, name
        """);
    return match made {
        Ok(rows) => Ok(rows[0]),
        Err(DbError.Duplicate(_)) => Err(SignUpError.EmailTaken),
        Err(e) => Err(SignUpError.Store(e)),
    };
}
```

```cairn
// Orders
record OrderId(long Id);

enum OrderError { SoldOut, Store(DbError Why) }

extend OrderError : From<DbError> {
    public static OrderError From(DbError e) => OrderError.Store(e);
}

async Result<long, OrderError> Place(Db db, long item, int count) uses Db.Write {
    return (await db.Transaction<long, OrderError>(tx => {
        let taken = (await tx.Execute($"""
            update stock set count = count - {count}
            where item = {item} and count >= {count}
            """))?;
        if (taken == 0) { return Err(OrderError.SoldOut); }     // rolls back
        let made = (await tx.Query<OrderId>($"""
            insert into orders (item, count) values ({item}, {count}) returning id
            """))?;
        return Ok(made[0].Id);
    }))?;
}
```

```cairn
// Notes
using Std.Time;

uses Db.Write, Clock;

record Note(long Id, string Title, string Text, Instant Changed);

async Result<List<Note>, DbError> Search(Db db, string word) uses Db.Read {
    return await db.Query<Note>($"""
        select id, title, text, changed from notes
        where instr(lower(text), lower({word})) > 0
        order by changed desc limit 50
        """);
}

let db = (await Db.Open())?;
let title = "Milk";
(await db.Execute($"insert into notes (title, text, changed) values ({title}, {"Buy two"}, {Time.Now()})"))?;
foreach (note in (await Search(db, "buy"))?) {
    Console.Print($"{note.Id}: {note.Title}");
}
```

(`using Std.Db;` is left out, since it doesn't exist yet.)

## 4. What gets promised for good

```text
Db.Open()                  Result<Db, DbError>
db.Query<T>(sql)           Result<List<T>, DbError>
db.First<T>(sql)           Result<T?, DbError>
db.Execute(sql)            Result<long, DbError>
db.Transaction<T, E>(f)    Result<Result<T, E>, DbError>     f: Func<Db, Task<Result<T, E>>>

DbError: Unavailable(string Why), Refused(string Why), WrongSchema(string Why),
         Duplicate(string Key), BrokenReference, CheckFailed(string Why), Busy,
         TooLarge(long Limit), BudgetExceeded(string Capability, long Limit), Failed(string Why)
```

The statement decides whether a call needs `Db.Read` or `Db.Write`, not the method, so `Query` covers `insert … returning`. Also permanent: `[database]` in `cairn.toml`, the `db/` layout, the table of applied migrations, and how values are stored.

**Keep it growable.** Refuse `extend Db`, and require a `_` arm when matching `DbError`. No program could then clash with a method or case added later, so 0108's reason for waiting until 0.2 goes away for these two types. It needs one sentence in `docs/promises.md`. I confirmed that a program can extend a library type today.

**[0043] corrections to the surface:**
- `async tx => …` isn't Cairn syntax; it is `tx => …`. A lambda with several statements also needs its types written, `Transaction<long, OrderError>`, or the check fails with C0301 or C0234. Chapter 8 repeats the mistake.
- Pass a `Db` into the transaction, not a separate type. Otherwise every helper is written twice. A nested transaction becomes a savepoint.
- `DbError` needs no "cancelled" case; `HttpError` has none.
- SQLite's foreign-key error names no table or key, so `BrokenReference` carries nothing.

## 5. Security

| Attack | Defence |
|---|---|
| SQL injection | Only literals are accepted and every `{}` is bound. The module holds a numbered list of statements and calls them by number, so **no import takes SQL text** |
| Hidden second statement | Node silently ignores text after the first `;`, so Cairn's parser must refuse it |
| Escaping `Db.Read`, or a tampered module | Read-only open plus an authorizer that allows only reads and listed functions. All statements are prepared when the database opens |
| `ATTACH`, pragmas, extensions, schema changes | Authorizer refuses them; attach limit 0; extensions off; defensive mode on |
| Files outside the project | The host names the file. Resolve it first: Node follows symlinks and reads `file:` addresses. The program never sees a path |
| Too much data | Limits on value length, statement length and rows, giving `TooLarge` |
| Endless query | **Not solved on Node.** There is no interrupt, and stopping a worker thread didn't end a stuck query. Killing a separate process took 5 ms. Refuse `with recursive`, and say on the page that a slow join blocks the server |
| Waiting for a lock | SQLite's own wait froze the whole thread in my test. Use none, retry from the host, then return `Busy` |
| Data in logs and traces | Log statement number, kind, time and row count, never values. No recording in the first release |
| Schema changed by hand | **[0043]** Hashes of migration files can't show this. Also store a hash of the real schema and compare it on opening |

- Code-mode programs get tools only, so they get no `Db`. Keep that.
- **[0043]** "Restoring is the provider's job" doesn't suit a local file. `migrate --apply` should back up first.
- **[0043]** The usual change count leaves out cascaded rows: it reported 1 when three more went. A later row cap needs `total_changes()`.

## 6. Milestones

| | Delivers | Proves it done |
|---|---|---|
| **D0** | A new decision record, chapter 8 corrected, and the written format of the module's statement list | Your yes |
| **D1** | SQL parser, schema model, migrations read, in a new `sql/` folder | Its answers match real SQLite's on a set of schemas and queries; fuzzed |
| **D2** | The loader's database half: open, authorizer, transactions, errors | Every attack above kept as a test, on Node 24 and 26 |
| **D3** | The two joined: `Sql`, row checks, permissions, code generation | The three examples run; a wrong column is an error with a fix; a write under `Db.Read` is refused by the compiler, and by the engine when the module is altered |
| **D4** | `[database]`, `cairn db migrate`, test databases, the `schema` tool | A destructive step is refused without its comment; each test starts clean; native and npm commands agree |
| **D5** | Docs, example, independent review, a fresh agent building a notes service from public pages | Review findings fixed; release as 0.1.x |

- **At the same time:** D1 and D2, once D0 fixes the format. D2 is almost all JavaScript, so only one of them needs cargo on this laptop.
- **Partly:** D4's manifest and command-line files can start beside them, but `migrate` needs both.
- **Can't be split:** D3. It runs through `check/mod.rs`, `uses.rs`, `std_ns.rs` and the code generator, so one agent should do it.
- D1 to D4 are testable, not releasable. Until D5, `Std.Db` stays refused by name.

## 7. Decisions for the maintainer

1. **The smaller cut, promised on Node 24.15+ only?** Yes.
2. **One `Db` type inside transactions, with nesting as savepoints?** Yes; it replaces part of 0043.
3. **Let `Db` and `DbError` grow within 0.1.x by the two rules in section 4?** Yes.
4. **How are `bool` and `Instant` stored?** SQLite's strict tables have neither. I suggest 0/1 and whole milliseconds since 1970. It can't change once people have data.
5. **Ship although one slow query can't be stopped?** Yes, stated plainly. A process per database can follow.

## How I know

- **Run, on Node 24.20 only:** read-only gaps, authorizer, limits, error texts, locking, runaway queries, cascades, savepoints, the examples.
- **Read, not run:** Node 22 and 26, Deno, Bun, Cloudflare, browsers.
- **Estimated:** the parser's size.

**Sources:** [1] nodejs.org/docs/latest-v22.x/api/sqlite.html · [2] same, v24.x · [3] same, v26.x, and its deprecations page (DEP0210) · [4] `doc/api/sqlite.md` on Node's main branch · [5] `ext/node_sqlite/database.rs`, denoland/deno v2.9.6 · [6] bun.com/docs/runtime/nodejs-compat · [7] bun.com/reference/node/sqlite/DatabaseSync/setAuthorizer · [8] developers.cloudflare.com/durable-objects/api/sqlite-storage-api · [9] developers.cloudflare.com/d1/worker-api/d1-database · [10] sqlite.org/wasm/doc/trunk/persistence.md. The limits and authorizer advice follows sqlite.org/security.html.

## The three biggest risks

1. **Cairn's reading of SQL differs from SQLite's.** A query that passes the check but means something else breaks the main promise. The comparison with real SQLite in D1 matters most.
2. **One slow query stops a whole server**, and Node offers no way to end it.
3. **What is fixed for good is fixed early**: method names, error cases, stored values and the migrations table. Decision 3 lowers this for methods and cases; nothing lowers it for stored data.
