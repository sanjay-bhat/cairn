# 8. Databases

Status: v0 draft. Designed in [decision 0043](../docs/decisions/0043-databases.md) and cut down to a first release by [decision 0113](../docs/decisions/0113-sqlite-first-and-smaller.md): SQLite, on Node 24.20 or later ([decision 0121](../docs/decisions/0121-what-the-database-keeps-of-its-tables.md)). What isn't built is under [Later](#later).

## One `Db`

`Std.Db` reaches the project's one database through a `Db`. The driver is the host's (chapter 7), not part of the program.

**The host opens the database.** `cairn.toml` names its file, and the program asks for it:

<!-- unchecked: a file by itself has no database, which is a project's -->
```cairn
using Std.Db;
uses Db.Read;

let db = (await Db.Open())?;
```

- `Db.Open()` gives a `Result<Db, DbError>`. Asked again in the same run, it gives the same `Db`.
- A program never says where the database is, and never sees its path. The file has to be inside the project's folder, links followed.
- `Db` is opaque, and only `Std.Db` makes one. It doesn't cross to JavaScript, nor become JSON.

## Queries are SQL, checked when compiling

<!-- unchecked: a file by itself has no database, which is a project's -->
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

| Call | Gives |
|---|---|
| `await db.Query<T>(sql)` | `Result<List<T>, DbError>`: every row |
| `await db.First<T>(sql)` | `Result<T?, DbError>`: the first row, or `None` |
| `await db.Execute(sql)` | `Result<long, DbError>`: how many rows it changed, those a cascade changed not counted |

**The SQL is a string written at the call**, plain, raw (`"""..."""`) or with values in it (`$"..."`), and nothing else: not a variable, a constant, a call, an `if` or a string built by `+` (C0309). The parameter's type is `Sql`, which only such a string becomes. For a condition only some calls have, write a statement for each.

**Each `{value}` is sent beside the SQL and is never part of it**, so what it holds can't change what the SQL does. It may stand only where SQL takes a value: compared with a column, in `set`, in `values`, as `limit` or `offset`, or as an argument of a function. As a table's or a column's name, in `order by`, or inside quoted text it is an error, and so is a format (`{x:F2}`) (C0310).

- **Its type** is what its place wants (C0311): `long`, `int`, `bool` or `Instant` for `integer`, `double` for `real`, `string` for `text`. An `Instant` straight in one of SQLite's date functions is an error: they count seconds and it is sent as milliseconds, so it is divided first, `date({at} / 1000, 'unixepoch')` (decision 0141).
- **An optional value** may stand where null can be stored. Compared with `=` it is an error, since nothing equals null: `where nick is {nick}` compares null as a value like any other.
- **A list** goes after `in`, with no brackets of its own: `where id in {ids}`. An empty one finds nothing.
- A `double` that isn't finite is refused when the statement runs, as `DbError.Refused`.

**A `limit` that comes to less than zero is `DbError.Refused`**, and no row is read (decision 0141): SQLite takes it for "every row". `limit -1` written out in the SQL is allowed, since it says so: it is how SQLite skips some rows and takes all the others, `limit -1 offset 20`.

**The SQL is held to the project's tables** (C0310), and an error points at the word inside the string: a table or a column that isn't there, with the closest name as its fix; a comparison of a number with text; an `update` or `delete` with no `where` (`where true` means every row); a column with no name in a `select` that stands for a table, since SQLite may take the outer table's for it; a second statement after a `;`. What is checked is `select` (joins, `where`, grouping, ordering, `limit`, subqueries, `with`), `insert` (with `on conflict`), `update` and `delete`, each with `returning`, and the functions on a list. Anything else is an error that says so. `with recursive` is refused: it is the easiest way to write a query that never ends.

**A table can have an owner**, and then a statement says whose rows it means, or it doesn't compile: [Whose rows](#whose-rows).

**A row fills a record** (C0312). Each column fills the field of its name, with case and underscores ignored (`created_at` is `CreatedAt`; `[Name("...")]` on the field says another); a column with no field and a field with no column are both errors. A column that can be null needs an optional field, and `where nick is not null` doesn't change that: `coalesce(nick, '')` does. A single column is a record of one field.

