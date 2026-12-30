# A program that remembers

Twenty minutes, Node 24.20 or later. You lend people your drill. They are lovely people, and you will never see that drill again unless somebody writes it down. So you will build the somebody: a small web service that knows who has what, and still knows after a restart.

Its memory is SQLite, a database that is one file on your disk. There is no server to install, no password to lose, and nothing to pay for.

The commands are for a Unix shell. If you haven't met Cairn yet, [the quick start](quick-start.md) or [a program of your own](your-own-program.md) is a gentler way in.

## 1. Install

```sh
mkdir lent && cd lent
npm init -y
npm install --ignore-scripts cairn-lang
```

## 2. Say there is a database

Save this as `cairn.toml`:

```toml file=cairn.toml
[package]
name = "lent"
version = "0.1.0"

[database]
dialect = "sqlite"
file = "data/lent.db"

[run]
grant = ["Db", "Serve", "Clock"]
```

The file's name is here and nowhere else. The program can't choose another, and never learns this one. `Db` lets a run read and write it. Grant `Db.Read` instead, and it opens for reading only, whatever the program has in mind.

## 3. Draw the tables

Tables are made by *migrations*: files of SQL in `db/`, numbered, each run once and in order. Save the first as `db/0001-things.sql`:

```sql file=db/0001-things.sql
create table things (
    id integer primary key,
    name text not null unique
) strict;

create table loans (
    -- One row for a thing at most: a drill is in one place at a time.
    thing_id integer primary key references things(id),
    who text not null,
    since integer not null
) strict;

insert into things (name) values ('Drill'), ('Ladder'), ('Good scissors');
```

`strict` has SQLite hold a column to its type. Without it, a number column cheerfully takes `"a few"`, so Cairn insists.

## 4. Write the program

What it does with the tables goes in a file of its own, with its test. Save it as `src/loans.crn`:

```cairn file=src/loans.crn
using Std.Db;
using Std.Time;

/// A thing, and who has it: `None` when it is at home.
record Thing(string Name, string? Who);

record Loan(string Thing, string Who);

enum LendError { NoSuchThing, AlreadyLent, Db(DbError Why) }

async Result<List<Thing>, DbError> Things(Db db) uses Db.Read
    => await db.Query<Thing>("""
        select name, who from things
        left join loans on thing_id = id
        order by name
        """);

async Result<void, LendError> Lend(Db db, Loan loan, Instant now) uses Db {
    let done = await db.Execute($"""
        insert into loans (thing_id, who, since)
        select id, {loan.Who}, {now} from things where name = {loan.Thing}
        """);
    return match done {
        Ok(1L) => Ok(()),
        Ok(_) => Err(LendError.NoSuchThing),
        Err(DbError.Duplicate(_)) => Err(LendError.AlreadyLent),
        Err(why) => Err(LendError.Db(why)),
    };
}

test "a thing is lent to one person at a time" {
    let db = (await Db.Open()).Unwrap();
    let now = Instant.FromUnixMilliseconds(0L);
    Assert.Equal(await Lend(db, Loan("Drill", "Ana"), now), Ok(()));
    Assert.Equal(await Lend(db, Loan("Drill", "Bo"), now), Err(LendError.AlreadyLent));
    Assert.Equal(await Lend(db, Loan("Boat", "Bo"), now), Err(LendError.NoSuchThing));
    let things = (await Things(db)).Unwrap();
    Assert.Equal(things.First(), Some(Thing("Drill", Some("Ana"))));
}
```

It is plain SQL, and the compiler reads it. It worked out your tables from the files in `db/`, so a column you misspelt is an error in your editor and not at midnight. A row lands in the record whose fields have the columns' names: `made_at` would fill `MadeAt`.

The `{loan.Who}` in the middle of the SQL would be a famous way to lose a database in most languages. Here the value is sent beside the SQL and never becomes part of it. Step 7 tries.

The service is `src/main.crn`:

```cairn file=src/main.crn
using Std.Db;
using Std.Http;
using Std.Time;

uses Db, Serve, Clock;

let db = (await Db.Open())?;

async Response Handle(Request request) uses Db, Clock => match (request.Method, request.Path) {
    ("GET", "/things") => match await Things(db) {
        Ok(things) => Response.Json(things),
        Err(why) => Failed(why),
    },
    ("POST", "/lend") => match request.Json<Loan>() {
        Ok(loan) => match await Lend(db, loan, Time.Now()) {
            Ok(_) => Response.Text("lent\n"),
            Err(LendError.NoSuchThing) => Response.Text("we have no such thing\n").WithStatus(404),
            Err(LendError.AlreadyLent) => Response.Text("somebody has it already\n").WithStatus(409),
            Err(LendError.Db(why)) => Failed(why),
        },
        Err(e) => Response.Invalid(e),
    },
    _ => Response.Status(404),
};

Response Failed(DbError why) {
    Log.Error("the database failed", error: $"{why}");
    return Response.Text("something went wrong here\n").WithStatus(500);
}

await Http.Serve(Handle);
```

## 5. Test it

```sh run
npx --no-install cairn test
```

Notice what you didn't do: make a database. Each test gets one of its own, in memory, with the migrations applied and nothing in it but what they put there. It is gone when the test ends, and your real file is never opened.

## 6. Make the database, and start

Start it now, and it declines:

```sh fails
npx --no-install cairn run
```

```text output
error: there is no database yet. The program didn't start
help: `npx --no-install cairn db migrate` says what is to be applied, and `npx --no-install cairn db migrate --apply` applies it
```

A program never makes its own tables, and `cairn run` never does it behind your back. Ask what would happen first. This changes nothing:

```sh run
npx --no-install cairn db migrate
```

```text output
  pending  0001-things

There is no database yet, and nothing was changed.
help: `npx --no-install cairn db migrate --apply` makes it, in `data/lent.db`
```

Then mean it:

```sh run
npx --no-install cairn db migrate --apply
```

```text output
  applied  0001-things

Made `data/lent.db`, with every migration.
```

Start the service in a second terminal, in the same folder, and leave it running:

```sh serve
npx --no-install cairn run --listen 127.0.0.1:8432
```

## 7. Lend something

```sh run
curl -s -H "Content-Type: application/json" -d '{"thing": "Drill", "who": "Ana"}' http://127.0.0.1:8432/lend
curl -s -H "Content-Type: application/json" -d '{"thing": "Drill", "who": "Bo"}' http://127.0.0.1:8432/lend
```

```text output
lent
somebody has it already
```

Sorry, Bo. Nobody wrote an `if` for that: the table allows one loan for each thing, the second is a `DbError.Duplicate`, and the program says so politely. Two people asking in the same instant get the same two answers, one each.

Now the famous trick, from somebody whose name is a small program:

```sh run
curl -s -H "Content-Type: application/json" -d "{\"thing\": \"Ladder\", \"who\": \"Bo'); drop table loans; --\"}" http://127.0.0.1:8432/lend
curl -s http://127.0.0.1:8432/things
```

```text output
lent
[{"name":"Drill","who":"Ana"},{"name":"Good scissors"},{"name":"Ladder","who":"Bo'); drop table loans; --"}]
```

The table is still there. Bo has an odd name, and the ladder.

Stop the service with Ctrl-C, start it again, and ask for `/things`: it remembers.

## 8. Keep it out of git

The database holds people's names, and so does every copy of it. Save this as `.gitignore`:

```text file=.gitignore
node_modules/
*.db
*.db-wal
*.db-shm
*.db-journal
*.backup-*
*.partial*
```

The first is the package. The next four are the database and what SQLite keeps beside it. The last two are the copies the next step makes, and a new database that was half made when the power went. The files in `db/` are the opposite: they are your source, so commit those.

## 9. Change your mind

You want to know who brought things back, too. **Never edit a migration that has been applied.** The database keeps a fingerprint of each and will notice. Add another. Save this as `db/0002-history.sql`:

```sql file=db/0002-history.sql
create table history (
    id integer primary key,
    thing_id integer not null references things(id),
    who text not null,
    since integer not null,
    returned integer not null
) strict;
```

Bringing a thing back is now two changes: the loan goes, and a line of history appears. If the power goes between them, the drill is with nobody and was never with anybody. So they go in a *transaction*: both happen, or neither does. Save this as `src/returns.crn`:

```cairn file=src/returns.crn
using Std.Db;
using Std.Time;

enum ReturnError { NotLent, Db(DbError Why) }

// `?` turns a DbError into a ReturnError through this.
extend ReturnError : From<DbError> {
    public static ReturnError From(DbError e) => ReturnError.Db(e);
}

record Out(long ThingId, string Who, Instant Since);

/// Who had it. The loan becomes history: both changes, or neither.
async Result<string, ReturnError> Return(Db db, string thing, Instant now) uses Db
    => (await db.Transaction(tx => Move(tx, thing, now)))?;

async Result<string, ReturnError> Move(Db tx, string thing, Instant now) uses Db {
    let loan = (await tx.First<Out>($"""
        delete from loans where thing_id in (select id from things where name = {thing})
        returning thing_id, who, since
        """))?;
    let Some(out) = loan else { return Err(ReturnError.NotLent); };
    (await tx.Execute($"""
        insert into history (thing_id, who, since, returned)
        values ({out.ThingId}, {out.Who}, {out.Since}, {now})
        """))?;
    return Ok(out.Who);
}

test "a thing that comes back can go out again" {
    let db = (await Db.Open()).Unwrap();
    let now = Instant.FromUnixMilliseconds(0L);
    Assert.Equal(await Return(db, "Drill", now), Err(ReturnError.NotLent));
    (await Lend(db, Loan("Drill", "Ana"), now)).Unwrap();
    Assert.Equal(await Return(db, "Drill", now), Ok("Ana"));
    Assert.Equal(await Lend(db, Loan("Drill", "Bo"), now), Ok(()));
}
```

`Transaction` hands you `tx`, a `Db` like the other, and saves what you did with it when you give `Ok`. An `Err`, a `?` that gives up, or a panic undoes the lot. Inside, use `tx` and only `tx`: the outer `db` waits for the transaction to end, and would wait in vain.

In `src/main.crn`, put this above the line that starts with `_`:

```cairn above=src/main.crn
    ("POST", "/return") => match await Return(db, request.Query("thing") ?? "", Time.Now()) {
        Ok(who) => Response.Text($"back from {who}\n"),
        Err(ReturnError.NotLent) => Response.Text("nobody has that\n").WithStatus(404),
        Err(ReturnError.Db(why)) => Failed(why),
    },
```

**Stop the service** with Ctrl-C before you change its tables. One that is still running was built for the old ones. It would answer some requests and refuse others, which is worse than being off.

<!-- stop: the script that follows this page stops the service here -->

Then look, and leap:

```sh run
npx --no-install cairn db migrate
```

```text output
  applied  0001-things
  pending  0002-history

Nothing was changed.
help: `npx --no-install cairn db migrate --apply` copies `data/lent.db`, then applies what is pending: all of it, or nothing
```

```sh run
npx --no-install cairn db migrate --apply
```

```text output
  applied  0002-history

`data/lent.db` has every migration.
As it was before, it is in `data/lent.db.backup-20261225T084448-261Z`.
```

Look at the list before you add `--apply`: a migration that deletes rows, or writes over them, says there whose.

If several were waiting and the third failed, none of them would have happened. The copy is a whole database, with everyone's names in it. It is yours to keep, and yours to delete: Cairn never does.

Start the service again, and the drill comes home:

```sh serve
npx --no-install cairn run --listen 127.0.0.1:8432
```

```sh run
curl -s -X POST -H "Content-Type: application/json" "http://127.0.0.1:8432/return?thing=Drill"
```

```text output
back from Ana
```

## 10. When a change takes something away

Say you would rather not keep who had what. Save this as `db/0003-forget.sql`:

```sql file=db/0003-forget.sql
alter table history drop column who;
```

```sh fails
npx --no-install cairn db migrate
```

```text output
error: db/0003-forget.sql:1:1: this destroys what is in `history.who`
  help: If that is meant, say so in a comment: `-- destroys: history.who`.
```

A dropped column doesn't come back, so you have to say it out loud. Put the line in:

```sql file=db/0003-forget.sql
-- destroys: history.who
alter table history drop column who;
```

```sh run
npx --no-install cairn db migrate
```

