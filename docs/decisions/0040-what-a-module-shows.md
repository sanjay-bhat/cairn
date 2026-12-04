# 0040: What a module shows: opaque types, and an interface nobody types

- Status: accepted (v0)
- Date: 2026-12-04

## Context

Decision 0033 took two practices from OCaml as Jane Street uses it, for the design of modules:

- **A type can hide what it is made of.** A value that was checked once (an email address, a positive amount) stays checked, because there is no other way to get one.
- **Every module has a written interface, generated and never typed.** A reader, person or agent, takes in a few hundred tokens of interface in place of the file.

Decision 0039 makes a folder a namespace and `public` mean exported, with everything inside a package visible to all of it. That leaves no wall inside a package. An application is one package, and more and more of its files are written by agents: a `checkout.crn` that can write `Email("not an email")` has a hole in it that no review of `email.crn` will find.

## Options

For hiding what a type is made of:

1. **`opaque`: hidden outside its file.** Outside the file that declares it, nothing the type is made of can be used: no building one, no fields, no patterns, no `with`.
2. **Readable, but not buildable.** Only construction and `with` are hidden; other files still read fields and match (OCaml's `private` types, Kotlin's private constructor). Less to write, since no accessor is needed. But it is two rules where option 1 has one, and other files come to depend on the type's fields.
3. **No new feature.** A class whose constructor isn't `public`. Classes compare by identity, so two equal emails would differ, and it guards only against other packages, not the next file.

For the interface:

1. **On demand now, a file at publishing.** A command and an MCP tool produce it fresh; a committed file of a package's `public` surface arrives with `cairn publish` (Phase 8).
2. **Committed files from the start**, one per namespace, with `cairn check` failing on a stale one. Every pull request shows its API changes, and every signature change needs a regenerate step, which agents will forget.
3. **On demand only, never a file.** Then nothing shows an API change when a package is published.

## Decision

Option 1 for each, chosen by the maintainer.

### `opaque`

`opaque` is written before `record`, `enum` or `class`, after `public` when both are there:

```cairn
// src/email.crn
public opaque record Email(string Value) {
    public static Email? Parse(string text) {
        let clean = text.Trim().ToLower();
        return if (clean.Contains("@")) Some(Email(clean)) else None;
    }

    public string Text => Value;
}

// any other file
void Invite(string input) {
    let email = Email.Parse(input);    // an Email?: the only way to get one
    let forged = Email("x");           // error: Email is opaque
    let raw = email.Unwrap().Value;    // error: use .Text
}
```

**In the file that declares it, it is an ordinary type.**

**Everywhere else, in the same package or another, what it is made of doesn't exist:** its fields, its cases and its constructor. Its methods and properties are members like any others, and follow decision 0039's one rule: `private` for the file, nothing for the package, `public` for everyone.

| Outside its file | |
|---|---|
| Naming it in a type, passing it, storing it, returning it | Yes |
| Calling its methods and properties, static ones included | Yes, by the usual rule |
| `==` (by value for a record or an enum, as always) | Yes |
| Use as a map key or in a set | Yes, when its fields allow it, as for any record |
| Printing it | Yes |
| Building one: `Email("x")`, or naming an opaque enum's case | No |
| Reading a field, or writing one of an opaque class | No |
| Taking it apart in a pattern, or matching on its cases | No |
| `with` | No |

- **The constructor is the file's own door.** Every method written in the file that isn't `private` is a door for the package, and must keep what the type promises. A helper that builds one unchecked, for the file's own use, is marked `private`:

  ```cairn
  private static Email Unchecked(string s) => Email(s);
  ```

  That is what "audited by reading one file" means: the file holds every way in, and the ones without `private` are the ones to read.
- **An `extend` block is in the file it is written in.** One in another file sees the type as that file does, and can't build it.
- **An interface the type implements is a door the author opened.** If `email.crn` implements `From<string>` for `Email`, any file can convert a string into one through it. That is the author's choice, made in the one file.
- **Tests are other files too.** A test in another file gets an `Email` the way everyone does. A `test` block in `email.crn` itself sees inside.
- **A typed hole helps, and tells nothing.** `check` lists, for a `todo()` that needs an `Email`, the functions that return one, which outside its file are the only ways to get one. It never lists a hidden field as something nearby.
- **`opaque` guards how a value is made, not who may see it.** An opaque value prints as any value does, field names included (decision 0015), which keeps a failed `Assert.Equal` readable. A value that must not be seen is a `Secret<T>` (Phase 5).
- **Nothing is worked out from its fields for other files, except what `==` needs.** It compares and hashes by value. It has no order from its fields: it sorts if it implements `Comparable` itself. And no schema is made from its fields: Phase 6 parses a model's reply into a type, and that parser must not build an `Email` behind the file's back. Until Phase 6 says how an opaque type takes part (most likely through a `Parse` it declares), asking a model for a type with an opaque type inside it is an error.

