# 0043: SQLite and Postgres behind one `Db`, with queries in SQL checked against the project's migrations

- Status: accepted (v0)
- Date: 2026-12-05

## Context

Most software that models write keeps its data in a database, and the two ways that goes wrong are well documented.

- **Agents invent table and column names.** In one study of thousands of failed text-to-SQL queries on two standard benchmarks (Spider and BIRD), schema errors caused over 80% of the queries that failed to run. Grounding a query in the real schema is the standard remedy, and the papers agree it can't be done by prompting alone: a model can always produce a name that doesn't exist.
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
    return await db.All<Order>($"select id, customer, cents from orders
                                 where customer = {customer}
                                 order by id desc limit 20");
}

async Result<long, DbError> Cancel(Db db, long id) uses Db.Write {
    return await db.Execute($"update orders set status = 'cancelled' where id = {id}");
}
```

- **A parameter of type `Sql` takes a string literal**, interpolated or not, and nothing else: not a variable, not a string built by `+`. The compiler reads the literal as SQL in the project's dialect.
- **Each `{...}` is a bound parameter, never text pasted into the query**, as Entity Framework Core's `FromSql` does in C#. A value can't change what a query does, so SQL injection can't be written. Its type is checked against the column it is compared with or stored in.
- **The names are checked against the schema**: a table or column that doesn't exist is an error with the closest name offered as the fix, which `cairn mcp` hands to an agent like any other.
- **The rows are checked against the record**: `All<Order>` needs one column for each of `Order`'s fields, matched by name with case and underscores ignored (`created_at` is `CreatedAt`), and a column type that fits the field's. A column that can be `NULL` needs an optional field.
- **Names follow decision 0041.** Everything that reaches a database can fail, so everything returns a `Result`: `All<T>` gives a list, `First<T>` an `Option`, `Execute` the number of rows changed. `DbError` is an enum with a case for each failure a program can act on (a unique key taken, a missing foreign key, a value that may not be null, a conflict to retry, the database unreachable, a call refused by a permission or a budget).
- **Transactions are a block**: `db.Transaction(async tx => ...)` commits when the lambda returns `Ok` and rolls back on `Err` or a panic.
- **The part of SQL that is checked** is what programs write: `select` with joins, `where`, grouping, ordering, `limit` and subqueries; `insert` (with `returning`); `update` and `delete`; in migrations, `create table`, `alter table`, `drop table` and `create index`. A statement outside it is an error that says so. Whether to have an unchecked form, and what it would need, is open.

### The schema is the project's migrations

- **A project with a database has a folder `db/`** beside `src/`, of numbered SQL files (`db/0001-orders.sql`), and names its dialect in `cairn.toml` (`[database] dialect = "postgres"`).
- **The compiler applies the migrations in order to a model of the schema**: tables, columns, types, what can be null, keys. No database is reached at build time, so a build in CI or in the playground needs nothing running.
- **`cairn db migrate` shows what a migration would do and applies it only when told to** (`--apply`). A step that destroys data (dropping a table or a column, or changing a column to a type that holds less) must say so in its file, with a line the tool looks for, or the migration is refused.

### Rules that keep a database safe from the program that uses it

- **A statement's kind is known at compile time**, so `uses` is checked against it: a function that declares `uses Db.Read` can't contain a write. `Db.Write` includes reading; `Db.Schema` (changing tables) includes both. These are a sketch until Phase 5 settles how a capability is narrowed (scoped capabilities, an open question in the spec).
- **An `update` or `delete` with no `where` is a compile error.** A program that means every row writes `where true`.
- **A grant can name tables and kinds of statement** (Phase 5): read `orders`, write nothing. What a function declares, the host can refuse.
- **A write can be previewed**: `db.Preview(...)` runs a statement in a transaction it rolls back and returns how many rows it would change. A grant can cap the rows one statement may change, as a budget (decision 0016); going past the cap rolls the statement back and returns `DbError.Refused`.
- **A connection string is a `Secret<string>`** (Phase 5): it doesn't print, and it is redacted in traces.
- **Restoring a database to a moment before a mistake is the provider's job**, and the documentation says to keep it switched on. Cairn can't do it for them.

### For agents

- **`cairn mcp` gains a `schema` tool**, and `cairn check --emit schema` prints the same: every table and column with its type, its keys and what it refers to, from the migrations. An agent reads it before writing a query instead of guessing.
- **A test gets a fresh database**: `cairn test` gives each test an in-memory database with the migrations applied, as it gives each test fresh top-level `let`s (decision 0024). For a SQLite project that is SQLite in the program; for a Postgres project it is PGlite where the host can load it (see Open).
- **Recorded runs carry query results** (decision 0016): a replayed test sees the rows that were recorded, and fault injection (Phase 7) replays each query with each `DbError` its statement can give.
- **A SQLite database can be forked** (`db.Fork()`), a copy for an agent to change and throw away. For Postgres, branching is the provider's (several offer it for exactly this), reached through its client.

### Vectors

A column of type `vector(N)` in a migration is a `List<float>` in Cairn, and a query can order by distance to a parameter (`order by cosine_distance(embedding, {query}) limit 10`). On Postgres this is pgvector; on SQLite, sqlite-vec. It arrives with the AI library in Phase 6, where embeddings come from.

### Where the code lives

- **Drivers are host bindings**, not part of the compiler: `node:sqlite` on Node, the Durable Objects SQL storage on Cloudflare Workers, SQLite compiled to WebAssembly in a browser, and a Postgres driver on the host for a server. Which host gives which is settled in Phase 4's second round of design, with the other bindings.
- **The compiler holds the SQL parser and the schema model.** Its size is measured against the budget when it is built.

### When

- **Phase 4**, second round of design: which host provides SQLite and Postgres, with the other I/O bindings. Nothing of this is built in Phase 4's first milestones.
- **Phase 5**: `Std.Db` with SQLite, checked queries, migrations, the `Db` capability and its grants, previews and row caps, a fresh database for each test, and the `schema` tool. The AI preview's first demonstration, an agent that can't delete production, is built on it.
- **After Phase 5, with the clients of decision 0033**: Postgres. Its database part is this native `Db`; Supabase's other services (authentication, storage) stay a generated client. This refines the line in 0033 that listed "Postgres (with Supabase)" among the generated clients.
- **Phase 6**: vectors. **Phase 7**: replaying query results and injecting their errors.

## Why

- **The most common failure is a name that doesn't exist, and a compiler can rule it out.** Text-to-SQL research finds schema errors behind most failed queries, and finds that prompting reduces them without ending them. A check against the schema ends them for every query written in the program, which is the half of "your model writes" a compiler can promise.
- **SQL is what models know best**, and C#-trained models already know the interpolated form from Entity Framework Core. A builder of Cairn's own would be one more API to guess at.
- **Safety has to be outside the prompt.** A statement's kind, known when compiling, lets `uses` and the host's grant refuse a delete before the program runs; a preview and a row cap stop the rest at run time. This is the "safely run" half, and it is what decision 0033's first demonstration needs.
- **SQLite makes a database cheap enough to give away**: one per test, one per agent, one inside an edge worker or a browser tab, with nothing to install. Postgres is where production data already is.
- **Checking against migrations instead of a live database** keeps builds the same everywhere: in CI, in the playground and on a laptop with no network. Rust's sqlx reaches a database at build time and needs an offline mode for CI; reading the migrations needs neither.

## Consequences

- Nothing ships now: there is no `async` and no host binding yet. This record sets the design and the order.
- The compiler gains a SQL parser and a schema model for two dialects. It is real work, and it is measured against the 3 MB budget when built; if it doesn't fit, the playground's compiler may check SQL more loosely than the command line's, which would have to be said where it shows.
- `Sql` is a type a string literal converts to and nothing else does. That is a rule of its own in the checker, and it is what makes injection impossible.
- Programs can't build SQL at run time through `Std.Db` until an unchecked form is designed. A feature that lets a model write SQL for a user (text-to-SQL inside a product) waits for it.
- No example in `examples/` shows a database until one compiles: the examples are checked on every build.
- The roadmap's Phase 5 gains the database, and decision 0033's list of generated clients loses Postgres's database part.

## Open

- The unchecked form: whether there is one, the capability it needs, and whether it is read-only unless the grant says otherwise.
- How `Db.Read`, `Db.Write` and `Db.Schema` are written, with Phase 5's scoped capabilities.
- Whether PGlite is ready to run a Postgres project's tests on every host. It was described as alpha in earlier versions; check before Phase 5 promises it.
- Whether sqlite-vec, at 0.1 when checked on 5 December 2026, is ready for Phase 6, and which hosts can load it.
- Whether `node:sqlite` is stable in the Node release Cairn supports: Node's nightly documentation called it stable on 5 December 2026, and one guide gives Node 24 as the first release that has it.
- Exactly which SQL each dialect's checker accepts, and how a query's column type maps to a Cairn type for each dialect (Postgres's `numeric`, `timestamptz`, `jsonb`).
- Whether a project may have more than one database, and so more than one dialect.