```text output
  applied  0001-things
  applied  0002-history
  pending  0003-forget
           destroys `history.who`

Nothing was changed.
help: `npx --no-install cairn db migrate --apply` copies `data/lent.db`, then applies what is pending: all of it, or nothing
```

A migration that deletes or changes rows is listed the same way, with no line of its own needed. This command looks at the migrations alone, so ask about the program before you apply anything:

```sh fails
npx --no-install cairn check
```

There it is, in red: `src/returns.crn` still writes that column. The column stays, then.

```sh run
rm db/0003-forget.sql
npx --no-install cairn check
```

## 11. One slow question

Somebody will ask your database something enormous one day, and it will probably be you. SQLite works in a process of its own, so the rest of your program goes on meanwhile: other requests are answered, timers fire, Ctrl-C works. And it doesn't go on for ever. After 10 seconds the statement is stopped, whoever asked gets a `DbError.TimedOut`, and nothing it had begun to write is kept.

To choose another limit, say so in `cairn.toml`, in whole seconds from 1 to 3600:

```toml file=cairn.toml
[package]
name = "lent"
version = "0.1.0"

[database]
dialect = "sqlite"
file = "data/lent.db"
seconds = 30

[run]
grant = ["Db", "Serve", "Clock"]
```

For one question that has to be quicker than the rest, `await Lent(db).WithTimeout(Duration.Seconds(2))` stops it after two, and so does cancelling the task it is in. A visitor who closes the page stops nothing: a server finishes a request it has begun.

Be careful with that on something that saves. `WithTimeout` answers when its time is up, not when the database has made up its mind, and a save that was half way at that moment is finished. So "timed out" there means "perhaps". Look before you do it again. A `DbError.TimedOut`, from the limit in `cairn.toml`, does mean no.

This is a seat belt, not a better road. Up to four statements run at once, so four enormous ones make the fifth person wait, and after five seconds that person is told `Busy`. A transaction keeps its place for as long as it is open, even when it is only waiting for something else, and nothing stops it. So don't ask a slow service, or a model, from inside one: ask first, then open it. What a statement costs is mostly up to you. We measured a join with no index to help it, on a laptop:

| Rows on each side | It takes |
|---|---|
| 3,000 | 0.45 s |
| 10,000 | 5 s |

Three times the rows, about ten times the wait. So:

- **Put an index on what you search and join by.** `create index loans_by_who on loans (who);`, in a migration. A primary key and a `unique` column have one already. `cairn db plans`, below, says which are missing.
- **Say `limit`** when a list is for a person to read. One that comes from a visitor can be anything: below zero it is `Refused`, so nobody gets every row by asking for `-1`, but a million is a million. Hold it: `limit {Math.Max(1, Math.Min(asked, 50))}`.
- **Do the heavy report somewhere else**: on a copy of the file, with a limit of its own.

You don't have to guess which questions are slow. Say you want to know what somebody has borrowed before. Save this as `src/habits.crn`:

```cairn file=src/habits.crn
using Std.Db;
using Std.Time;

record Past(string Name, Instant Returned);

/// What somebody has had and brought back, the newest first.
async Result<List<Past>, DbError> Habits(Db db, string who) uses Db.Read
    => await db.Query<Past>($"""
        select name, returned from history join things on things.id = thing_id
        where who = {who}
        order by returned desc
        """);
```

It is right, and quick today. Then ask what it will be like when half the town has borrowed the ladder:

```sh run
npx --no-install cairn db plans
```

```text output
warning: this query reads all of `history` to find what its `where` asks for
  --> src/habits.crn:8:29
   | select name, returned from history join things on things.id = thing_id where who = ?1 order by returned desc
   = help: `create index history_by_who on history (who);` ends that

5 queries, and 1 does more work the more rows there are. That is fine while a table is small.
An index goes in a new migration, and each makes saving to its table a little slower.
```

It reads the SQL in your program and the tables your migrations make, never your database, and asks SQLite how it would go about each query. One that reads a whole table to find a few rows gets a warning, with the line it is on and an index that ends it, if one that it tried does. It isn't guessing: it made that index and asked SQLite again. It doesn't see everything, though. The sorting of a `union` is one thing it won't tell you of.

A warning isn't a fault, and the command ends well with or without them. Twenty spoons can be read whole every time, for ever, and an index makes each save a little slower. It is a list of what will hurt when you are popular.

