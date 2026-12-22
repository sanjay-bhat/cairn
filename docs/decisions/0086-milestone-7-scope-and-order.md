# 0086: Milestone 7's scope and order, and two of decision 0049's open questions

- Status: accepted (v0); it settles two of [0049](0049-npm-and-typescript.md)'s open questions, and gathers into one milestone what decisions 0057, 0067, 0068, 0072, 0073, 0074 and 0075 had each put in milestone 7
- Date: 2026-12-15

## Context

Milestone 7's plan in `docs/phase-4.md` is decision 0049's: the compiler on npm and a `.crn` file imported into TypeScript. Seven later decisions put more into it: `cairn init --agent` (0057) and composing the agent guidelines packages carry (0067, item 9); npm modules in `[modules]` pinned by version and hash (0068, item 10); `cairn check --emit wire` (0072, item 9); `traceparent` on requests going out (0073); a ledger of what code rests on, and a `fill` tool (0074, J-3 and J-6); the crash trail (0075, item 4); and chapter 7's own list for the milestone, `Log.With`, request ids and trace context, the panic's record, `[log] release` and `--emit logs`. Two items were placed in "milestone 7 or later": `cairn dev` (0067, item 10) and the `fill` tool. None of the milestone was built when milestone 6 was merged.

## Options

**Scope.** All of it in one milestone, npm and TypeScript first. Or two milestones, npm and TypeScript first with a pull request of its own. Or npm and TypeScript only, with logs, tracing and agent tooling moved to Phase 5.

**The two left open.** `cairn dev`, the `fill` tool, both, or neither.

