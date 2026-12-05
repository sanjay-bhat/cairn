# 8. Databases

Status: v0 draft. Designed in [decision 0043](../docs/decisions/0043-databases.md); built in Phase 5 (SQLite) and after it (Postgres). Nothing here compiles yet.

## One `Db`, two dialects

`Std.Db` reaches SQLite and Postgres through one `Db` interface. Other databases come as packages. The drivers are the host's (chapter 7), not part of the program: SQLite runs inside the program on every host, and a server reaches Postgres through the host's driver.

## Queries are SQL, checked when compiling

```cairn
using Std.Db;

record Order(long Id, string Customer, long Cents);

async Result<List<Order>, DbError> Recent(Db db, string customer) uses Db.Read {
    return await db.All<Order>($"select id, customer, cents from orders
                                 where customer = {customer}
                                 order by id desc limit 20");
}
```

- A parameter of type `Sql` takes a string literal, interpolated or not, and nothing else. The compiler reads it as SQL in the project's dialect.
- Each `{...}` is a bound parameter, never text pasted into the query, so a value can't change what the query does.
- A table or column that the schema doesn't have is a compile error, with the closest name as the fix.
- `All<T>` gives a `List<T>`, `First<T>` an `Option<T>`, `Execute` the number of rows changed, each inside a `Result` with a `DbError`. A record's fields match the selected columns by name, with case and underscores ignored (`created_at` is `CreatedAt`), and by type; a column that can be `NULL` needs an optional field.
- An `update` or `delete` with no `where` is a compile error; `where true` means every row.
- `db.Transaction(async tx => ...)` commits when the lambda returns `Ok`, and rolls back on `Err` or a panic.
- `db.Preview(...)` runs a statement in a transaction it rolls back, and gives the number of rows it would change.

The SQL checked is `select` (joins, `where`, grouping, ordering, `limit`, subqueries), `insert` (with `returning`), `update` and `delete`; in migrations, `create table`, `alter table`, `drop table` and `create index`. Anything else is an error that says so.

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

The compiler applies them in order to a model of the schema, so no database is reached when building. `cairn db migrate` shows what a migration would do and applies it only with `--apply`. A step that destroys data (dropping a table or a column, or a column changed to a type that holds less) must say so in its file, or the migration is refused.

## Permissions

`Db` is a capability (chapter 3). Because a statement's kind is known when compiling, `uses` is checked against it: `Db.Read` can only read, `Db.Write` can also change rows, and `Db.Schema` can also change tables. A host's grant can name the tables and the kinds of statement it allows, and cap the rows one statement may change; going past a cap rolls the statement back and returns `DbError.Refused`. A connection string is a `Secret<string>`.

How a capability is narrowed (`Db.Read`) is settled with scoped capabilities in Phase 5; the names here are a sketch.

## Tests and agents

- `cairn test` gives each test a fresh in-memory database with the migrations applied.
- A recorded run (chapter 3) carries the rows each query returned, so a replayed test sees the same data.
- `db.Fork()` copies a SQLite database, for an agent to change and throw away.
- `cairn check --emit schema`, and the `schema` tool of `cairn mcp`, list every table and column with its type and keys, from the migrations.

## Vectors

A `vector(N)` column is a `List<float>`, and a query can order by distance to a parameter (`order by cosine_distance(embedding, {query}) limit 10`): pgvector on Postgres, sqlite-vec on SQLite. It comes with the AI library (Phase 6).