An answer over 100,000 rows or 64 MB isn't given at all: it is a `DbError.TooManyRows` or a `TooManyBytes`. One that needs more than 512 MB to sort is `TooMuchMemory`.

People who read don't hold up people who save, either. That is how a database made since v0.1.2 is kept: it writes to a file beside it, `lent.db-wal`, and tidies up later. One made by v0.1.1 still works, but change it. There, somebody's long question makes a save wait, and a save that was stopped half way can keep out a program that may only read. Stop the service and run this once:

```sh run
node -e 'new (require("node:sqlite").DatabaseSync)("data/lent.db").exec("pragma journal_mode = wal")'
```

That file beside it has two consequences. Everything that asks the database needs to write in its folder, even a program that only reads. And in a container, mount the folder and not the one file: if the container is killed, the last saves are in that file beside it, and go where the container goes.

## 12. Backups

The copy that `--apply` makes is from just before a change. It isn't a backup from last night. Don't make one with `cp` while the service runs: a write in the middle of it leaves you half of two databases. This is safe at any moment, with the service running and people saving:

```sh run
npx --no-install cairn db backup --to data/lent.db.backup-monday
```

```text output
Copied `data/lent.db` to `data/lent.db.backup-monday`: 29 KB, and the copy holds together.
```

"Holds together" means SQLite read the copy from end to end before it was given its name. (It doesn't hold each index against its table. SQLite's `pragma integrity_check` does that, and takes its time.) If something goes wrong half way, or you press Ctrl-C, there is no file with that name, rather than a bad one you find out about in March. Only a power cut, or its kin `kill -9`, can leave a file ending in `.partial`. That is half of everybody's data, so delete it. It never writes over a file that is there, so last Monday's is safe from this Monday's. Name a folder, and each copy in it is named by its time; say nothing, and it goes beside the database.

It changes nothing in the database, and it works when your program doesn't build, which is roughly when you'll want one. The database it copies is the one in the folder you run it in, so run it on the server. If that has only your built program, it needs three things more: Node, `cairn-lang`, and your `cairn.toml` in the folder that `data` is in. It reads nothing else of the project.

No program can open a copy that is beside the database, whatever folder you grant it: a copy is everybody's rows with none of the locks. Put one in another folder and it is a file like any other, so don't grant that folder to anything you wouldn't hand the database.

Then put it on another machine. A backup beside the thing it backs up is company for it, not safety. And nothing here runs it every night: that is `cron`'s job, or a calendar's, and either has a better memory than you.

To go back to one, stop the service, move the database and every file SQLite keeps beside it out of the way, and copy the backup to where the database was. Those files matter: `lent.db-wal` can hold the newest saves, and left where it is, it would add them to the backup:

<!-- stop: the script that follows this page stops the service here -->

```sh run
mkdir data/before
for f in data/lent.db data/lent.db-wal data/lent.db-shm data/lent.db-journal; do
  if [ -e $f ]; then mv $f data/before/; fi
done
cp data/lent.db.backup-monday data/lent.db
npx --no-install cairn db migrate
```

```text output
  applied  0001-things
  applied  0002-history

`data/lent.db` has every migration.
```

If it was made before the last migration, that one is pending again, and `--apply` brings it up to date.

## 13. When the database says no

Every call gives a `Result`, and a `DbError` says why it failed:

| `DbError` | What it means, and what to do |
|---|---|
| `Duplicate("loans.thing_id")` | Another row has that. Usually an answer for your user, as above |
| `BrokenReference` | The row points at one that isn't there, or others point at the one you are deleting |
| `CheckFailed(why)` | A `check` of the table's said no, or something that can't be null was |
| `Busy` | It waited five seconds for the database and got no turn: something held it that long, or other programs saved to it without a pause. Say so, and have them try again. Also what a cancelled task gets |
| `TimedOut(after)` | It ran for longer than it may, and was stopped ([above](#11-one-slow-question)). Nothing of it was saved |
| `WrongSchema(why)` | The tables aren't the ones the program was checked against. `cairn db migrate` says how |
| `TooManyRows(limit)`, `TooManyBytes(limit)`, `TooMuchMemory(limit)` | More rows, or bytes, than one answer may have, or more memory than one may use. Ask for less |
| `Unavailable(why)` | No database here, or not one that can be opened |
| `Refused(why)` | This run isn't granted that, the value can't be stored, or a `limit` is below zero |
| `Failed(why)` | Anything else |

None of them holds a value you sent, so one can go in a log. A later `0.2.x` may add a case, so keep a `_` in your `match`.

Four small print items about values. An `Instant` is kept in whole milliseconds. SQLite's own date functions count in seconds, so divide first: `date(at / 1000, 'unixepoch')`. Hand one straight to such a function and the compiler says so. Of a column it only knows that it holds whole numbers, so there it's on you: without the division you get nothing back, not an error. JSON has no `Instant`, so a record you send to a browser has the time as a `long` or a `string`. And a string with a zero character in it (`\0`) is refused, since SQLite would take that for its end.

## 14. Whose is it?

Everybody here sees every loan, which is how a shelf in the hall works. Most programs aren't one. In a shop, `where id = {id}` is a fine query that gives any customer any order, and nothing about it looks wrong.

So a migration can say whose a table's rows are. Try it on the loans. Save this as `db/0003-whose.sql`:

```sql file=db/0003-whose.sql
-- owned: loans.who by Friend
```

A `Friend` is a type of yours, `opaque`, so no other file can make one, and neither can JSON, JavaScript or a model. Save this as `src/friend.crn`:

```cairn file=src/friend.crn
/// Somebody who borrows things. What finds out who is asking goes in this file too.
opaque record Friend(string Name);
```

```sh fails
npx --no-install cairn check
```

Three errors, one for each place that reaches a loan without saying whose. The list of things shows everybody's. Bringing a thing back takes it from whoever has it. And lending believes whatever name the request came with, which is how Bo got the ladder. Each error says what would settle it: `who = {me}` in the SQL, where `me` is a `Friend` that the function was given. A few functions do mean everybody's, and say so: `uses EveryOwner`, which `cairn why EveryOwner` lists.

The comment is part of the program, so it is held to being right. A slip after `-- owned:` is an error, and so is a line that nearly says it of a real table: `-- owner: loans.who by Friend`, or one with no colon. Up to v0.1.3 all of these were only comments. If yours means nothing by it, begin it with another word.

A shelf in the hall is for everybody, so take it back:

```sh run
rm db/0003-whose.sql src/friend.crn
npx --no-install cairn check
```

[A help desk](../examples/18-help-desk/) keeps it, with a model that answers the customers and can cancel their orders. We ran it with a model that had been taken over and wanted somebody else's. [The rules](../spec/08-databases.md#whose-rows) are short.

## 15. Putting it somewhere real

`npx --no-install cairn build` writes the two files [a deployment](deploying.md) needs, `lent.wasm` and `lent.mjs`. They don't hold the database's place, nor how long a statement may run, so say both when you start:

```sh serve
npx --no-install cairn build
node --max-semi-space-size=8 lent.mjs --grant Db,Serve,Clock --database data/lent.db --database-seconds 30 --listen 127.0.0.1:8432
```

It too refuses to start on a database that is behind. The order for a new version is: stop, `cairn db migrate --apply`, start.

An agent that works on your project can ask `cairn mcp` for the tables, with its `schema` tool ([coding agents](agents.md)). It is told what the migrations make, and never sees a row.

## Not there yet

- **Postgres, or any database but SQLite.** The same `Db` is meant for it.
- **Hosts other than Node.** Deno and Bun aren't promised, and nothing stops a slow statement there. An edge worker has no disk to keep a file on.
- **A database for a program a model wrote.** [Code mode](quick-start.md) gives such a program tools, and nothing else.
- **A way back.** There are no "down" migrations. To undo one, write the next one, or go back to the copy.
- **Columns of bytes**, `with recursive`, and searching by likeness.
- **Letters beyond A to Z, in SQL.** `lower('Éva')` stays `Éva`, and `like` minds the difference between `é` and `É`. Cairn's own `ToLower()` knows both, so store what it gives if you need to search by it.

[The whole example](../examples/17-orders/) is a shop with stock, orders and the same tricks, and [the language reference](../spec/08-databases.md) has every rule.