**The method has to suit the statement** (C0313): `Query` and `First` for rows, `Execute` for a change that gives none.

A program that asks for a database and has none, a file by itself or a project with no `[database]`, is told so (C0314).

### What is stored

| SQLite | Cairn |
|---|---|
| `integer` | `long`; `int`, which fails if the number is too large; `bool`, as 0 or 1; `Instant`, as whole milliseconds since 1970 |
| `real` | `double` |
| `text` | `string`, with no zero character (`\0`) in it |

A string with a zero character in it is refused on its way in, since SQLite takes one for the end of the text in some places and not in others. Text that another program stored with one may come back cut short there, depending on the version of Node.

The compiler can't tell a time from a count, since both are `integer`: that is the field's word. An `Instant` loses what is below a millisecond, so the one read back may not equal the one stored, and is before it: compare their `UnixMilliseconds`. Every value read is checked against the field's type, and one that doesn't fit is `DbError.Failed`: whole-number arithmetic past 64 bits, or a `real` that became infinite, is the usual way to meet it.

**SQL's words for text aren't Cairn's.** `lower`, `upper` and `like` know the letters A to Z only, so `lower('Éva')` is `Éva`. `length` counts whole characters, where a string's `Length` counts UTF-16 units: `length('😀')` is 1, and 2 in Cairn. Where it matters, do it in Cairn and store the answer.

### When it fails

`DbError` says why. A later version may add a case, so a `match` on one needs a catch-all ([decision 0110](../docs/decisions/0110-the-librarys-errors-may-grow.md)).

| Case | When |
|---|---|
| `Unavailable(Why)` | There is no database here, or its file can't be used |
| `Refused(Why)` | The run isn't granted that, a number wasn't finite, a string has a zero character in it, the `Db` is of a transaction that has ended, or a `limit` is below zero |
| `WrongSchema(Why)` | The tables aren't what the program was checked against |
| `Duplicate(Key)` | Another row has this already; `Key` is the columns, like `users.email` |
| `BrokenReference` | A row refers to one that isn't there, or is referred to by one that is |
| `CheckFailed(Why)` | A `check` of the table's, or a column that may not be null |
| `Busy` | Something else had the database for as long as this waited, five seconds, or the task was cancelled |
| `TimedOut(After)` | The statement ran for longer than it may, and was stopped |
| `TooManyRows(Limit)` | An answer over 100,000 rows |
| `TooManyBytes(Limit)` | An answer over 64 MB, or a value over 16 MB |
| `TooMuchMemory(Limit)` | A statement that needed more than 512 MB of memory, which was stopped |
| `BudgetExceeded(Capability, Limit)` | A limit of the host's on this run; no host sets one yet |
| `Failed(Why)` | Anything else |

No message holds a value the statement was given.

### How long a statement may run

A statement runs beside the program, which goes on meanwhile, and one that runs for too long is stopped ([decision 0123](../docs/decisions/0123-a-statement-can-be-stopped.md)):

- **The limit is 10 seconds**, or `seconds` under `[database]` in `cairn.toml`, a whole number from 1 to 3600. A built program is told with `--database-seconds`. It is `TimedOut`, with the limit it passed.
- **A cancelled task's statement is stopped with it.** So `await db.Query<Order>(sql).WithTimeout(Duration.Seconds(2))` is a shorter limit for one statement. A write that had run and wasn't saved yet is undone.
- **Nothing a stopped statement did is saved.** If it was in a transaction, all of that is undone, and later statements on the `tx` are `Failed`. The limit is on statements, never on saving what they did, so a `DbError.TimedOut` always means that nothing was.
- **The `TimedOut` of `WithTimeout` can't say that.** It comes when the time is up, whatever was happening then, and what was being saved at that moment is saved. So after one on a write or a whole transaction, look before writing it again, or write it so that a second time changes nothing.
- **Up to four statements or transactions run at once** in a program, all its requests counted together. Another waits its turn, and is `Busy` after five seconds. A transaction counts for as long as it is open, and the limit is on its statements, not on it: one that waits for something else, a request to another service or a model's answer, keeps its place all the while. On one `Db`, they are done one at a time and in the order they were asked.

This holds on Node, where the database is promised. In `cairn test`, a statement runs in the tests' own process and nothing stops it.

