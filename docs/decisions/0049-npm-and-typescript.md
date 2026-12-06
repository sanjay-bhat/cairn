# 0049: The compiler on npm as WebAssembly; a `.crn` file imported into TypeScript, its values copied to plain objects

- Status: accepted (v0)
- Date: 2026-12-05

## Context

Milestone 7 puts Cairn where TypeScript developers already are: `npx cairn-lang check`, and a `.crn` file imported into a TypeScript project with its types. Decision 0008 planned `cairn publish --npm` for libraries (Phase 8); this is the step before it, for a project that has both languages in it.

Two things had to be chosen, and the rest follows from them:

- **What the npm package carries.** The compiler is written in Rust. It already builds to WebAssembly for the playground, about 360 KB compressed against a budget of 3 MB (decision 0007).
- **What a Cairn value is, seen from TypeScript.** A record is a WebAssembly GC object, which JavaScript can hold and can't read.

Checked on 5 December 2026: npm's trusted publishing lets a release workflow publish with no stored token, and attaches a statement of where the package was built. Tools that ship a native binary for each platform do it with one optional package per platform, chosen at install; esbuild's own notes say its WebAssembly build is much slower than its native one, for a far larger compiler than this.

## Options

**The package.** The compiler as WebAssembly: one file for every platform, nothing run at install. Or a native binary for each platform: fastest, and several packages to build, sign and keep in step. Or WebAssembly now and native binaries later if they are needed.

**Values.** Copied to plain objects on the way out and checked on the way in. Or handles with getters, which copy nothing and make every field access a call into WebAssembly, and can't be logged or serialised. Or plain data copied and classes as handles.

## Decision

Chosen by the maintainer: **the compiler as WebAssembly, and values copied to plain objects.**

### The package

- **`cairn-lang` on npm**, with a `cairn` command: `npx cairn-lang check`.
- **It carries the compiler as one WebAssembly file and the JavaScript that runs it.** No dependencies, no install script, nothing downloaded or run when it is installed (decision 0045's rule for packages, kept by Cairn's own).
- **The compiler has no file access of its own.** It is WebAssembly with no imports for files: the JavaScript around it reads the project's folder and hands it text. That wrapper is ordinary JavaScript with the rights of whoever runs it, and it is the part to audit; it is small, and reads nothing outside the project. `run` and `test` then run the program, under the same grants as the native `cairn run` and `cairn test`.
- **It is the same build the playground runs**, so one artifact is tested in two places. Its version is the release's.
- **Commands**: `check`, `build`, `run`, `test`, `fmt` and `types` (below). `lsp` and `mcp` come with it if the whole command-line tool compiles to WebAssembly, which is milestone 7's first experiment; if it doesn't, the package says where to get them.
- **A release build** is optimised with Binaryen (decision 0011) when the project has it installed, and says so when it hasn't. The package doesn't depend on it.
- **How fast it is, is measured** in milestone 7 beside the native compiler and put on the benchmarks page. Native binaries are added, in a new record, only if that number says they are needed.
- **Published by the release workflow through npm's trusted publishing**, with the statement of where it was built. No npm token is stored in the repository or its secrets. The maintainer creates the package and sets that up once.

### Importing a `.crn` file

```ts
import { Price, type Order } from "./pricing.crn";

const total = Price({ Items: items, Coupon: undefined });
```

- **`cairn build` writes the types too**: beside the module and the loader, a `.d.ts` for the `public` functions the host sees (decision 0039) and every type they mention. A project without a bundler imports the built `.mjs`.
- **`cairn types`** writes `pricing.crn.d.ts` beside the source, so `tsc` and an editor check the import with nothing running. `cairn types --check` fails when one is out of date, for CI.
- **A plugin for Vite and Rollup, in the same package** (`cairn-lang/vite`), builds the project a `.crn` file belongs to when it is imported, and builds it again when a file changes.
- **The module is ready when the import finishes**, the entry file's statements included. (A program that serves is started, not imported: decision 0046.) A Cairn function that isn't `async` is an ordinary synchronous function in TypeScript. This rests on `await` at the top of an ES module (ES2022): a project that loads modules with `require`, or builds for an older target, calls the loader's `instantiate()` itself and awaits it.
- **Capabilities and modules are granted in the build's configuration**, by name: `cairn({ grant: ["Net"], modules: ["canvas-confetti"] })`. A file that uses a capability the configuration doesn't grant **fails the build**, naming the function and the chain of calls. So does an `extern` that names a module the configuration doesn't list (decision 0048): the plugin never resolves one because it happens to be installed, and a runtime's own modules (`node:fs`) are listed like any other.
- **Names are as written in Cairn**: `Price`, `Items`. One name for one thing in both languages, which a search finds on both sides. A function below the root namespace is on an object named for its namespace, `Orders.Find`, as the module exports it (decision 0039), and a type is named the same way, `Orders.Order`, so two namespaces' types of one name stay apart.

### What a value becomes

