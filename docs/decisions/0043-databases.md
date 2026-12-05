# 0043: SQLite and Postgres behind one `Db`, with queries in SQL checked against the project's migrations

- Status: accepted (v0)
- Date: 2026-12-05

## Context

Most software that models write keeps its data in a database, and the two ways that goes wrong are well documented.

- **Agents invent table and column names.** One study of thousands of wrong text-to-SQL queries on two standard benchmarks (Spider and BIRD) reports that schema errors caused over 80% of the queries that failed to run. Grounding a query in the real schema is the standard remedy, and the papers agree it can't be done by prompting alone: a model can always produce a name that doesn't exist.
- **Agents destroy data.** Decision 0033 records two incidents (an agent that deleted a company's data and its backups in April 2026, and one that deleted a production database during a code freeze in July 2025) and makes "an agent that cannot delete production" the first thing the AI preview after Phase 5 shows. The published advice is the same everywhere: limits must be enforced by the database or the tools (separate roles, previews of what a write would change, caps on rows, point-in-time restore), never by the prompt.

Agents also need their own databases. The pattern that has grown up for coding agents working in parallel is a database branch, or a whole database, for each agent or each task, made in seconds and thrown away.

Cairn runs on WebAssembly GC through a JavaScript loader, in browsers, Node, Deno, Bun and edge workers (decision 0003). Its compiler has to fit in 3 MB as WebAssembly (decision 0007). Decision 0033 planned Postgres (with Supabase) as one of the clients its generator makes after the payments client, and Phase 5 grants that name operations and resources ("read this table").

The maintainer asked which database features agents rely on, and whether Cairn should support some databases natively.

## Options

### Which databases the standard library supports

**A. SQLite and Postgres, behind one `Db` interface.** SQLite runs inside the program: in a test, as a database for each agent, in an edge worker, in the browser. Postgres is the common production choice, with vector search through pgvector, and PGlite (Postgres compiled to WebAssembly) can run it in tests with no server. Two SQL dialects to check.

**B. SQLite only for v0.1.** The least to build and test. Teams on Postgres wait for the generated client decision 0033 plans, and its queries aren't checked.

**C. Postgres only.** Matches decision 0033 and most production AI applications. Every test and every agent's sandbox needs a Postgres, and nothing runs inside the program on an edge worker or in a browser.

### How a program writes a query

**A. SQL, checked at compile time against the project's schema.** A wrong table or column is a compile error with a fix, and a query's rows come back as typed records. Models write SQL better than any other query language, and a statement's kind (read, write, change the schema) is there to be seen, which permissions need. It costs a SQL parser of Cairn's own, for the part of two dialects that programs use, inside the compiler's budget.

**B. A typed query builder with no SQL**, as LINQ: `Orders.Where(o => o.Total > 10)`, checked by the type checker as ordinary code and the same for every database. It costs turning lambdas into SQL, a large feature, and models are less sure of a new builder's methods than of SQL.

**C. SQL in strings, checked when run.** The least to build. It leaves the most common failure, a name that doesn't exist, to be found by the program's user.

## Decision

**SQLite and Postgres (A), with queries in SQL checked at compile time (A).** Other databases come as packages (Phase 8).

### A query is a literal, checked as SQL

```cairn
using Std.Db;

record Order(long Id, string Customer, long Cents);

async Result<List<Order>, DbError> Recent(Db db, string customer) uses Db.Read {
    return await db.Query<Order>($"""
        select id, customer, cents from orders
        where customer = {customer}
        order by id desc limit 20
        """);
}

async Result<long, DbError> Cancel(Db db, long id) uses Db.Write {
    return await db.Execute($"update orders set status = 'cancelled' where id = {id}");
}
```

- **A parameter of type `Sql` takes a string literal written at the call**, on one line or as a raw string (`$"""..."""`), interpolated or not, and nothing else: not a variable, not a constant, not a string built by `+`. `Sql` appears only in `Std.Db`'s own signatures; a program can't declare a parameter of it or store one. So the query, the record its rows fill and the function's `uses` are checked in one place.
- **Each `{...}` is a bound parameter, never text pasted into the query**, as Entity Framework Core's `FromSql` does in C#. A value can't change a query's text.
- **A `{...}` may stand only where a value of a known type may**: compared with a column, assigned in `set`, in `values`, as `limit` or `offset`, or as an argument of a function on the dialect's list. Its type is checked against that place. Anywhere else is a compile error: inside a quoted SQL string or a comment, as a table or column name, in `order by`. A format (`{x:F2}`) is an error.
- **A list goes after `in`**: `where id in {ids}` with a `List<long>`, and the compiler writes each dialect's form. **An optional value compared with `=` is an error**, since `= NULL` is never true; the fix offers the dialect's null-safe comparison.
- **What this doesn't stop**: a value used as a `like` pattern still means what its `%` and `_` say. The documentation says to escape one that came from a user.
- **The names are checked against the schema**: a table or column that doesn't exist is an error with the closest name offered as the fix, which `cairn mcp` hands to an agent like any other.
- **The rows are checked against the record**: `Query<Order>` needs one column for each of `Order`'s fields, matched by name with case and underscores ignored (`created_at` is `CreatedAt`), and a column type that fits the field's. A column that can be `NULL` needs an optional field.
- **Names follow decision 0041 and what C#-trained models reach for.** Everything that reaches a database can fail, so everything returns a `Result`: `Query<T>` gives a list, `First<T>` an `Option`, `Execute` the number of rows changed. `QueryAsync` and `ExecuteAsync` get a fix to the real names. `DbError` is an enum with a case for each failure a program can act on: a unique key taken, a missing foreign key, a value that may not be null, a conflict to retry, the database unreachable, the schema not what the migrations say, cancelled, and one that carries chapter 3's `BudgetExceeded`.
- **The part of SQL that is checked** is what programs write: `select` with joins, `where`, grouping, ordering, `limit` and subqueries; `insert` (with `returning`); `update` and `delete`. A statement outside it, or a function not on the dialect's list, is an error that says so. Whether to have an unchecked form, and what it would need, is open.

### Transactions

- **A transaction is a block**: `db.Transaction(async tx => ...)` commits when the lambda returns `Ok`, and rolls back on `Err`, on cancellation, and on a panic (which the host sees as a trap).
- **`tx` holds its connection alone** until the block ends, so another task's statements can't join it.
- **The lambda may not capture a `Db`**: inside the block only `tx` reaches the database. That is a compile error, and it is what would otherwise deadlock on Postgres.
- **A `tx` has no `Transaction`**: no nesting at first.

### The schema is the project's migrations

- **A project with a database has a folder `db/`** beside `src/`, of numbered SQL files (`db/0001-orders.sql`), and names its dialect in `cairn.toml` (`[database] dialect = "postgres"`). Two files with one number are an error, which is how two branches that each added a migration find out.
- **The compiler applies the migrations in order to a model of the schema**: tables, columns, types, what can be null, keys and what each key cascades to. No database is reached at build time, so a build in CI or in the playground needs nothing running.
- **A migration holds** `create table`, `alter table`, `drop table`, `create index`, `create extension` for the extensions on the dialect's list, and `insert`, `update` and `delete` to move data.
- **A SQLite table is `STRICT`**, or the migration is an error: without it SQLite stores a value of any type in any column, and the check of a row against a record would mean nothing.
- **Only the tool changes a schema.** `cairn db migrate` shows what the next migrations would do and applies them only when told to (`--apply`). A program can't: there is no capability for it. A step that destroys data (dropping a table or a column, or a column changed to a type that holds less) needs a comment line in its file that names what is destroyed (`-- destroys: orders.status`), or the migration is refused.
- **The database remembers what was applied**: a table of each migration's number and a hash of its file. When a `Db` is opened the host compares it with the migrations the program was compiled against; a difference is `DbError`'s schema case before any query runs. So a schema changed by hand, or a program older than its database, is found at once.

### Rules that keep a database safe from the program that uses it

- **The host opens the database, and the program never holds its credential.** `cairn.toml` names the project's database; the host's grant says where it is and with which key; the program asks for it (`Db.Open()`) and is handed a `Db`. A connection string never passes through the program, so a program that also has `Net` can't take it elsewhere. This is decision 0033's "a credential is bound to its grant".
- **A statement's kind is worked out over the whole statement**, not from its first word: a `with` that deletes, `select ... for update`, and a call to a function that changes something are writes. Functions come from a list for each dialect, each with its kind; one that isn't listed is an error.
- **`uses` is checked against the kind**: a function that declares `uses Db.Read` can't contain a write. `Db.Write` includes reading, so it satisfies a callee's `Db.Read`. How a capability is narrowed like this is Phase 5's (scoped capabilities, an open question in the spec); the names are a sketch.
- **The engine enforces a read-only grant, not only the compiler.** Under a grant of `Db.Read` the host opens the connection read-only (SQLite's read-only mode; a read-only role or transaction on Postgres), so a module that was tampered with still can't write. The documentation recommends a database role for each grant.
- **A program says which tables it touches, and how, where the host can read it**: the compiler writes them into the module beside its capabilities. A grant that names tables and kinds (Phase 5) is compared with that list when the module is loaded, and a program that asks for more is refused then, as chapter 3 has it: nothing fails halfway through a run.
- **An `update` or `delete` with no `where` is a compile error.** A program that means every row writes `where true`.
- **A write can be previewed**: `db.Preview(...)` needs `Db.Write`, runs the statement in a transaction it rolls back, and returns how many rows the statement would change and whether those tables have cascades or triggers that would change more, which the schema model knows. It holds the statement's locks while it runs and advances any sequence it draws from; the documentation says so.
- **A grant can cap the rows one statement may change**, as a budget (decision 0016). The statement runs inside a savepoint; past the cap it is rolled back and the call returns `DbError`'s `BudgetExceeded` case. The count includes rows changed by cascades and triggers where the engine reports them; where it can't, the cap is refused for tables that have them.
- **Restoring a database to a moment before a mistake is the provider's job**, and the documentation says to keep it switched on. Cairn can't do it for them.

### For agents

- **`cairn mcp` gains a `schema` tool**, and `cairn check --emit schema` prints the same: every table and column with its type, its keys and what it refers to, from the migrations. An agent reads it before writing a query instead of guessing.
- **A test gets a fresh database**: `cairn test` gives each test an in-memory database with the migrations applied, as it gives each test fresh top-level `let`s (decision 0024), and grants the test `Db` on it. For a SQLite project that is SQLite in the program; for a Postgres project it is PGlite where the host can load it, and where it can't the tests that need a database are reported as skipped, not passed (see Open).
- **Recorded runs carry query results** (decision 0016): a replayed test sees the rows that were recorded, and fault injection (Phase 7) replays each query with each `DbError` its statement can give.
- **A SQLite database can be forked**: `db.Fork()` needs `Db.Write` and gives a `Result<Db, DbError>`, a copy for an agent to change and throw away. For Postgres, branching is the provider's (several offer it for exactly this), reached through its client.

### Vectors

A migration can declare a column of vectors, which is a `List<float>` in Cairn, and a checked query can order rows by distance to a parameter: pgvector on Postgres, sqlite-vec on SQLite. The two write this differently (an operator and an extension on one, a function and a virtual table on the other), so the form a Cairn program writes is designed with the AI library in Phase 6, where embeddings come from.

### Where the code lives

- **Drivers are host bindings**, not part of the compiler. For SQLite: `node:sqlite` on Node, the equivalents on Deno and Bun, the Durable Objects SQL storage on Cloudflare Workers, SQLite compiled to WebAssembly in a browser. For Postgres: a driver on the host, for a server. Whole numbers cross as 64-bit values, never as JavaScript numbers. Which host gives which is settled in Phase 4's second round of design, with the other bindings.
- **The compiler holds the SQL parser and the schema model.** Its size is measured against the budget when it is built; the compiler is about 360 KB compressed today, against 3 MB.

### When

- **Phase 4**, second round of design: which host provides SQLite and Postgres, with the other I/O bindings. Nothing of this is built in Phase 4's first milestones.
- **Phase 5**: `Std.Db` with SQLite, checked queries, migrations, the `Db` capability and its grants, previews and row caps, a fresh database for each test, and the `schema` tool. The AI preview's first demonstration, an agent that can't delete production, is built on it.
- **After Phase 5, with the clients of decision 0033**: Postgres. Its database part is this native `Db`; Supabase's other services (authentication, storage) stay a generated client. This refines the line in 0033 that listed "Postgres (with Supabase)" among the generated clients.
- **Phase 6**: vectors. **Phase 7**: replaying query results and injecting their errors.
- The members enter the standard library's written list (`docs/stdlib.md`, decision 0041) when they are built, like any others.

## Why

- **The most common reason a generated query fails to run is a name that doesn't exist, and a compiler can rule it out.** Text-to-SQL research finds schema errors behind most of the queries that fail to run, and finds that prompting reduces them without ending them. A check against the schema ends them for every query written in the program, which is the half of "your model writes" a compiler can promise.
- **SQL is what models know best**, and C#-trained models already know the interpolated form from Entity Framework Core. A builder of Cairn's own would be one more API to guess at.
- **Safety has to be outside the prompt.** A statement's kind, known when compiling, lets `uses` and the host's grant refuse a delete before the program runs; a preview and a row cap stop the rest at run time. This is the "safely run" half, and it is what decision 0033's first demonstration needs.
- **SQLite makes a database cheap enough to give away**: one per test, one per agent, one inside an edge worker or a browser tab, with nothing to install. Postgres is where production data already is.
- **Checking against migrations instead of a live database** keeps builds the same everywhere: in CI, in the playground and on a laptop with no network. Rust's sqlx reaches a database at build time and needs an offline mode for CI; reading the migrations needs neither.

## Consequences

- Nothing ships now: there is no `async` and no host binding yet. This record sets the design and the order.
- The compiler gains a SQL parser and a schema model for two dialects. It is real work, and it is measured against the 3 MB budget when built; if it doesn't fit, the playground's compiler may check SQL more loosely than the command line's, which would have to be said where it shows.
- `Sql` is a type a string literal converts to and nothing else does, and only `Std.Db` may name it. That is a rule of its own in the checker, and it is what keeps a value from changing a query's text.
- The compiler keeps a list of each dialect's functions with their kinds. A function that isn't on it can't be called from a checked query until it is added.
- A program can't change its own schema. A tool that manages schemas (an admin panel, a migration runner of someone's own) can't be written on `Std.Db` as designed.
- Programs can't build SQL at run time through `Std.Db` until an unchecked form is designed. A feature that lets a model write SQL for a user (text-to-SQL inside a product) waits for it.
- No example in `examples/` shows a database until one compiles: the examples are checked on every build.
- The roadmap's Phase 5 gains the database, and decision 0033's list of generated clients loses Postgres's database part.

## Open

- The unchecked form: whether there is one, the capability it needs, and whether it is read-only unless the grant says otherwise.
- How `Db.Read` and `Db.Write` are written, with Phase 5's scoped capabilities.
- Transactions and row caps on Cloudflare's Durable Objects, whose storage refuses `BEGIN` and `SAVEPOINT` and offers a transaction only around a callback that doesn't wait. Until that is answered, they aren't promised on that host.
- Changing a column on SQLite, which has no `alter column`: the usual recipe rebuilds the table, which the migration subset and the "destroys" rule don't yet describe.
- The error type a transaction's lambda may return, and nesting.
- Migrations that come with a package (Phase 8), which decision 0044's framework will want.
- Whether PGlite is ready to run a Postgres project's tests on every host. It was described as alpha in earlier versions; check before Phase 5 promises it.
- Whether sqlite-vec, at 0.1 when checked on 5 December 2026, is ready for Phase 6, and which hosts can load it.
- Whether `node:sqlite` is stable in the Node release Cairn supports. It has been in Node since 22.5; on 5 December 2026 Node's nightly documentation called it stable and the reviewer's reading of the released documentation was "release candidate". Check before Phase 5.
- Exactly which SQL each dialect's checker accepts, and how a query's column type maps to a Cairn type for each dialect (Postgres's `numeric`, `timestamptz`, `jsonb`).
- Whether a project may have more than one database, and so more than one dialect.