## Transactions

<!-- unchecked: a file by itself has no database, which is a project's -->
```cairn
using Std.Db;

enum OrderError { NoStock, Db(DbError Why) }

async Result<long, OrderError> Place(Db db, long item) uses Db {
    let taken = await db.Execute($"update items set stock = stock - 1 where id = {item} and stock > 0");
    return match taken {
        Ok(1L) => (await db.Execute($"insert into orders (item) values ({item})")).MapErr(e => OrderError.Db(e)),
        Ok(_) => Err(OrderError.NoStock),
        Err(e) => Err(OrderError.Db(e)),
    };
}

async Result<Result<long, OrderError>, DbError> Buy(Db db, long item) uses Db
    => await db.Transaction(tx => Place(tx, item));
```

`db.Transaction(tx => ...)` saves what the function did when it gives `Ok`. **Whatever else ends it undoes everything it did**: an `Err`, a `?` that returns one, a panic, the run's step limit, or its task being cancelled. The result has the function's own result inside: the outer `Err` is the database's (it couldn't begin, or couldn't save, and then nothing was saved).

- **`tx` is a `Db`**, so a helper is written once and takes either. It ends with the transaction: used afterwards, it is `Refused`.
- **While a transaction is open, a statement on the `Db` it was started from waits**, and never joins it. So the outer `db` awaited inside its own transaction is `Busy` after the whole wait: use `tx`.
- **A transaction inside a transaction** is undone by itself; if the outer one is undone, so is it.
- Cairn has no `async` lambda, so the lambda calls an `async` function.
- With `Db` granted, a transaction takes the file's lock as it begins; another program that wants to write waits.

## The schema is the migrations

A project with a database says so in `cairn.toml` and keeps numbered SQL files in `db/`:

```toml
[database]
dialect = "sqlite"
file = "data/shop.db"
seconds = 10            # how long one statement may run; 10 if it isn't said
```

```text
db/
  0001-orders.sql
  0002-order-status.sql
```

- The compiler applies them in order to a model of the schema, so no database is reached when building. A mistake in one is an error at its line. Two files with one number are an error.
- A migration holds `create table`, `alter table`, `drop table`, `create index`, `drop index`, and `insert`, `update` and `delete` to move data. A table must be `strict`.
- The database keeps a table of the migrations applied, each with a hash of its file, whose line endings don't count, since git changes them on Windows. A `Db` whose migrations differ from the program's is `WrongSchema`, before any statement runs. Names that start with `_cairn` are Cairn's own.
- **It also keeps the list of the tables and indexes they made**, and one that is gone or different is `WrongSchema`, by name. Tables, indexes and views that another tool added are let be, and no program can name them. A trigger is refused wherever it is, since it would change rows that no statement names.
- A file in `db/` that ends in `.sql`, however that is spelled, and isn't named like `0001-orders.sql` is an error, and so is one that starts with a byte order mark.
- A program can't change a schema, and `cairn run` never does. It refuses to start a program whose database is behind its migrations, or isn't what they make, and names the command that says more.

**`cairn db migrate`** says which migrations are applied, which are waiting, and what those would take from the rows there are: a table or a column destroyed, and rows deleted or changed. It changes nothing, and makes no file. (SQLite makes one, its `-shm`, beside a `-wal` that was copied here without it.) **`cairn db migrate --apply`** applies all that are waiting, or none:

- The database is copied first, beside itself, as `<file>.backup-` and the time, and the copy is named in the answer. It is the owner's to delete. A new database has nothing to copy. No program reaches a copy that is beside the database, whatever folder it was granted ([chapter 7](07-runtime.md)).
- It ends when the command does. A command that is stopped before the change is being saved has changed nothing, and leaves no copy.
- One transaction holds all the migrations. If any fails, or the machine stops, the database is as it was. A new database is made under another name and given its own when it is whole. It is in SQLite's WAL mode, so nobody who reads holds up one who saves; one made before v0.1.2 keeps the mode it has.
- A migration applied before has to be there still, with the same text, and one put in before it is refused. So is a database whose tables were changed by hand, and one that has tables and no migration of the project's: it is most likely another program's.
- It holds the file's lock while it works, but can't tell that a program is running. One that is goes on with the `Db` it has, and a statement the change broke is `WrongSchema`. A server that needs one more instance of the program opens the database again for it, and that is `WrongSchema` until the server is started again: some requests are answered, some get a `503`, and the log says why (`http.instance.failed`). Stop it first.
- `--format json` gives the same as data: the `database`, whether it is there (`made`), the migrations that are `applied`, those `pending`, and with `--apply` those applied `now`, each with its `number` and `name`, and the `backup`. The exit code is 0 when it did what was asked, 1 when something stops it, and 2 when it was asked wrongly ([every command's](../docs/commands.md)).

**`cairn db backup`** copies the database, at any moment, a program saving to it included ([decision 0137](../docs/decisions/0137-the-rest-of-research-q-and-r.md)). `--to` names a file, or a folder to put one in; without it the copy goes beside the database, as `<file>.backup-` and the time.

- The copy is the database as it was at one moment, and SQLite has read it through before it is given its name. One that fails leaves no file of that name. It never replaces a file that is there.
- Put elsewhere with `--to`, it is a file like any other, and a program granted that folder can read it.
- It changes nothing in the database, and reads neither the program nor the migrations, so it works in a project that doesn't build.
- `--format json` gives `database`, `backup` and `bytes`.

**`cairn db plans`** says which of the program's queries read a whole table to find a few rows, read or sort one again and again, or have a foreign key looked for in every row. It makes the tables in memory from the migrations and asks SQLite there; it never opens the project's database.

- Each query is told once, with every place it is written, and with an index that ends it: one it has tried, and never a guess. A query with no `where` wants every row, and is let be.
- It is a warning. The exit code is 0 with or without one, since SQLite's words for a plan may change with its version. It is 1 for a project with an error.
- It gives up after a minute, and names the migration that was running, if one was: with no rows but those they add, migrations take a moment.
- `--format json` gives `queries` and `warnings`, how many there are, and `slow`: each with its `message`, `table`, `sql`, `places` (`file`, `line`, `column`) and `indexes`.

A destroying migration says so in a line of its own, `-- destroys: orders.note`, or it doesn't compile. `delete` and `update` need no such line; the command lists the tables whose rows they touch, `insert ... on conflict ... do update` included, by the names those had before the migration, whatever it calls them on its way.

## Whose rows

A migration can say whose a table's rows are ([decision 0129](../docs/decisions/0129-tables-with-an-owner.md)). It says it in a comment, so that the file stays SQL:

```sql
-- owned: orders.customer_id by Customer
-- owned: lines.order_id through orders
-- owned: items by everyone
```

- **`by Customer`:** each row is the `Customer`'s that the column holds. `Customer` is an `opaque record` of the project with one field, of the column's type. If two have that name, write the full one.
- **`through orders`:** a row is whoever's the order is that the column refers to.
- **`by everyone`:** the rows are nobody's.
- A comment that begins this way and isn't right is an error. So is one that nearly says it of a real table: `owner:` or `owns:` for `owned:`, no colon, or between `/*` and `*/`. It may stand in any migration from the one that makes the table on. A table that is made again says it again.
- **Once a table has an owner, one that refers to it says its own,** or the migration is an error.

From then on every statement on an owned table has to be tied to an owner (C0319):

<!-- unchecked: a file by itself has no database, which is a project's -->
```cairn
async Result<List<Order>, DbError> Mine(Db db, Customer me) uses Db.Read
    => await db.Query<Order>($"select id, note from orders where customer_id = {me}");
```

- **Only a `Customer` says whose.** A `long` that holds the right number doesn't: it may be what a request or a model said. A `Customer` stands in SQL for the one value it is made of.
- **What ties a table** is what has to be so of each of its rows: a part of `where`, or of an inner join's `on`, joined to the others by `and`. It compares the owner's column, by `=` or `is`, with a `Customer`, or by `=` with the same thing in another table that is tied; or it looks for the row it goes through among those that are: `order_id in (select id from orders where customer_id = {me})`. Nothing else ties: not an `or`, a `not`, a list of owners, or a column in an expression. A left join's `on` ties the table it joins and no other.
- **Every table of a statement is held to this,** in subqueries, `with` and each half of a `union` too.
- **A new row is somebody's.** `insert` gives the owner's column a `Customer`, or one of their rows. `update` sets that column to one of those as well, never to a string or a number. In `on conflict ... do update`, the row in the way has to be theirs: by `where orders.customer_id = excluded.customer_id`, or by a key that holds the owner's column, if no index of the same columns has a `collate` on it.
- **A number that may be null is nobody's.** In a table whose `integer primary key` is the order's own number, `values ((select id from orders where ...), ...)` gives null when there is no such order, and SQLite then picks a number itself. Write `insert into sent (id, place) select id, {place} from orders where ...`, which adds nothing.
- **What a foreign key does is the statement's doing.** `on delete cascade`, `set null` and `set default`, and their like `on update`, change rows of another table. If those may be somebody else's, the statement is refused. They can't be where that table goes `through` this key, or where the key holds the owner's column on both sides, which SQLite then keeps the same. That suits `on delete cascade`; `set null` would clear every column of the key, the owner's among them:

  ```sql
  foreign key (customer_id, order_id) references orders (customer_id, id) on delete cascade
  ```

- **`EveryOwner` is for reaching everybody's:** a function that declares it is held to none of this, and whoever calls it declares it too (chapter 3). Signing in needs it, since it looks for one customer among all.
- **The file that declares `Customer` can't tie a statement,** since anything in it could make one. Keep it to that, and to how somebody becomes one.

What it doesn't do: it doesn't know that `me` is whoever is asking, which is for the file that makes a `Customer` to see to. An `insert` that ends in `Duplicate` tells that there is a row with that key, whoever's it is, and a `delete` that ends in `BrokenReference` that some row refers to this one. And what a migration does to the rows isn't held to it.

## Permissions

`Db` is a capability (chapter 3): `Db.Read` reads, and `Db` also changes rows.

- **`EveryOwner`** is a capability of its own, which `Db` doesn't cover: a run whose program reaches [rows of every owner](#whose-rows) has to grant it.
- **Each call uses what its SQL does**: `Query<T>("select ...")` uses `Db.Read`, and `Query<T>("delete ... returning id")` uses `Db`. `uses` is checked against that. Opening the database, and a transaction, use `Db.Read`.
- **Under a grant of `Db.Read` the host opens the file for reading only**, and an authorizer refuses everything but reading, whatever the module says of itself. No import takes SQL: a program calls a statement by its number, and all of them are prepared, under the authorizer, before the program is given a `Db`.
- **A program a model wrote can't have one.** Code mode (chapter 5) grants tools and nothing else.

`cairn run` gives a project's program the file its `cairn.toml` names. A module run by hand is told: `node app.mjs --grant Db --database data/shop.db`, with `--project <folder>` where the file is inside another folder than this one. From JavaScript, it is `instantiate({ grant: ["Db"], database: { file: "data/shop.db", root } })`.

| Host | |
|---|---|
| Node 24.20 or later | Works, and is tested |
| Deno, Bun | Not promised: what lacks the authorizer or the limits is `Unavailable` |
| `workerd`, a browser | `Unavailable`: there is no database there yet |

**A server's requests share the database.** `Http.Serve` runs each request in an instance of the program with nothing shared (chapter 7), and an instance's statements before `Serve` open its `Db`. Up to four of them are asking at any moment. Those that read run beside each other; those that write take turns by the file's own lock, each waiting up to five seconds.

## Tests

`cairn test` gives each test a database of its own, in memory, with the project's migrations applied and nothing else in it, and grants the test `Db` and `EveryOwner`. The project's file isn't opened. What one test writes, no other sees. A test's database holds up to 100 MB; past that a statement is `Unavailable`.

## Later

Designed in decision 0043 and not built:

- **`cairn check --emit schema`**: every table and column, from the migrations, as `cairn mcp`'s `schema` tool gives them (chapter 5).
- **Postgres**, through the same `Db`.
- **Grants that name tables**, and a cap on the rows one statement may change.
- **`db.Preview(...)`**, which runs a statement in a transaction it undoes and gives the rows it would change; and `db.Fork()`, a copy for an agent to change and throw away.
- **`Bytes` columns**, and columns of vectors with a distance to order by.
- **Recorded runs** (chapter 3) that carry the rows each query gave.