| Cairn | TypeScript |
|---|---|
| `int`, `byte`, `float`, `double` | `number` |
| `long` | `bigint` |
| `bool`, `string` | `boolean`, `string` |
| `T?` | Going out, `T \| undefined`; on a record, a property that may be left out. Coming in, `undefined`, `null` and a missing property are all `None` |
| `List<T>`, a tuple | `T[]`, `[A, B]` |
| `Map<K, V>`, `Set<T>`, where the key is a string, a whole number, a bool or an enum with no data | `Map<K, V>`, `Set<T>`, in the order of the Cairn value |
| `Map<K, V>`, `Set<T>` with any other key | `[K, V][]`, `T[]`: JavaScript's `Map` finds an object only by identity, so a copied key could never be looked up. Coming in, a key given twice is refused |
| `record` | An object with the record's fields |
| `enum`, none of whose cases has data | A union of its cases' names as strings |
| `enum`, any of whose cases has data | A union of objects, each with `kind: "Case"` and the case's fields (chapter 5's tag); a case with no data is `{ kind: "Case" }` |
| `Result<T, E>` | `{ ok: true, value: T } \| { ok: false, error: E }`: not the `kind` tag, on purpose, since `if (r.ok)` is how TypeScript narrows one |
| `Bytes`, `Buffer<T>` | Going out, a typed array on the module's memory, **shared and not copied** (decisions 0022 and 0023). Coming in, a typed array's contents are copied into the module's memory |
| An `opaque` type, a `class`, a value of an interface's type | A handle: a value TypeScript can hold and hand back, and can't read or make |
| `Task<T>`, `Stream<T>` | `Promise<T>`, `AsyncIterable<T>`, in a result only |
| `void` | `void` |
| `JsValue`, an `extern class` | The JavaScript value itself, typed `unknown` |
| A function type | Not in an exported signature (below). In an `extern`, a JavaScript function, under decision 0048's rules |

- **Going out, a value is copied** into fresh objects. Changing one in TypeScript changes nothing in Cairn. `Bytes` and `Buffer` are the exception, and the point of them: both sides see the same memory, a write on one side is seen on the other, and a view is good only until Cairn code runs again unless it is taken through the loader's `live` (decision 0023).
- **Coming in, a value is checked against its type as it is copied**, before any Cairn code runs: a missing field, a number that isn't a whole `int`, a `number` where a `long` wants a `bigint`, a `kind` no case has. A wrong value throws a `TypeError` that names the path (`order.Items[2].Price`). TypeScript's types vanish when it runs, and a JavaScript caller has none; Cairn code never sees a value that isn't its type.
- **An `opaque` type is a handle and never copied**, so the only way to make one is still the function its file offers (decision 0040).
- **A function type anywhere in an exported signature's types is a compile error in v0.1**, and so is a `Task` or a `Stream` in a parameter. A callback from JavaScript is code the compiler can't see, which is what `extern` is for. Generic functions aren't exported (decision 0039).
- **A `None` going out is a property left out**, not one set to `undefined`.
- **A case's field named `kind`** would collide with the tag, and is a compile error on an exported enum.
- **A panic in an exported function** is thrown as an `Error` with the Cairn stack, file and line on each frame. The instance is then finished (decision 0047): a later call into it throws. An ES import can't be loaded twice, so a module imported that way stays finished until the page or the process starts again; code that has to outlive a panic calls the loader's `instantiate()` and makes a new instance.
- **The same mapping, the other way, is what an `extern` uses** (decision 0048).

### What milestone 7 ships with it

- **A starter for an edge function**: a `cairn.toml`, one handler given to `Http.Serve` (decision 0046), its test, and the host's configuration. The loader takes a module the host has already compiled as well as bytes, for hosts that don't compile at run time.
- **One worked example, `examples/13-shared-rules/`**: the rules of an order (what is valid, what it costs) written once in Cairn, imported by a form in the browser and by the handler on the server.

## Why

- **One file for every platform** is the supply chain with the fewest parts: nothing chosen at install, nothing run at install, one thing to sign. The compiler is small enough that the usual cost of WebAssembly, speed, may not matter, and the measurement decides.
- **No file access of its own** makes the compiler from npm safer to run on a stranger's project than a native binary is.
- **Plain objects** are what TypeScript code expects: they print, compare and pass to any library. (Not every row goes through `JSON.stringify` as it is: a `bigint`, a `Map`, a `Set` and a typed array need the usual care there, as they do in any TypeScript.) Handles with getters would make Cairn types foreign objects everywhere they travel. The copy costs time in proportion to the value's size, and `Bytes` and `Buffer`, the types made to be large, cross without one.
- **Checking what comes in** is the same promise a schema makes for a model's reply (chapter 5): the boundary is where a wrong value is cheapest to refuse.
- **Refusing at build time** a capability nobody granted is chapter 3's rule moved as early as it can go.
- **Names as written** because every renaming rule is one more thing to learn and one more place for two tools to disagree.

## Consequences

- TypeScript sees `PascalCase` properties and functions. A linter set to camelCase will say so.
- The copy is real work for large lists of records passed on every call. A hot path keeps its data on one side, or in a `Buffer`.
- `cairn build` gains an output, and the interface printer (decision 0040) a second language to print.
- The package can't run a release build's optimiser on its own. A project that wants small output installs Binaryen or the native compiler.
- Decision 0008's `cairn publish --npm` uses the same loader and the same `.d.ts`.
- Bundlers other than Vite and Rollup import the built files until someone writes their plugin.
- Phase 8's publishing of `cairn-lang` on npm, for v0.1, starts here with pre-releases.

## Open

- An option inside an option (`T??`), which `undefined` can't show twice.
- A name for a field other than its own (`[Name("full_name")]`), with JSON's, in Phase 6.
- Methods of a `class` called from TypeScript through its handle.
- Whether an imported module should make itself a new instance after a panic, where its entry file doesn't wait.
- Whether `long` should be allowed to cross as a `number` when asked.
- Plugins for esbuild, webpack and Bun.
- How the starter is copied (`npx cairn-lang new`), and what else `new` makes.
