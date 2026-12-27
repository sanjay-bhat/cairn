# 0129: a table can have an owner, and a statement says whose rows it means

- Status: accepted (v0)
- Date: 2026-12-27

## Context

`select id, note from orders where id = {id}` is right in every way the compiler knew of, and it hands any customer any order. It is the most common hole in programs with a database, it is in none of the types, and a test finds it only if somebody thought of it. A model that writes the program leaves it out as people do. A model that runs a tool, and has read a stranger's letter, will find it.

The threat model said which rows may be seen is the program's to check. That was true, and nothing helped.

## Options

**A. The database checks,** as Postgres' row-level security does. SQLite has none. A host that rewrote each statement would have to be right about all of SQL while the program runs.

**B. A library:** `db.For(me).Orders`. It hides SQL behind something of ours, and one statement written beside it goes round it.

**C. The migrations say whose a table is, and the compiler holds each statement to it.** The compiler already reads every statement and knows every table. Chosen.

## Decision

```sql
-- owned: orders.customer_id by Customer
-- owned: lines.order_id through orders
-- owned: items by everyone
```

1. **A comment in a migration says whose a table's rows are.** `by` names a type of the program's, which has to be an `opaque record` with one field, of the column's type. `through` says that a row is whoever's the row it refers to is. `by everyone` says that nobody owns them. It may stand in a later migration than the table's.
2. **Once one table has an owner, a table that refers to it has to say its own,** or it is an error in the migration. A forgotten table would be the hole this closes.
3. **A statement that reads, changes or adds rows of an owned table has to be tied to an owner** (C0319): `customer_id = {me}`, where `me` is a `Customer`. A `long` with the right number in it isn't one.
4. **What ties a table is only what must be true of each of its rows:** a part of its `where`, or of an inner join's `on`, joined to the rest by `and`, that compares the owner's column with the value, or with a column that is tied itself: `lines.order_id = orders.id`, or `order_id in (select id from orders where customer_id = {me})`. An `or`, a `not`, a function round the column or a list ties nothing. A left join's `on` ties only the table it joins.
5. **A new row says whose it is,** and an update sets the owner's column only to an owner, or through a row that is tied. In `on conflict ... do update` the row in the way has to be tied too, by the `where` or by a key with the owner's column in it. A key ties nothing if an index of the same columns has a `collate` on that one, since such an index can take `Ana` for `ana`. And where the owner's column is the table's own number, as in a table with one row for each order, it can't be given what may be null: SQLite would number the row itself, and the number may be another order's.
6. **What a foreign key does to other rows counts as the statement's.** With `on delete cascade`, deleting an order deletes what refers to it. If that may be somebody else's, the statement is refused, and so is an update that a key passes on. It is sure to be the same owner's where the table goes `through` that key, or where the key holds the owner's column on both sides: `foreign key (customer_id, order_id) references orders (customer_id, id)`. Such a key goes with `on delete cascade`, or with none: `set null` would clear the owner too.
7. **To reach everybody's, a function says `uses EveryOwner`.** Whoever calls it says so as well, a run has to grant it, and `cairn why EveryOwner` lists every place that does. `Db` doesn't cover it.
8. **In the file that declares the owner's type, no statement counts as tied,** since anything there could make one. That file is the one to read to know who can be a `Customer`, so the compiler asks for it to be only that.
9. **A comment that says it wrongly is an error,** not a comment: `-- owned:` with a table that isn't there. So is one that says it of a real table in nearly the right way: `owner:`, `owns:`, no colon, a letter wrong, or between `/*` and `*/`. A table that had an owner and is dropped has to say it again when it is made anew, however much later. In silence it would leave the table to everybody.

`cairn mcp`'s `schema` tool gives each owned table's owner and the condition that ties it, so an agent writes it the first time.

### Why it isn't `Db.Everyone`

The dot rule says that `Db` covers whatever starts with `Db.`, in a clause and in a grant. Every program with a database grants `Db`, so each would have been granted this one the day it was built. A capability that a wide grant hides isn't worth declaring. In a test it is granted, since a test's database is its own.

## Why

- **The comparison is left in the SQL,** where it can be read, and where an index serves it. The compiler adds nothing to a statement: what is written is what runs.
- **The type carries the proof.** `Customer` is opaque, so one in hand came from the file that checks who is asking. That is what makes `{me}` mean anything ([0040](0040-what-a-module-shows.md)), and it holds against JSON, a model's answer and JavaScript, none of which can make one.
- **The compiler errs to one side.** What it can't follow is an error with a way to say it, never a statement let through.
- **A comment, because a migration has to stay SQL** that SQLite and every other tool reads. `-- destroys:` is one already ([0113](0113-sqlite-first-and-smaller.md)).

## How we know

`scripts/test-owners.mjs` makes 40,000 statements at random over nine tables. Each one that the compiler takes as Ana's is run in the real SQLite on two databases which hold the same rows of hers and different ones of everybody else's. It has to read the same from both, and leave the others' rows alone. About 4,700 a run are taken as hers, and over six seeds none reached anybody else's. Of those the compiler refuses, about one in six does.

**That says something of the statements it makes, and nothing of the rest.** The first version passed it over eight seeds, and then a fresh reviewer reached another customer's rows in three ways: a null for a number that SQLite then gave out itself, an index that takes one spelling for another, and `on delete cascade`. The test had no such tables. It has them now, and finds all three in the first version, 172 times in 24,000 statements.

To see whether it would notice, eight of the checker's rules were taken out, one at a time. This test caught six. The other two, a `union` of which one half is tied and an `is` between two columns that are both null, are caught by tests of their own (`tests/sql_owners.rs`), which hold every rule. What came of the review was taken out piece by piece too, sixteen of them, for this record and [0128](0128-what-a-tool-is-given-by-the-program.md). One went unnoticed, that a secret brings no text, and has its test now.

`examples/18-help-desk` is a shop's agent with [0128](0128-what-a-tool-is-given-by-the-program.md) and this together, run against a stand-in for a model that has been taken over and tries for another customer's order in every way it has.

## Left out

- **Two owners of one row,** a shop and a customer, and rights that aren't owning: a clerk who may read and not change. `EveryOwner` in a file that checks is what there is.
- **Migrations.** What one does to the rows is its author's, and a person applies it.
- **Tables said to have no owner by default.** A project that says nothing about owners is held to nothing, as before.

## Consequences

- **A program that built still builds.** A project has to ask for this, with one exception: a comment in a migration that begins `-- owned:` was only a comment, and is now held to this, as is one that nearly says it of a real table. The release notes say so.
- **A key can still tell.** An `insert` that fails with `Duplicate` says that a row with that key exists, whoever's it is. A `delete` that fails with `BrokenReference` says that some row refers to this one. Put the owner's column in the key, or don't show the difference.
- **Some tables need a longer key.** Where one customer's row may hang on another's, `on delete cascade` can't be used by either without `EveryOwner`.
- **A project that has a group of capabilities called `EveryOwner`** keeps it, since its own names win. It has to give it another name before a function can reach everybody's rows.
- **One value of the owner's type is enough for a table.** That it is the right `Customer`, the one who is asking, is the program's to see to.
- **`EveryOwner` lifts the rule for a whole function.** Keep such a function small.
- **A program with a database and an agent has a size limit of its own,** which none had: 300 KB unpacked and 85 KB compressed, held by the help desk, which is 292 KB and 78 KB.