### The interface

**A file's interface is what other files can use of it**:

- every declaration with its full signature (generics, `where`, `uses`);
- a record's fields, an enum's cases, a type's members;
- for an opaque type, its name and its methods and properties, and not what it is made of;
- for a constant, its type and the expression it is worked out from;
- nothing that is `private`;
- for every type, what it can do that another file's check depends on: whether it can be a key, whether it has an order, whether it has a schema. For an opaque type these are stated without the fields behind them. A change to a field that changes one of them changes the interface; any other change to a hidden field doesn't.

No bodies and no positions.

- **`cairn check --emit interface <file or folder>`** prints it as Cairn declarations without bodies, a namespace at a time, with the first paragraph of each doc comment. `--public` keeps only what other packages see.
- **`cairn mcp` gains an `interface` tool**, its tenth: a file or a folder, and optionally `public`. An agent asks what `Acme.Orders` offers in place of reading its files.
- **It is the same thing the compiler uses.** Decision 0039's database checks a file against the interfaces of the files it reads. The printed interface is that, written out with the doc comments added, so it can't say something the compiler doesn't believe. Doc comments are not part of what the database compares, so editing one checks no other file again.
- **Nobody types one, and none is committed in Phase 4.** It is made when asked for, so it is never stale.
- **At publishing (Phase 8), the public view becomes a file** in the package, checked in CI. Its diff is the change to the package's API, and the check for breaking changes builds on it. `cairn docs --llms` (chapter 5) writes the same view with the doc comments in full.

```text
$ cairn check --emit interface src/orders

namespace Acme.Orders

/// Looks up an order by its id.
public async Result<Order, NotFound> Find(string id) uses Net;

public record Order(string Id, Money Total);

double Total(Order order);
```

## Why

- **A file is the wall, not the package**, because the invariant of a type is then audited by reading one file. Inside an application there is only one package, and that is where forged values come from.
- **Everything it is made of is hidden, not only construction.** One sentence states the rule, and a type's fields can change without touching another file. The cost is a one-line accessor, a pattern every model knows.
- **Its methods keep the ordinary rule**, so `public` still means one thing (decision 0039). A first draft hid every member without `public` from other files; the independent review pointed out that this gave `public` a second meaning and left no way to offer a helper to the package without exporting it. Its second pass pointed out the opposite gap, a helper meant for the file alone, and `private` closes that one.
- **A modifier, not a private constructor**, because records are Cairn's data, they compare by value, and a record's constructor is its declaration: there is nowhere else to write "private".
- **"Your product can safely run" (decision 0032).** Permissions limit what code may reach. Opaque types limit what values can exist. An agent's tool that takes a `PositiveAmount` cannot be handed a negative one by any code path, whoever wrote the caller.
- **On demand, not committed**, because a generated file that must be kept fresh is a step, and steps get skipped. The place a committed interface pays for itself is a published package, where its diff is what a reviewer most needs.
- **The interface is for review, not power** (decision 0033): a change to a body changes no interface, so a reader of the interface diff sees at once whether a change stayed inside.

## Consequences

- `opaque` becomes a keyword. Chapters 1, 2 and 6 of the spec describe it.
- New errors when built, each with a corpus program: building, reading, writing, matching or copying an opaque type outside its file. Each names the functions that return one.
- `cairn check --emit outline` stays what it is, a view of how the parser read one file. The interface is the view other files get.
- `docs/agents.md` gains the `interface` tool when it is built.
- Records, tuples and enums that sort field by field (Phase 4's library milestone) leave opaque types out, as above. That feature needs a decision record of its own.

## Open

- **Every way a value arrives from outside the program is the same question**: a model's reply parsed into a type (Phase 6), a host handing a record in (the second round of Phase 4's design), a recording replayed (Phase 5). None may build an opaque value behind its file's back, and each design has to say how.
- Whether the standard library offers opaque types of its own (`Url`, `Email`), decided with the library's list (decision 0041).
- A committed interface for an application, not only a package, if reviewers ask for one.