**After a panic** (0049's open question). An imported module stays finished, as every instance does. Or it makes itself a new instance for the next call.

**`long` as a `number`** (0049's open question). Never: always a `bigint`. Or when the build asks, refused at run time for a value a `number` can't hold exactly.

## Decision

Chosen by the maintainer, the first of each, and the `fill` tool:

- **One milestone, in three parts, in this order**, and one pull request at its end:
  1. **npm and TypeScript**, decision 0049 as written, with 0068's pinned npm modules;
  2. **logs and tracing**: `Log.With`, request ids and trace context with `traceparent` going out, the panic's record, `[log] release`, `--emit logs`, the crash trail and `--emit wire`;
  3. **agent tooling**: `cairn init --agent` composing the guidelines of the packages a project uses, the ledger of what code rests on, and the `fill` tool.
- **`cairn dev` goes to Phase 8.**
- **A module imported into TypeScript stays finished after a panic**: a later call throws, as for any instance (chapter 7). Code that must outlive a panic calls the loader's `instantiate()` and makes a new instance.
- **A `long` is always a `bigint`** in TypeScript. There is no option.

### The order of the first part

Each step is built and tested before the next, as milestone 6's cuts were:

1. **Checked exports.** The loader hands out a module's `public` functions wrapped: each value going out copied to a plain object by decision 0049's table, each coming in checked against its type as it is copied, with a `TypeError` naming the path. The descriptors are a binding's, the other way round. Once what comes in is checked, a `public` function may again take a host object, since its instance is checked as a binding's result is (decision 0085 had left such functions out of the exports).
2. **Types.** `cairn build` writes a `.d.ts` beside the module and the loader; `cairn types` writes `name.crn.d.ts` beside the source, and `cairn types --check` fails when one is out of date.
3. **The package.** `cairn-lang`: the compiler as the one WebAssembly file the playground runs, and the JavaScript that hands it the project's files, with `check`, `build`, `run`, `test`, `fmt` and `types`. The first experiment is whether the whole command-line tool, `lsp` and `mcp` with it, compiles to WebAssembly.
4. **The plugin** for Vite and Rollup, `cairn-lang/vite`, with grants and modules in its configuration; a file that uses what it doesn't grant fails the build, naming the chain of calls.
5. **npm modules in `[modules]`**, pinned by version and integrity hash and installed with scripts off (decision 0068, item 10).
6. **The starter** for an edge function and the worked example, `examples/15-shared-rules/` (numbers 13 and 14 are milestone 6's chat example).
7. **Measured**: the compiler from npm beside the native one, and what crossing into TypeScript costs, on the benchmarks page.
8. **Published** by the release workflow through npm's trusted publishing. The maintainer creates the package on npm and sets up its trusted publisher once; the first publication waits for the maintainer's word.

## Why

- **One milestone, npm first,** because the milestone's own test is the TypeScript one (a project imports a Cairn file and its types check), and logs and tracing then have a second host to be right on. Splitting would have added a merge between parts that share the loader.
- **The `fill` tool now** because it is small and is for the agents that write Cairn (decision 0016). `cairn dev` is a server that rebuilds itself, larger, and wants Phase 8's packages.
- **Finished after a panic** because a module that restarted itself would hide the panic and drop whatever it held, and every instance already behaves the other way.
- **Always a `bigint`** because a `long` can hold what a `number` can't, and a rule with an option is two rules.

## Consequences

- `docs/phase-4.md`'s row for milestone 7 lists the three parts in order.
- Decision 0049's open questions lose two; four stay (an option of an option, a class's methods called through its handle, other bundlers' plugins, how the starter is copied).
- Decision 0085's rule that a `public` function taking a host object isn't exported ends with step 1.
- The research rows that named "M7 or Phase 8" for `cairn dev` say Phase 8.

## Open

- Whether a function that waits, lent to an `async extern` (allowed by 0085, refused by name since), is built in this milestone or the next.

## As built

- **Step 1, checked exports**, built 15 December 2026. The loader hands the host the
  program's `public` functions as `instantiate().functions`, beside the raw `exports`, which
  stay the host's own (tests share `Bytes` and pass Wasm values through them). Each is an
  adapter the compiler writes, `cairn.export.<name>`, described in a `cairn.exports` section.
- **`Bytes` are copied each way**, chosen by the maintainer while it was built: the rule
  bindings have had since decision 0068, where 0049 had them shared. Sharing stays with the
  raw exports, `view` and `live`.
- **A function whose types can't cross isn't offered**, rather than being an error as 0049
  wrote: in a project every `public` function is exported, and a higher-order one is
  ordinary there. Cairn code still calls it.
- **Handles were built with it**: an `opaque` type, a class and an interface's value cross
  as the object itself, which the loader remembers and takes back only as the type it went
  out as. Building them found that an opaque record's fields had been copied out to
  JavaScript by any binding since milestone 6.
- **Step 2, types**, built 15 December 2026, from the same description the loader checks
  values against (`crates/cairn/src/dts.rs`), so the two can't disagree. The loader's types
  are `name.d.mts`, the name TypeScript looks for beside `name.mjs`. A type is named by its
  own name, with a number after it where two would clash, rather than under its namespace
  (`Orders.Order`) as 0049 wrote: TypeScript namespaces are a second way to write modules
  that most projects turn off. A handle is a branded type, which TypeScript code can't make
  or read. `tests/types/` holds the declarations and TypeScript files that use them, checked
  with `tsc` in strict mode where one is installed. TypeScript 7.0.2 is pinned in
  `tests/hosts` (the maintainer's word, 15 December 2026), and CI's hosts job runs the
  check with it.
- **Step 3, the package, first part**, built 15 December 2026. The experiment: the whole
  command-line tool compiles to WebAssembly, to a module of 38 KB that does nothing, since
  every file read, process and terminal call it makes (about two hundred) fails there; so
  `lsp` and `mcp` aren't in the package, as 0049 allowed. The package carries the compiler
  the playground runs, given a request for a file or a project whose files its JavaScript
  read, and a `cairn` command with `check`, `build`, `run`, `fmt` and `types`. To do that
  with no file access of its own, the manifest's reading and the project's layout moved into
  the compiler as pure functions, which the native command calls too. `scripts/test-npm.mjs`
  holds it to the native command: every corpus program's report word for word (but one,
  nested past the browser's stack, which stops at another column), every build byte for
  byte, every run, and a project. `--release` is still the native command's.
- **Step 3, second part: `cairn test`**, built the same day. The test command's work that
  needs no files and no processes moved into the compiler (`testing.rs`): the runner a
  module of tests runs under, reading back what it wrote, the steps a run takes over files
  and projects, and the report. The native command reads the files and starts Node around
  it, and so does the package's JavaScript, which runs each module of tests in a folder of
  its own as the native command does. The compiler built for the browser can't start a
  process, so it gives back the next module to run and is asked again with what the run
  wrote; it keeps what the steps before found between the two calls, so each file or
  project is built twice at most. `scripts/test-npm.mjs` holds the report to the native
  one, but for the times, on every file and project of the corpus with tests, the
  examples, a failing test, one that never ends, a missing file and every option.
- **Step 4, the plugin**, built 15 December 2026: `cairn-lang/vite`, one plugin for Vite and
  Rollup. Sanjay chose that only the configuration's `grant` counts, not a project's `[run]`
  table, so what a bundle may do is read in one place. Importing a `.crn` file builds its
  program with the package's compiler and gives its `public` functions as the module's
  exports, after `await instantiate()` with the configuration's grants and modules. A
  build that doesn't grant what the program uses fails with every declaration of each
  capability and the chains of calls to it, read by the code `cairn why` uses, which moved
  into the compiler (`reach.rs`) for it. A project's module is imported from where its
  `cairn.toml` says, anything else by name for the bundler to resolve. The module's bytes
  are a file of the output in a build for a page, handed out from memory by Vite's dev
  server, and written into the code for anything run on a server, since a server build
  emits no files. Two things only a bundle shows: the loader took the bundle for the script
  Node ran and ran the program a second time, so the plugin's loader never runs itself;
  and Vite takes `new URL("...", import.meta.url)` with a string in it for a file of the
  project. Vite 8.4.4 and Rollup 4.71.1 are pinned in `tests/hosts` (Sanjay's yes), and
  `scripts/test-plugin.mjs` builds the fixtures in `tests/plugin` with Rollup (and its
  watch), Vite for a server and for a page, and Vite's dev server, loaded in Node and in
  Chromium. Not done: a file added to a project while a build watches it isn't seen until
  something it already watches changes.
- **Step 5, pinned npm modules**, built 15 December 2026. Sanjay chose the inline table,
  `{ npm = "...", version = "...", integrity = "sha512-..." }`, and that npm installs while
  Cairn verifies: the native command has no HTTPS of its own, so it can't fetch, and npm's
  lock already records the hash it checks a tarball against. One pure check in the compiler
  (`manifest::check_pins`) holds `package-lock.json`'s version and integrity and
  `node_modules`' version to each pin, and refuses a package, or anything it needs (found as
  Node finds it), that has an install script or is linked; the native `check` and `run`, the
  npm ones and the plugin call it, and the editor tools don't, so a project not yet installed
  can still be edited. `cairn run` writes the build under the project's
  `node_modules/.cairn` and hands the package over by its name, so Node resolves it as npm
  installed it, and removes the folder after. The plugin asks the bundler to resolve the
  package and, where nothing does (Rollup alone), takes the package's own entry from under
  the project. `cairn why` says a binding's module can do whatever the host can, and
  `--emit reach` lists the modules, which the pull-request summary shows when one is new or
  changes version. Not done: the registry checks, age and provenance with `cairn add`; and
  `cairn test` hands a test no modules at all, which chapter 6 said it did.
- **Step 6, the starter and the worked example**, built 15 December 2026. Sanjay chose
  `cairn new edge <folder>`, in the native command and the npm one, which answers 0049's
  open question of how the starter is copied; `wrangler.toml` as its host configuration,
  checked in CI under the pinned `workerd`; and, in the example, JavaScript importing the
  rules on both sides. The starter is `templates/edge/`, a working project named
  `edge-starter` whose name `cairn new` replaces with the folder's; the compiler embeds its
  files (`starter.rs`), so both commands write the same ones. Its handler is in a file of
  its own, since the entry file's declarations are its alone and a test couldn't call
  them. `examples/15-shared-rules/` prices an order from its own catalogue, so the server
  never takes a price from the browser, and its server refuses an order of the wrong shape
  with the path the function names. `scripts/test-starters.mjs` makes the starter both
  ways, runs its tests, serves it under `workerd` as its `wrangler.toml` says, and builds
  the example's form from its own Vite configuration and uses it in Chromium.
- **Step 7, the measurements**, built 15 December 2026, on the benchmarks page and run by
  every build of the site. Milestone 6 hadn't built the `extern` half of decision 0065's
  crossing benchmark, so this step times both directions. On the maintainer's laptop (an
  Intel i9-9980HK, Node 24): the npm compiler checks `examples/12-shop` in 111 ms against
  the native 7 ms, and the 5,800 lines of `apps/films` in 232 ms against 53 ms; Node and
  the compiler take 73 ms to start, and once loaded a check of the films takes 104 ms. A
  call carrying nothing crosses in 35 to 49 ns. **A call carrying a record of three fields
  costs about 2.5 µs either way, about 500 times the same call within TypeScript**, and a
  list of a thousand records 0.37 ms into Cairn and 2.6 ms out through an `extern`. A
  profile of the record's call puts about 70% of it in two of the loader's helpers,
  `js_push` and `own`, which write each item and each field with `Object.defineProperty`
  and a new descriptor, as decision 0068 has them do so that a setter planted on a
  prototype never sees a value. The cost is in how the values are written, not in copying
  them, and is the next thing to make cheaper without giving up that rule.
- **The crossing made cheaper**, the same day, keeping decision 0068's rule. A value going
  out is built in two layers, the module's plain arrays and then the objects JavaScript
  sees, and both defined every item and field. The module now makes each array at its
  length (`js_array_of`, the loader's `blank`) and fills it by index (`js_set`), which
  never asks a prototype anything. A fresh object or array the loader hands out is written
  through `putOwn`: by assignment, the engine's fast path, only when nothing on its chain
  has the name, which `Object.prototype` (whose own prototype can't be changed) and a check
  of `Array.prototype`'s make certain; by definition otherwise. A call carrying a record of
  three fields went from 2.5 µs to 0.83 µs either way, and a thousand records out through
  an `extern` from 2.6 ms to 0.53 ms. A test plants setters named as a record's fields on
  `Object.prototype`, on `Array.prototype`'s items, and a trap above `Array.prototype`, and
  every value still arrives with no setter called. Reading a value in is now the larger
  cost (0.38 ms for a thousand records): `fromShape` works out each value's kind with a
  chain of checks, which a reader made once per type could skip.
- **Research N's fixes before the first publication**, built the same day: Sanjay chose to
  do them before step 8. `build-npm.mjs` passes the package's version to the compiler (it
  said 0.0.0, and `cairn new` pinned `"*"`), and it and the site's build remap the paths of
  the machine that built the compiler (27 of the builder's home folder were in it) and
  refuse one that still holds any; the licences and the crates inside the compiler, read
  from `cargo tree`, go in the package. On Windows, six path checks that compared against
  `/` go through one `within`; text files check out with LF everywhere; and CI gains a
  Windows job for the package. `cairn-lang/vite` and `cairn-lang/compiler` have types
  (`types` first in `exports`), checked with the pinned `tsc` in strict mode, and the
  compiler's `request` and `test`, the command's own protocol, are left untyped and called
  unstable. `loadCompiler()` reads its own file in Node. The plugin builds a project once,
  as one module every file of it gives, where two imports had made two instances. A
  compiler panic keeps its message through a hook; the command checks for Node 22 and
  WebAssembly GC first, says it is the npm build in `--version`, and works under Node's
  permission model (it stopped where its search for `cairn.toml` reached a folder it may
  not read); the edge starter carries `.npmrc` with `ignore-scripts=true`; and a project with
  another lock above it is told so. Left for step 8: publishing locked to `main` through
  a GitHub environment and staged publishing (research N, item 1), the pinned toolchain
  and the compiler's hash in `SHA256SUMS`. Left after it: the overlay's errors, watching
  new files, hook filters (item 7), and items 11 to 15.
- **Step 8 changed**, 16 December 2026: Sanjay chose not to publish on npm's registry until
  Phase 8, since a published version can't really be taken back and a publishing pipeline
  is one more thing an attacker aims at, for little gain while Cairn changes this much. The
  package is instead a file of each GitHub release (`cairn-lang-<version>.tgz`, built by the
  release workflow's `npm` job, in `SHA256SUMS` and the signed statement of where it was
  built), which npm installs from its address and holds to its checksum in the lock;
  `cairn new edge` pins that address. The name is held on the registry by a placeholder
  Sanjay publishes by hand (`npm/reserve/`: a README and nothing else). The trusted
  publisher and the locked environment (research N, item 1) come at Phase 8, just before the
  first publication, since npm drops a trusted-publisher setup that publishes nothing for
  two days. Added the same day, at their word: `cairn audit` in the npm command, which asks
  npm's registry about every package the pins bring (the advisories against each version,
  failing on a high or critical one) and refuses a pinned version younger than a wait, seven
  days unless `--wait` says otherwise, since most poisoned versions are found and pulled
  within days; it notes a pin without provenance. It is the one command that goes online,
  and only when run; the native `cairn audit` says it reaches no network and points to it.
  And an `audit` workflow runs `npm audit` on every lock file in the repository daily.

## After the review

Milestone 7's independent review (18 December 2026) reproduced seventeen faults in the npm part. What changed, each held by a test:

- **A lock can't sidestep a pin** (decision 0068, item 10). `package-lock.json` is refused when it names a folder in a way npm doesn't write (`node_modules/./x`, which npm installs over `node_modules/x`), or twice but for case; when a pinned package or anything it needs comes from git, a folder or plain http, where npm checks no hash; and when anything a pinned package needs is linked. `cairn audit` asks about an aliased package by what it is.
- **The copy that is bundled is the copy that was checked.** The plugin refuses to bundle a pinned package from any copy but the project's own (in a repository of several packages, Vite resolved it from its root). A module's file that is a link out of the project is refused by the npm command and the plugin, as the native command refused it.
- **`[package] name` is a file's name,** never a path: a build wrote where it pointed.
- **A type that can't cross leaves nothing behind.** A record that couldn't cross left an empty place in the module's table of types, which a second `public` function wrote out: the program stopped at its start or didn't build. An enum whose case has a field named `kind` doesn't cross. A function named as JavaScript keeps a word is exported under its name all the same.
- **The npm command reads its arguments as the native one does:** every path is checked, an option it doesn't have is an error, a file that isn't there is refused, a file is part of a project only under its `src` or `tests` and `check` reports on what was named, a build's errors are shown in their own files, and a stop sent to `cairn run` is handed on to the program.
- **`cairn audit` fails on a severity it doesn't know,** refuses an empty `--wait`, and passes by a package it didn't ask about.

Left, and said so: the npm command still words a project's build failure and a declaration file's first line a little differently from the native one, exits 2 where the native one exits 1 for a command it doesn't know, doesn't check a capability's name given to `--grant`, and doesn't format a folder.

## After the second review

Two more reviewers checked those fixes (18 December 2026) and found that several closed the case reported and not the ones beside it, and that two made something worse. The pin check now reads a lock as an allowlist, not as a list of what to refuse:

- **A lock key** is taken only as npm writes one: parts of the characters an npm name can have, `..` only as its first parts (npm writes `../shared` for a folder beside the project, which the first fixes refused). So no case folding, Unicode (`ſ` named the pinned folder on this Mac's disk) or Windows short name can make two keys one folder.
- **An address** is taken only in a registry tarball's shape, over https, on no host npm takes for a git repository: `https://github.com/owner/repo.git#commit` starts `https://` and is fetched as git, with the lock's hash thrown away.
- **What is checked** is the tree Node finds from the pinned package and every entry under the pinned package's own folder, listed or not; a dependency with no entry, which Node would look for above the project, is refused; a pinned package whose folder is a link on disk is refused; and the pin's entry may not say it is another package (the first fixes had `cairn audit` ask about whatever it said).

**What a pin holds, said plainly.** `cairn.toml` holds the pinned package itself to its hash. What it needs is held by the lock: each from a registry over https, with no script and no link, at the hash the lock records. Someone who rewrites the lock can still swap a dependency for another registry package with its own hash. The maintainer chose (18 December 2026) to make that visible rather than pin the whole tree: `--emit reach` lists every package each pin brings with its version and hash, and the pull-request Action says when one is added, goes, changes version, or changes hash at the same version. "Or anything it needs", above, means the rules, not a pin.

Also: the plugin compares paths with the system's own real path, which makes Windows short names long (CI's Windows job found the plugin refusing its own project); `cairn run` from npm hands on signals only where there are any, not on Windows; `check` takes several files of one project; a folder that is no project is said so; `cairn audit` fails on an answer it can't read; the example server answers a request whose body was cut short. Left, and said so: a `resolve.alias` in a Vite configuration can still point a pinned name at another copy (the build's own configuration is trusted); `check` doesn't take files of a project and loose files together.
