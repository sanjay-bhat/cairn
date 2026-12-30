# 0145: Two packages in one program

- Status: accepted (v0); it settles points 6 to 8 of [0144](0144-phase-8-plan.md), and says that a package's files have no namespace of their own choosing, which [0039](0039-modules-across-files.md) left to `namespace` in `cairn.toml`
- Date: 2026-12-30

## Context

The first milestone of [Phase 8](../phase-8.md) is what the language says when a program has code of several packages: whose method is meant, what a package shows, and what it may change without breaking whoever uses it. It was tried with folders on one disk and no download, because a rule can't be taken back once somebody has published a package that leans on it.

Three things were found by trying.

- **"The package's own wins" isn't enough for generic code.** `show` says that a `Dot` of `shapes` is an `IShow`, `tell` says it is an `ITell`, and both ask for `string Show()`. `tell`'s generic code calls `x.Show()` for a `T : ITell`, compiled for `Dot`. What it means depends on the interface that was asked for, and not on where the call is.
- **An addition nobody else can call still has to be kept apart.** Two packages may each have a helper `Loud()` on `string`, without `public`. Neither is anybody else's business, and by today's rule the second stopped the build.
- **A package can take the library's place.** A `public int Length()` that a package adds to `string` would have been what every file that opens it means by `.Length`.

## Decision

**A line in `[dependencies]` names a package and its folder:** `slugs = { path = "../slugs" }`. The files under the package's `src/` become part of the program. Its `src/main.crn` and its `tests/` don't: they are its own.

**Names**

1. **A package's root namespace is the one its name gives,** `Slugs` for `slugs` and `Acme.Slugs` for `@acme/slugs`. `namespace = "..."` is for a program that nobody uses as a package. A package's name is given out once, and a namespace by nobody, so a package that chose its own could choose somebody else's.
2. **A file reaches the packages that its own `cairn.toml` names,** and not those that they name in turn (C0240). What isn't `public` is the package's own (C0246).
3. Two packages with one name, a circle, and two owners of one namespace are refused when the project is read (C0315).

**What a package adds to a type that isn't its own** (`extend string { ... }`)

4. **It is seen in the files that open its namespace with `using`,** if it is `public`. In the package itself it is seen everywhere, as before. A file that doesn't open it is told which `using` would do (C0203).
5. **Your own wins.** For a name after a dot, a file means what its own package added, then what the type has itself, then what it opened. Two that it opened with one name are an error where the name is used (C0239), and only there: a file that uses neither isn't told.
6. **A package may not put a `public` member in the place of one that the library has** (C0211). A program may, and is warned (C0324), as may a package for itself. When the library gains a member that a package had first, the package's goes on being meant by whoever opens it.
7. **Only the package that has the type, or the interface, says that the one is the other** (C0328). Two others could each say it, each in their own way, and there would be no telling which holds. A record of your own round the value is the way out, and the message says so.
8. **A value is asked by the interface's name.** Through an interface, or a `where T : IShow`, a call means what that package's block says, whatever the file has open.

**What may change later**

9. **`[MayGrow]` on a `public` enum says that it may get another case.** A `match` on it in another package has an arm for what it doesn't name (C0209). Without it an enum is complete: a new case breaks whoever matches on it.
10. **There are no editions.** `cairn = "0.2"` in a package's `cairn.toml` says already what it was written for, and an older Cairn refuses it. If the language ever has to read one file in two ways, that line is where a compiler looks. Until then every package in a program is read by one set of rules.

**What the tools do.** An error in a package's file stops the build and is shown. A package's warnings are for whoever keeps it. `cairn check` counts your files. `cairn fmt`, `cairn fix` and an editor's rename change nothing in a package, and `cairn test` runs your tests.

## Why

- **`using` is already how a file says whose names it means.** The answer to two packages with one method is the one C# and Rust give, and it needed no new word.
- **An error at the call and not at the `using`,** because a package may gain a method next month. A file that opens two packages and never says `.Slug()` has nothing to choose.
- **Your own before the type's own,** because of the same month: a package that gives its `Dot` a `Mine()` later must not change what your `Mine()` means.
- **[MayGrow] on the enum and not on the `match`,** because only its author knows. Rust has the same (`#[non_exhaustive]`), and Swift's libraries have it the other way round.
- **No editions,** because Rust needed them after it had promised that nothing breaks. Cairn hasn't yet ([0138](0138-the-road-to-1-0.md)), and the promise it does make is kept without them ([docs/promises.md](../promises.md)).

## Consequences

- Nothing changes for a program without packages, and the module it builds is the same byte for byte.
- A package's `public` additions are part of what it offers. One more of them can make a name unclear for somebody who opens two packages; they are told where, and either `using` is the answer.
- The npm command and the bundler plugin read packages too, from the same rules.

## Open

- Whether two packages may each say that a type of the library's is an interface of the library's. Today no package may, and the program may.
