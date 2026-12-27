# 0128: what a tool is given by the program, and not by the model

- Status: accepted (v0); it builds the first half of item 19 of [0072](0072-serving-state-and-caches.md) (proposal G-4) in another form: where that says `context:`, read `with`
- Date: 2026-12-27

## Context

A `[Tool]`'s parameters were all the model's ([0125](0125-an-agent-and-when-it-asks.md)). So a tool that works for one customer had two ways to be told which. The model names the customer, and then whoever talks the model round names another. Or a top-level value holds it, which a server can't have, since it answers many people. A tool that needs a `Db` had the same trouble, and a `Db` has no schema, so it was an error that told people to write a function in between, which had nowhere to get one either.

Two researchers who didn't see each other's work both put this among their first three ([Q](../research/2026-12-26-database-next.md), [R](../research/2026-12-26-ai-library-next.md)).

## Options

**A. `context:` on the agent,** as 0072 planned: `Agent.Run(..., context: me)`, and a tool marks the parameter it wants it in. One value for every tool, matched by its type. A tool that isn't given one is found out when it is called, or needs a rule about types that no other call has.

**B. An attribute on the parameter,** `[Given] Customer me`. It says what the type already says.

**C. The program gives them where it names the tool,** `CancelOrder with { db = db, me = me }`. Chosen.

## Decision

```cairn
/// Cancel one of the customer's orders.
[Tool]
async Result<string, DbError> CancelOrder(
    Db db,
    Customer me,
    /// The order's number.
    long id) uses Db.Write { ... }

tools: [CancelOrder with { db = db, me = me }]
```

1. **A parameter no model could make is the program's to give.** That is one of an opaque type, a `Db` among them, a class, an interface or a secret, or of a record that holds one. Its type says so where the tool is declared, so the same tool reads the same everywhere. A parameter a model could make is the model's, and the program can't give it. A map, a function or a buffer is still an error: a model that should have filled it in needs a list or a record.
2. **`with` gives them by name, where the tool is named.** One that is missing is an error (C0316), whose fix fills in the names that are in scope. So is one given twice, one the tool doesn't have, and one that is the model's.
3. **The model is never told of them.** They aren't in the tool's schema, and an argument by such a name is refused like any other it doesn't have, before the tool runs.
4. **They are worked out once, in the order written, where the tool is named.** Each call of the tool gets the same values. A tool named again can be given others.
5. **It is the same in `Agent.Run`, `Chat` and `Mcp.Answer`,** since all three take a `Tool`. A saved conversation holds none of them: it is opened with a list of tools, which are given theirs again.
6. **Whoever names the tool is charged for what it uses,** as before ([0048](0048-uses-checked-and-the-first-bindings.md)).
7. **What a tool is given counts too,** when it is judged by [0125](0125-an-agent-and-when-it-asks.md)'s rule. A value that may hold text, and that isn't written out in the program, may be a letter a stranger sent: what the tool answers then counts as from outside. A list or anything else that can be changed isn't taken for written out by its name, since something may have been added to it. A value that can be changed, or whose type doesn't say, means that the tool may change something. An owner ([0129](0129-tables-with-an-owner.md)) and a secret bring no text, and what the author says in `[Tool(...)]` goes before all of it.

The seventh wasn't in the first version. A fresh reviewer gave a tool a stranger's letter with `with`, and the model then paid a bill without anybody's yes. A second reviewer did it again with a letter added to a list that had been written out, and that worked in v0.1.3 too, with no `with` in it: a tool that gives a top-level `$"{lines}"`.

## Why

- **It is the word the language has.** `with` already means "the same, with these filled in".
- **Forgetting is an error when it is compiled.** With A, a tool whose context isn't there is one more thing to find out in production.
- **The type decides, so the safe way is the short one.** To keep something from the model, give it a type of its own: `opaque record Customer(long Id);`. No other file can make one ([0040](0040-what-a-module-shows.md)), so whoever has one got it from the file that checks who is asking.
- **A plain `long customerId` stays the model's.** That is a rule people can fall over, and C0316 says it at the place: a parameter is the program's when no model could make its type.

## Left out

- **The warning of 0072's item 19,** for a tool that takes an opaque id and no viewer. An opaque id has no schema, so such a tool can't be named without giving it one.
- **Parameters the program gives though a model could make them,** by an attribute. A type of its own does it, and the reader sees why.

## Consequences

- **A program that built still builds.** Such a parameter was an error before.
- **What the tool does with what it is given is its own affair.** One that is given a `Customer` and reads everybody's orders is still wrong. [0129](0129-tables-with-an-owner.md) makes that an error too.
