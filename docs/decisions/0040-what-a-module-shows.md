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

1. **`opaque`: hidden outside its file.** Outside the file that declares it, the type is its name and its `public` members.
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
    public static Email? Parse(string text) =>
        text.Contains("@") ? Some(Email(text.Trim().ToLower())) : None;

    public string Text => Value;
}
```

**In the file that declares it, it is an ordinary type.**

**Everywhere else, in the same package or another, it is its name and its `public` members, and nothing else:**

| Outside its file | |
|---|---|
| Naming it in a type, passing it, storing it, returning it | Yes |
| `==`, and use as a map key or in a set (by value for a record or an enum, as always) | Yes |
| Printing it | Yes |
| Calling its `public` members, static ones included | Yes |
| Building one: `Email("x")` | No |
| Reading a field, naming a case, a member without `public` | No |
| Taking it apart in a pattern | No |
| `with` | No |

- **Tests are other files too.** A test in another file gets an `Email` the way everyone does. A `test` block in `email.crn` itself sees inside.
- **A typed hole helps.** `check` lists, for a `todo()` that needs an `Email`, the functions that return one. Outside its file those are the only ways to get one, so the list is the whole answer.
- **`opaque` guards how a value is made, not who may see it.** An opaque value prints as any value does (decision 0015), which keeps a failed `Assert.Equal` readable. A value that must not be seen is a `Secret<T>` (Phase 5).
- **No schema is made from an opaque type's fields.** Phase 6 generates a JSON schema from a type and parses a model's reply into it; that parser must not build an `Email` behind the file's back. How an opaque type takes part in typed model output (most likely through a `Parse` it declares) is Phase 6's decision. Until then, asking a model for a type with an opaque type inside it is an error.

### The interface

**A file's interface is what other files can use of it**: every declaration with its full signature (generics, `where`, `uses`), a record's fields, an enum's cases, a type's members, and the first paragraph of each doc comment. No bodies and no positions. An opaque type shows as its name and its `public` members.

- **`cairn check --emit interface <file or folder>`** prints it as Cairn declarations without bodies, a namespace at a time. `--public` keeps only what other packages and the host see.
- **`cairn mcp` gains an `interface` tool**, its tenth: a file or a folder, and optionally `public`. An agent asks what `Acme.Orders` offers in place of reading its files.
- **It is the same thing the compiler uses.** Decision 0039's database checks a file against the interfaces of the files it reads. The printed interface is that, written out, so it can't say something the compiler doesn't believe.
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
- **Everything hidden, not only construction.** One sentence states the rule, and a type's fields can change without touching another file. The cost is a one-line accessor, a pattern every model knows.
- **A modifier, not a private constructor**, because records are Cairn's data, they compare by value, and a record's constructor is its declaration: there is nowhere else to write "private".
- **"Your product can safely run" (decision 0032).** Permissions limit what code may reach. Opaque types limit what values can exist. An agent's tool that takes a `PositiveAmount` cannot be handed a negative one by any code path, whoever wrote the caller.
- **On demand, not committed**, because a generated file that must be kept fresh is a step, and steps get skipped. The place a committed interface pays for itself is a published package, where its diff is what a reviewer most needs.
- **The interface is for review, not power** (decision 0033): a change to a body changes no interface, so a reader of the interface diff sees at once whether a change stayed inside.

## Consequences

- `opaque` becomes a keyword. Chapters 1, 2 and 6 of the spec describe it.
- New errors when built, each with a corpus program: building, reading, matching or copying an opaque type outside its file. Each names the type's `public` members that return one.
- `cairn check --emit outline` stays what it is, a view of how the parser read one file. The interface is the view other files get.
- `docs/agents.md` gains the `interface` tool when it is built.

## Open

- How an opaque type takes part in schemas and typed model output (Phase 6).
- Whether the standard library offers opaque types of its own (`Url`, `Email`), decided with the library's list (decision 0041).
- A committed interface for an application, not only a package, if reviewers ask for one.
