# 6. Modules and packages

Status: v0 draft. Modules are decisions [0039](../docs/decisions/0039-modules-across-files.md) and [0040](../docs/decisions/0040-what-a-module-shows.md), built in Phase 4; until then a program is one file. Packaging decisions are in [decision 0008](../docs/decisions/0008-packages.md).

## Projects and namespaces

- **A project is a folder with a `cairn.toml`**, with its source under `src/`. A program's entry file is `src/main.crn`. A `.crn` file with no `cairn.toml` above it is a whole program on its own.
- **A folder is a namespace.** The package's root namespace is its name in `PascalCase` (`acme-support` is `AcmeSupport`), or what `namespace` in `cairn.toml` says. A folder under `src/` adds its name in `PascalCase`: with `namespace = "Acme"`, `src/orders/lookup.crn` is in `Acme.Orders`. A file's own name is part of no name.
- **Files in one namespace see each other** with no import, whichever file a declaration is in.
- **`using` opens another namespace**, for the file it is written in. The path is always written in full, and a namespace doesn't see its parent's names without one:

  ```cairn
  using Std.Json;
  using Acme.Orders;
  ```

- **Any declaration can be named in full** with no `using`: `Acme.Orders.Find("A-17")`.
- **A bare name** is looked for in the file's own scopes, then its namespace, then the namespaces it opens, then the prelude (the built-in types, `Option` and `Result`, `Console`, `Math`, `Assert`). A name in the file's own namespace wins over one from a `using`. A name found in two opened namespaces is an error that lists both: the order of `using` lines never changes what a program means.
- **Only the entry file runs code.** Every other file holds declarations and constants: a top-level `let` whose value is a literal, or operators on literals and other constants. So no file's code runs before another's.
- **`tests/` mirrors `src/`**: a file in `tests/orders/` is in `Acme.Orders` for `cairn test`, and is never part of a build.

```text
src/main.crn            Acme            the entry file
src/money.crn           Acme
src/orders/lookup.crn   Acme.Orders
src/orders/total.crn    Acme.Orders     sees lookup.crn's declarations, and they see its
tests/orders/total.crn  Acme.Orders     for `cairn test` only
```

## `public` and `opaque`

**`public` means exported, and nothing else.** A declaration with no modifier, top-level or a member, is usable anywhere in its package. One marked `public` is usable from other packages too, and is what a build exports to its host. A `public` declaration's signature mentions only `public` types.

**`opaque` is a wall inside a package.** Outside the file that declares it, an opaque record, enum or class is its name and its `public` members, and nothing else:

```cairn
// src/email.crn
public opaque record Email(string Value) {
    public static Email? Parse(string text) =>
        text.Contains("@") ? Some(Email(text.Trim().ToLower())) : None;

    public string Text => Value;
}

// any other file
let email = Email.Parse(input)?;    // the only way to get one
Email("x");                         // error: Email is opaque
email.Value;                        // error: use email.Text
```

Another file can name the type, pass it, store it, compare it with `==`, use it as a key and print it. It can't build one, read a field, name a case, match on its shape or copy it `with` changes. A value that was checked when it was made stays checked, and the file to read to be sure of that is one file.

`opaque` guards how a value is made, not who may see it: it prints like any value. A value that must not be seen is a `Secret<T>`, which Phase 5 brings ([decision 0033](../docs/decisions/0033-roadmap-after-phase-3.md)).

## The interface

**A file's interface is what other files can use of it**: each declaration's full signature, with its `uses`, a record's fields, an enum's cases, a type's members and the first paragraph of each doc comment. No bodies. An opaque type shows as its name and its `public` members. Nobody types an interface: the compiler makes it, and checks every other file against it.

```text
$ cairn check --emit interface src/orders

namespace Acme.Orders

/// Looks up an order by its id.
public async Result<Order, NotFound> Find(string id) uses Net;

public record Order(string Id, Money Total);

double Total(Order order);
```

`--public` keeps only what other packages see. `cairn mcp` has it as the `interface` tool, so a coding agent reads what a namespace offers in place of its files. A published package carries its public interface as a file, whose diff is the change to its API (Phase 8).

## A package

```text
acme-support/
  cairn.toml        # manifest
  cairn.lock        # written by the tool
  src/
    main.crn      # entry point, for programs
    orders/
      lookup.crn
  tests/
  evals/
  cassettes/
```

```toml
[package]
name = "acme-support"
namespace = "Acme"        # the root namespace; without it, AcmeSupport
version = "0.3.0"
uses = ["Net", "Llm"]     # capabilities the public API may use

[dependencies]
retry = "github.com/acme/cairn-retry@v1.2.0"

[llm]
default = "anthropic/claude-sonnet-5-5"
```

## Dependencies

- `cairn add github.com/acme/cairn-retry@v1.2` fetches the tagged commit and adds it to the manifest.
- `cairn.lock` pins every dependency, direct or not, to a commit hash and records its capabilities.
- `cairn update` moves to newer compatible tags. If a dependency now declares a capability it didn't before, the update stops and shows the change; `cairn update --approve retry` accepts it.
- Packages are compiled from source by the consuming project. Two versions of the same package in one program are not allowed in v0; the resolver picks one compatible version or reports the conflict.

## Publishing

- `cairn publish` checks that the package builds, its tests pass and its declared capabilities match its code, then creates a git tag.
- `cairn publish --npm` also builds an npm package: the compiled Wasm module, JS glue code and `.d.ts` types for the public API.
