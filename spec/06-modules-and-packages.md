# 6. Modules and packages

Status: v0 draft. Modules are decisions [0039](../docs/decisions/0039-modules-across-files.md) and [0040](../docs/decisions/0040-what-a-module-shows.md), built in Phase 4; until then a program is one file. Packaging decisions are in [decision 0008](../docs/decisions/0008-packages.md) and [0144](../docs/decisions/0144-phase-8-plan.md).

## Projects and namespaces

- **A project is a folder with a `cairn.toml`**, with its source under `src/` and its tests under `tests/`. A program's entry file is `src/main.crn`. Every other `.crn` file is a whole program on its own: one with no `cairn.toml` above it, or one in a project's folder but outside `src/` and `tests/`.
- **The nearest `cairn.toml` above a file is its project's**, looking no higher than a folder that holds a `.git` file or folder. A `cairn.toml` inside another project's folder starts a project of its own.
- **A folder is a namespace.** The package's root namespace is its name in `PascalCase` (`acme-support` is `AcmeSupport`), or what `namespace` in `cairn.toml` says. A folder under `src/` adds its name in `PascalCase`: with `namespace = "Acme"`, `src/orders/lookup.crn` is in `Acme.Orders`. A file's own name is part of no name. A folder and a declaration may not end up with the same full name, nor two folders with one namespace, and nothing is named after a root namespace the package can see (its own, `Std`, a dependency's). A constant, a function and a type of one namespace can't share a name.
- **A project that can't be read is an error** (C0315), at the place in its `cairn.toml` or its migration, and none of its files is checked until it can be ([decision 0124](../docs/decisions/0124-a-mistake-in-the-project-is-an-error.md)).
- **Files in one namespace see each other** with no import, whichever file a declaration is in.
- **`using` opens another namespace**, for the file it is written in. The path is always written in full, and a namespace doesn't see its parent's names without one:

  ```cairn
  using Std.Json;
  using Acme.Orders;
  ```

- **Any declaration of a project can be named in full** with no `using`: `Acme.Orders.Find("A-17")`. The standard library's namespaces are the exception: a file's `using` lines are what join their code to the program, so `Std.Json.Json.Write(x)` means what `Json.Write(x)` means in a file that opens `Std.Json`, and is an unknown name in one that doesn't, with the line to add as a certain fix ([decision 0081](../docs/decisions/0081-a-namespace-in-full-still-needs-its-using.md)). The first part of a dotted name is looked for as a bare name first, then as a root namespace; so a root namespace can't be named after a standard module or type (`Math`, `Console`, `Std`, `List`). A full name works in a pattern too: `Acme.Shapes.Kind.Round(r)`.
- **A bare name** is looked for in the file's own scopes, then its namespace, then the namespaces it opens, then the prelude (the built-in types, `Option` and `Result`, `Console`, `Math`, `Assert`). A name in the file's own namespace wins over one from a `using`. A name found in two opened namespaces is an error that lists both: the order of `using` lines never changes what a program means. The standard library's own code finds only its own names: a program may call a function `Duration`, and `Stopwatch` still makes the library's.
- **Only the entry file runs code.** It is the top of the program: it sees its namespace, and nothing sees it, neither its globals nor its functions. Every other file holds declarations and constants.
- **A constant** is a top-level `let` of one name outside the entry file, which the compiler works out. It is a number, a string or a `bool`, and its value is literals and other constants with operators, number conversions (`long(Max)`), `Math.PI` and `Math.E`, and strings with constants inside (`$"up to {MaxRetries}"`, with no format, and no `double` or `float` turned into text). Its type is written unless its value is a single literal (a number, a string, `true` or `false`), and always when it is `public`. Constants may refer to each other in any order and across files; one that depends on itself, or whose arithmetic doesn't fit or divides by zero, is an error when compiled. A `var`, a statement, or a `let` whose value has to run is an error in any file but the entry file:

  ```cairn
  let MaxRetries = 3;
  let Timeout: int = MaxRetries * 500;
  let Budget: long = long(Timeout) * 1000L;
  ```

- **A file under `tests/` is a guest** of the namespace its folder mirrors: a file in `tests/orders/` sees `Acme.Orders` as if it were in it, and nothing sees the guest's own declarations. One of them that shares a name with the namespace's is used, with a warning. It is run by `cairn test` only, and is never part of a build.

```text
src/main.crn            Acme            the entry file
src/money.crn           Acme
src/orders/lookup.crn   Acme.Orders
src/orders/total.crn    Acme.Orders     sees lookup.crn's declarations, and they see its
tests/orders/total.crn  Acme.Orders     a guest, for `cairn test` only
```

The namespaces under `Std` are named by the standard library's list ([decision 0041](../docs/decisions/0041-questions-and-promises.md)). A `using` of one that isn't there is an error, as it is for the project's own: C0240, or C0301 for one that is planned.

## `private`, `public` and `opaque`

**Three levels, one rule for every declaration**, top-level or a member:

| Written | Usable from |
|---|---|
| `private` | The file it is written in |
| nothing | Anywhere in the package |
| `public` | Other packages too |

- `public` means exported, and nothing else.
- What another package offers without `public` can't be used from this one (C0246).
- `private` is the file's own: two files may each have a `private` helper of the same name, and a file's own declaration wins over one its namespace offers, with a warning.
- A record's fields and an enum's cases are as visible as the type: they are the type, and take no modifier.
- A member is never more visible than its type.
- A signature names only types at least as visible as the declaration: in parameters and results, fields and cases, `where` bounds and implemented interfaces. What an interface asks for is as visible as the interface.
- To its host, a build exports the `public` functions of the package being built: one in the root namespace or the entry file under its own name, one deeper under its path below the root (`Orders.Find`). Generic functions and test files' functions aren't exported. Two that would have one name are an error.

**`opaque` is a wall inside a package.** Outside the file that declares it, what an opaque record, enum or class is made of doesn't exist: its fields, its cases and its constructor. Its methods and properties are members like any others, so a helper for the file alone is `private`.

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

Another file can name the type, pass it, store it, call its methods, compare it with `==`, print it, and use it as a key when its fields allow. It can't build one, read or write a field, name a case, match on its shape or copy it `with` changes. An `extend` block in another file is another file. So every way to make one is written in the one file, and a value that was checked when it was made stays checked.

An opaque type has no order and no schema from its fields; it sorts if it implements `Comparable` itself.

`opaque` guards how a value is made, not who may see it: it prints like any value. A value that must not be seen is a `Secret<T>`, which Phase 5 brings ([decision 0033](../docs/decisions/0033-roadmap-after-phase-3.md)).

## The interface

**A file's interface is what other files can use of it**: each declaration's full signature, with its `uses`; a record's fields, an enum's cases, a type's members; and, in the compiler's own copy, what each type is made of, which is what decides whether it can be a key, has an order or has a schema. No bodies; a parameter with a default value shows that it has one. A constant shows as its name and type, without its value. Printed, an opaque type shows as its name and its methods and properties, with nothing of what it is made of. Nothing `private` is printed. Nobody types an interface: the compiler makes it, and checks every other file against it.

```text
$ cairn check --emit interface src/orders

namespace Acme.Orders

/// Looks up an order by its id.
public async Result<Order, NotFound> Find(string id) uses Net;

public record Order(string Id, Money Total);

double Total(Order order);
```

The printed interface adds the first paragraph of each doc comment. `--public` keeps only what other packages see. `cairn mcp` has it as the `interface` tool, so a coding agent reads what a namespace offers in place of its files. A package from the registry is read in the folder it was fetched to: `cairn check --emit interface --public .cairn/packages/slugs@0.1.0`.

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
  evals/            # files of examples, for evals (chapter 5)
  recordings/       # what models answered, for tests and evals (chapter 5)
  db/               # migrations, for a project with a database (chapter 8)
```

```toml
[package]
name = "acme-support"
namespace = "Acme"        # the root namespace; without it, AcmeSupport
version = "0.3.0"
cairn = "0.2"             # the oldest Cairn it works with
description = "Answers support mail"      # these three are for a package that is published
license = "MIT"
repository = "https://github.com/acme/support"

[run]
grant = ["Net"]           # what `cairn run` grants the program (chapter 3)

[test]
grant = ["Net"]           # what `cairn test` grants a test that asks with `[Allow(...)]`

[modules]
"canvas-confetti" = { npm = "canvas-confetti", version = "1.9.3", integrity = "sha512-…" }   # an npm package, pinned
"shapes"          = "./js/shapes.mjs"    # a file in the project
```

- **Nothing in the file is ignored** ([decision 0106](../docs/decisions/0106-no-errors-means-it-builds.md)). A table or a key Cairn doesn't read is an error that names it, and so are a line that isn't `name = value` and a key or table that is there twice: a misspelt `grant` would grant nothing and say nothing. *(Not built, and refused by name until it is: `uses` under `[package]`, the capabilities a package's public API may use.)*
- **`version`** is the project's own, three numbers: `"1.2.3"` ([decision 0141](../docs/decisions/0141-what-0-2-breaks.md)). A log record carries it, and `cairn publish` holds a package's to what changed in it ([below](#publishing)).
- **`description`, `license` and `repository`** are what npm shows of a package ([below](#publishing)): a line of at most 300 characters, a licence by its [short name](https://spdx.org/licenses), and the address of its source.
- **`[database]`** names the project's one database ([chapter 8](08-databases.md)): `dialect = "sqlite"`, and `file`, a path inside the project's folder, with no backtick, `<`, `>`, `|` or invisible character in it, and `seconds`, how long one statement may run, from 1 to 3600, which is 10 if it isn't said ([decision 0123](../docs/decisions/0123-a-statement-can-be-stopped.md)). The SQL of a program is checked against the migrations in `db/`.
- **`[llm.<name>]`** says what a program means by a model's name ([chapter 5](05-ai.md#models-and-providers)): who is asked and which, the variable that holds its key, and what a run may spend on it.
- **`cairn`** is the oldest Cairn the project works with, two or three numbers (`"0.1"`, `"0.1.2"`) and never a range ([decision 0104](../docs/decisions/0104-what-v0-1-promises.md)). An older one refuses the project, saying so before it reads anything else in the file; a newer one goes on. A project without the line is refused by none, and is one for 0.1 to any Cairn that has to know ([decision 0108](../docs/decisions/0108-additions-belong-in-0-1-x.md)). A compiler built from source, which has no release's number, refuses nothing.
- **`[run.secrets]`** names each secret a run may use, by its environment variable, and where it may go: `STRIPE_KEY = "api.stripe.com"`, never its value ([decision 0100](../docs/decisions/0100-a-key-is-used-not-read.md)). Hosts are written as in a grant of `Net`, several with commas, and `in x-api-key` after them names a header other than `Authorization`. `WEBHOOK_KEY = "crypto:hmac"` is a key to use and send nowhere ([chapter 7](07-runtime.md#cryptography)). `--secret NAME=host` adds one, and wins over the manifest's of that name.
- **`[run]` and `[test]`** each hold a `grant` list, written on one line, of capabilities by name ([decision 0063](../docs/decisions/0063-what-a-run-is-granted.md)). `cairn run` and `cairn test` grant nothing else, except the four every test has; a `--grant` flag adds to the list. A name that isn't a capability is an error when the manifest is read.
- **`[modules]` lists the JavaScript modules the project's bindings may name** ([chapter 7](07-runtime.md#javascript-interop)), each with where it comes from: a file whose path starts with `./`, read from the project's folder and never from outside it, or an npm package, pinned by its exact version and the `integrity` hash `package-lock.json` records for it ([decision 0068](../docs/decisions/0068-lessons-from-javascript-and-python-security.md), item 10). An npm package named without a pin is an error when the manifest is read. npm installs it, and Cairn holds what npm installed to the pin: `cairn check`, `cairn run` and the bundler plugin refuse a project whose `package-lock.json` is missing or records another version or hash, whose `node_modules` holds another version, whose lock names a folder in any way npm doesn't write or names one twice (the later would be installed over the pinned one), where the package or anything it needs comes from anything but a registry's tarball over https (npm checks no hash for a git address, which may start `https://`, or a folder), has no entry Node would find it at, says it is another package, or runs a script when installed or is linked rather than installed, on disk or in the lock. The pin holds the package itself to its hash; what it needs is held by the lock, at the hashes the lock records, and `cairn check --emit reach` lists each with its version and hash, so the pull-request Action says when one is added, goes, or changes (`npm ci --ignore-scripts` installs what the lock says and runs nothing). `cairn run` hands a program the listed modules its `extern` declarations name, and no others, an npm package by its name from under the project's `node_modules`; an `extern` naming a module the list doesn't have is an error when the project is checked, with the line to add. A file on its own has no manifest: `cairn run --module shapes=./shapes.mjs app.crn` hands one over. Each module can do whatever the host can, whatever its bindings' `uses` say: `cairn why` says so of each binding, and `cairn check --emit reach` lists the modules, so a pull request's summary shows a new one. *(Built.)*

## Dependencies

**A package is source, compiled by the project that uses it.** Its line in `[dependencies]` names it and says where it is ([decision 0145](../docs/decisions/0145-two-packages-in-one-program.md)):

```toml
[dependencies]
slugs         = { path = "../slugs" }          # a folder, from this file's own
"@acme/urls"  = { path = "../urls" }
"@acme/pages" = { version = "1.2.0" }          # from npm's registry: this one, or a newer that fits
```

- The files under the package's `src/` are part of the program. Its `src/main.crn` and its `tests/` aren't.
- **Its root namespace is the one its name gives:** `Slugs`, and `Acme.Urls` for `@acme/urls`. A package whose `cairn.toml` says another `namespace` can't be used by others.
- **A file names what the packages in its own `cairn.toml` offer,** `Slugs.Find("a")` or `using Slugs;`, and not what those use in turn (C0240).
- Two packages with one name, packages that use each other in a circle, and a namespace that two have are refused when the project is read (C0315).
- An error in a package's file stops the build. Its warnings aren't shown. `cairn fix` and a rename never change its files, and `cairn fmt` only where its folder, or one that holds it, is named.

**Its line says what it may do, and without that it may do nothing** ([chapter 3](03-permissions.md#packages), [decision 0146](../docs/decisions/0146-what-a-package-may-do.md)):

```toml
stripe = { path = "../stripe", uses = ["Stripe.Read(api.stripe.com)", "Env(STRIPE_REGION)"] }
charts = { path = "../charts", uses = ["Dom"], modules = ["./js/draw.mjs", "d3"] }
```

- `uses` lists capabilities, each in quotes, as a grant writes them. What the package uses beyond them can't be used (C0329), and the run holds it to the hosts, settings, models and folders that are named.
- `modules` lists the JavaScript it may bind: a file as the package's `[modules]` has it, or an npm package. An npm package is listed in the program's own `[modules]` too (C0276), which pins it for everything in the program.
- A line is one line. A key that Cairn doesn't read is an error.
- What a package's own `cairn.toml` names, a module, a file or a capability, is letters, digits and the signs that such a name has, and at most 200 of them: it is shown to people and to their agents, and a sentence in its place is refused (C0315).
- A package that asks a model by name (`model: "fast"`) needs that name in the program's own `[llm.<name>]` (C0308). `cairn add` and `cairn publish` say which.

**What a package adds to a type that isn't its own is seen where a file opens its namespace:**

<!-- unchecked: a fragment: `slugs` is a package that the project has -->
```cairn
using Slugs;                          // `slugs` has: extend string { public string Slug() => ...; }

Console.Print("Hello, World".Slug());
```

- In the package itself, and in the program for what the program adds, it is seen in every file.
- A name after a dot is what the file's own package added, or else what the type has, or else what the file opened. So a package that gives a type of its own a member takes the place of what another added to it. Two that the file opened with the same name are an error where the name is used (C0239).
- A `public` addition can't have the name of a member that the library's type has, and no package adds a `ToString` or a `CompareTo` to a type of somebody else's (C0211). The program may, to a type of the library's that has none.
- **A type is made an interface's by the package that has the one or the other** (C0328). Through an interface or a `where T : IShow`, a call means what that block says, whatever the file has open.

**An enum of another package's is complete,** so a `match` on it names every case, unless it says that it may get another:

```cairn
[MayGrow]
public enum Refusal { NoMoney, Stolen(string Since) }
```

A `match` on this one in another package has a `_` too (C0209). In its own it needs none.

### Packages from the registry

A line with a `version` names a package in npm's registry ([decision 0147](../docs/decisions/0147-getting-a-package.md)):

| Command | Does |
|---|---|
| `cairn add <package>` | Writes its line, with the newest version that is a week old, and says what the package asks for |
| `cairn update [<package>]` | Moves to newer versions that fit, or to the one that is named |
| `cairn remove <package>` | Takes its line out |
| `cairn fetch` | Gets what `cairn.lock` names, and changes nothing else: after a clone, and in CI |

- **`version` is the oldest that will do:** three plain numbers. A newer one fits if its first number is the same, or before `1.0.0` its first two.
- **There is one version of a package in a program,** the highest that a line in it asks for. A newer one isn't taken because it is there. Lines that no version fits are refused, and the message names them.
- **A version younger than a week isn't taken,** also where another package needs it, nor one marked deprecated. Naming it (`slugs@1.3.0`) is a yes to that one, and `--wait <days>` sets another wait.
- **`cairn.lock` holds every package, direct or not,** to its version, the hash of its archive and a hash of its unpacked files, and has what its code asks for, each of a package's own capabilities with what it is a narrower one of. It is committed. The files are in `.cairn/packages`, which isn't. Every command that reads the project checks them against it, the hashes and what the code asks for (C0315).
- **`add` allows a package nothing by itself.** `--allow <capability>`, or a JavaScript file or package, puts that in its line.
- **A version that asks for more than the one before is refused,** unless its line covers that, `--allow` says it or the version is named: a capability it didn't use, one of its own or of another package's that stands for something else than it did, or new JavaScript. A line covers a package's own capability if it allows what that is a narrower one of: its name alone was a yes to what it stood for then.
- **That holds for each package with a line in the program's own `cairn.toml`,** also where another package is what brings the newer version. One that only another package names may ask for more than it did, since it gets no more than that one's line gives it: `add` and `update` say that it does.
- **Packages that can't be in one program aren't added:** two of one namespace, one with the program's own, or a circle. An `add` or `update` that is refused changes neither file and leaves nothing of what it got.
- **A Cairn package's `package.json` has `"engines": { "cairn": ">=0.2" }`,** with the oldest Cairn it works with. Its `cairn.toml` has the same name and version, and names no folder in `[dependencies]`. Any other npm package is refused, and belongs in `[modules]`.
- **Nothing in a package runs when it is fetched.** An archive that holds a link, a path that leads out, or two names that some disks take for one is refused, and nothing is changed.
- **A package's tests and evals are its own.** `cairn test` and `cairn eval` don't run them unless its folder is named, since they run with what its own `cairn.toml` allows.

## Publishing

`cairn publish` puts a project on npm's registry as a package ([decision 0148](../docs/decisions/0148-giving-a-package.md), and [step by step](../docs/packages.md)). It does nothing unless all of these hold:

- Its `cairn.toml` has a name that npm takes, a `version`, a `description` and a `license`, no `namespace` other than the one its name gives, and no dependency that is a folder.
- It builds as a package of somebody else's, and offers something `public`.
- None of its tests fails.
- **Its version says what changed** since the last one before it. What is compared is what other packages see: each `public` declaration with its parameters, its result and what it uses, each case and field, how a class is made, what is an interface's, whether values of a type can be compared with `==` and be keys, and what the package asks for as a whole. A type of another package counts with that package's name. A type parameter's name, the order of a `where` and `Option<int>` for `int?` don't.
- What builds as before and may still matter is said, and asks for no number: a constant or a parameter's default that is another, a name in JSON, the order of an enum's cases, a method with a body that an interface gained.

| Since the last version | From `1.0.0` | Before it |
|---|---|---|
| Something is gone or different, a complete enum has another case, an interface has another method without a body, a type can no longer be compared or be a key, or the package asks for a capability or brings JavaScript that it didn't | A new first number | A new second number |
| There is something more | A new second number | A new third number |
| What it offers is as it was | A new third number | A new third number |

**What goes out is a list, and nothing else does:** `cairn.toml`; a `README`, `LICENSE`, `NOTICE` or `CHANGELOG`; the `.crn` files under `src/` but `src/main.crn`; the JavaScript that `[modules]` names, with what it imports by a path or opens with `new URL("./a.json", import.meta.url)`; a `package.json` made for it; and its built form in `dist/`, the Wasm module, the loader and the types that `cairn build` writes, so that a TypeScript project can use it with `npm install` ([chapter 7](07-runtime.md#from-typescript)). `--dry-run` shows the list and leaves the files in `.cairn/publish`.

`cairn.toml` goes out whole, with the tables that are about programs in the same folder; it says so. A version before one that is out already gets npm's tag `older`, so that the later one stays what `npm install` takes.

It asks before it publishes, and `--yes` answers. npm does the publishing, with its own sign-in, and is given what follows `--`.
