# 8. Databases

Status: v0 draft. Designed in [decision 0043](../docs/decisions/0043-databases.md); built after v0.1 ([decision 0096](../docs/decisions/0096-v0-1-ends-at-phase-5.md)), SQLite first and then Postgres. Nothing here compiles yet.

## One `Db`, two dialects

`Std.Db` reaches SQLite and Postgres through one `Db` interface. Other databases come as packages. The drivers are the host's (chapter 7), not part of the program.

**The host opens the database.** `cairn.toml` names the project's database, the host's grant says where it is and with which key, and the program asks for it with `Db.Open()`. A connection string never passes through the program.

## Queries are SQL, checked when compiling

<!-- unchecked: `Std.Db` comes after v0.1 -->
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
```

- A parameter of type `Sql` takes a string literal written at the call, on one line or raw (`$"""..."""`), and nothing else: not a variable, a constant or a string built by `+`. Only `Std.Db` declares parameters of it. The compiler reads the literal as SQL in the project's dialect.
- Each `{...}` is a bound parameter, never text pasted into the query, so a value can't change the query's text. It may stand only where a value of a known type may: compared with a column, assigned in `set`, in `values`, as `limit` or `offset`, or as an argument of a listed function. Elsewhere (inside a quoted SQL string or a comment, as a name, in `order by`) it is a compile error, and so is a format (`{x:F2}`).
- `where id in {ids}` takes a list. An optional value compared with `=` is an error, with the null-safe comparison as its fix.
- A table or column that the schema doesn't have is a compile error, with the closest name as the fix.
- `Query<T>` gives a `List<T>`, `First<T>` an `Option<T>`, `Execute` the number of rows changed, each inside a `Result` with a `DbError`. A record's fields match the selected columns by name, with case and underscores ignored (`created_at` is `CreatedAt`), and by type; a column that can be `NULL` needs an optional field.
- An `update` or `delete` with no `where` is a compile error; `where true` means every row.

The SQL checked is `select` (joins, `where`, grouping, ordering, `limit`, subqueries), `insert` (with `returning`), `update` and `delete`, with the functions on the dialect's list. Anything else is an error that says so.

## Transactions

`db.Transaction(async tx => ...)` commits when the lambda returns `Ok`, and rolls back on `Err`, cancellation or a panic. `tx` holds its connection alone until the block ends. The lambda may not capture a `Db`: inside it, only `tx` reaches the database. Transactions don't nest.

## The schema is the migrations

A project with a database names its dialect in `cairn.toml` and keeps numbered SQL files in `db/`:

```toml
[database]
dialect = "postgres"   # or "sqlite"
```

```text
db/
  0001-orders.sql
  0002-order-status.sql
```

- The compiler applies them in order to a model of the schema, so no database is reached when building. Two files with one number are an error.
- A migration holds `create table`, `alter table`, `drop table`, `create index`, `create extension` for listed extensions, and `insert`, `update` and `delete` to move data. A SQLite table must be `STRICT`.
- Only `cairn db migrate` changes a schema; a program can't. It shows what it would do and applies it only with `--apply`. A step that destroys data needs a comment that names what (`-- destroys: orders.status`), or it is refused.
- The database keeps a table of the migrations applied, each with a hash of its file. Opening a `Db` whose table differs from what the program was compiled against is a `DbError`, before any query runs.

## Permissions

`Db` is a capability (chapter 3).

- A statement's kind is worked out over the whole statement: a `with` that deletes, `select ... for update` and a call to a function that changes something are writes. `uses` is checked against it: `Db.Read` can only read; `Db.Write` can also change rows, and satisfies a callee's `Db.Read`.
- Under a grant of `Db.Read` the host opens the connection read-only, so the engine refuses a write whatever the module says.
- The compiler writes the tables a program touches, and how, into the module. A grant can name tables and kinds, and a program that asks for more is refused when it is loaded.
- A grant can cap the rows one statement may change; going past the cap rolls the statement back and returns the `DbError` case that carries `BudgetExceeded`.
- `db.Preview(...)` needs `Db.Write`. It runs a statement in a transaction it rolls back, and gives the rows it would change and whether cascades or triggers would change more.

How a capability is narrowed (`Db.Read`) is settled with scoped capabilities; the names here are a sketch.

## Tests and agents

- `cairn test` gives each test a fresh in-memory database with the migrations applied, and grants the test `Db` on it.
- A recorded run (chapter 3) carries the rows each query returned, so a replayed test sees the same data.
- `db.Fork()` copies a SQLite database, for an agent to change and throw away.
- `cairn check --emit schema`, and the `schema` tool of `cairn mcp`, list every table and column with its type and keys, from the migrations.

## Vectors

A migration can declare a column of vectors, a `List<float>` in Cairn, and a checked query can order by distance to a parameter: pgvector on Postgres, sqlite-vec on SQLite. How a program writes it is designed with the AI library (Phase 6).
