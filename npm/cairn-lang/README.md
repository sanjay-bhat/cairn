# cairn-lang

Safely run code an AI wrote, with only the permissions you grant.

[Cairn](https://cairnlang.ing) is a small language for that. A program says what it reaches
(`uses Net`), and your host decides: which hosts it may call, which keys it may send without
being able to read them, which of your tools it may use, and for how many steps. Anything you
didn't grant stops it before it runs. The
[quick start](https://cairnlang.ing/quick-start/) goes from an empty folder to a model's program
running under a grant and a budget, and
[your own program](https://cairnlang.ing/your-own-program/) calls a service with a key the program can't
read. New to the language? [One page](https://cairnlang.ing/language/) covers it for people who know
TypeScript or C#.

This package is the whole compiler as WebAssembly: check, build, run, format and type Cairn
programs with Node 22 or later. It is young, and
[what v0.2 promises](https://cairnlang.ing/promises/) says what holds in every `0.2.x`.

```sh
npx --no-install cairn check src/main.crn
npx --no-install cairn build pricing.crn     # pricing.wasm, pricing.mjs and pricing.d.mts
npx --no-install cairn run --grant "Net(api.example.com)" app.crn
npx --no-install cairn types pricing.crn     # pricing.crn.d.ts, for a bundler's import
npx --no-install cairn test                  # every test of the project, each on a fresh instance
npx --no-install cairn eval                  # what each prompt scores over its examples, on recorded answers
npx --no-install cairn new edge my-worker    # a Cairn program on a Cloudflare Worker, ready to deploy
```

Those run in a project that has this package. **Install it first**, and keep the `--no-install`: npm
has another package called `cairn`, someone else's, which `npx cairn` alone would offer in its place.

```sh
npm install --save-dev --ignore-scripts cairn-lang
```

Each version here is the same file as `cairn-lang-<version>.tgz` in Cairn's
[GitHub release](https://github.com/sanjay-bhat/cairn/releases) of that number, which lists its
checksum. It is built and signed on GitHub from the public source: `npm audit signatures` checks that
for what you installed. A person approves each version before it is public, so npm can be a release or
two behind. The versions numbered 0.0.0 only held the name.
[How to rebuild one and compare](https://github.com/sanjay-bhat/cairn/blob/main/npm/PUBLISHING.md#checking-that-a-package-is-what-the-source-makes).

- **No dependencies, and nothing runs when it is installed.** The package is one WebAssembly
  file, the compiler the playground runs, and the small JavaScript that runs it.
- **The compiler reads no files of its own.** `cli.mjs` reads the project's folder and hands
  the compiler its text; it reads nothing outside the project it is pointed at.
- **What it builds is what the native `cairn` builds**, byte for byte, and what it says is
  what the native command says.
- **No telemetry.** `cairn add`, `update`, `fetch`, `publish` and `audit` ask npm's registry,
  when you run them, and no other command makes a request of its own; a program it runs
  reaches the network only through what `--grant Net` gives it. To hold even the
  command to its project, Node's permission model works: `node --permission
  --allow-fs-read=. node_modules/cairn-lang/cli.mjs check`.
- **TypeScript**: `cairn build` writes `name.d.mts` beside the loader, so
  `const { functions, call } = await instantiate()` is typed, and each function checks what it
  is given as it is copied in. Where a function reads a top-level `let`, run the program's own
  statements first, once: `await call("main")`. It refuses until then, and says so.

## In a bundler

```js
// vite.config.js (or rollup.config.js)
import cairn from "cairn-lang/vite";
export default { plugins: [cairn({ grant: ["Net"], modules: ["canvas-confetti"] })] };
```

```ts
import { Price } from "./pricing.crn"; // ready when the import finishes
```

The program's own statements, if it has any, run once as it is imported, so what they print
is printed then. A program that serves is started and not imported.

Importing a `.crn` file builds its project (or the file alone) and gives its `public`
functions. What the program may do is granted there and nowhere else: a program that uses a
capability the configuration doesn't grant, or binds a module it doesn't list, fails the
build, naming every chain of calls that needs it.

**The types.** TypeScript reads the import's types from `pricing.crn.d.ts`, beside the file.
The plugin writes it, in the dev server and in a build, whenever the program's `public`
functions, their types or their `///` comments change; commit it, as you would any source.
What each script should do:

- **`vite`**: nothing. Save `pricing.crn`, and once the page asks for it again the editor knows
  the new types.
- **`vite build`**: run it before `tsc`, not after: `"build": "vite build && tsc --noEmit"`. The
  other way round, `tsc` reads the types as they were. A build that finds them out of date
  writes them and warns you to check your TypeScript again; one that can't write them fails.
- **CI**: `cairn({ types: process.env.CI ? "check" : "write" })` writes nothing there and fails
  the build when the types beside a file are missing or out of date. Without a bundler,
  `npx --no-install cairn types --check pricing.crn` says the same of one file.

`grant`, `modules` and `types` are all the options there are, and the plugin refuses any other.
`types: false` leaves the files alone. A `pricing.crn.d.ts` you wrote yourself is never
overwritten: the plugin says it found one, and a build stops there until you choose.

**One record, two spellings.** TypeScript has a record's fields as Cairn writes them, and JSON
has them in camelCase, because JSON is where the rest of the world reads them:

```cairn
record Bike(string Name, int BatteryWh);
```

| | |
| --- | --- |
| Imported from `./bikes.crn`, or through `instantiate()` | `{ Name: "Kite", BatteryWh: 500 }` |
| Read and written by `Json` (and an HTTP body) | `{"name":"Kite","batteryWh":500}` |

So an object from `fetch(...).then((r) => r.json())` isn't one to hand to a Cairn function: give
the function the text and let it `Json.Read<Bike>(text)`, which also checks it.

An npm package a project's bindings use is pinned in its `cairn.toml`, and npm installs it:

```toml
[modules]
"canvas-confetti" = { npm = "canvas-confetti", version = "1.9.3", integrity = "sha512-…" }
```

The version and integrity are what `package-lock.json` records. `check`, `run` and the
plugin refuse a project whose lock or `node_modules` disagree with the pin, or where the
package or anything it needs runs a script when installed: install with
`npm ci --ignore-scripts`.

`npx --no-install cairn audit` asks npm's registry about every package your pins bring: the advisories
against each version (a high or critical one fails it) and how old each pinned version is
(one younger than seven days fails it, since most poisoned versions are found and pulled
within days; `--wait <days>` changes that). Under each flaw it says whether your code calls the
package, and from where: that is where to start. It is no promise about the rest, which a run
may load all the same.

A pin keeps a version from changing under you; it can't tell you the version you pinned
has since been found vulnerable or malicious. Run `npm audit --audit-level=high` in CI, on
a schedule as well as on changes, since an advisory can arrive with nothing in your project
changing. A binding's module runs with your whole program's power, whatever its `uses`
say: `cairn why` marks each one.

## Code mode

`cairn-lang/codemode` runs a program a model wrote against your tools (decision 0093): it checks it, refuses it before any of it runs if it reaches a tool you didn't grant, and runs it in a process of its own with limits on steps, tool calls, time, memory and output.

```js
import { PRIMER, createRunner, declareTools, explain, fromMcp } from "cairn-lang/codemode";

const declarations = await declareTools("tracker", await client.listTools()); // or the file `cairn tools` wrote
const runner = await createRunner({ tools: { tracker: { declarations, call: fromMcp(client) } } });
// Tell the model `${PRIMER}\n\n${runner.signatures}` and the task; then, with what it wrote:
const result = await runner.run(code, { grant: ["Tracker.SearchIssues", "Tracker.AddLabel"], budget: { steps: 1_000_000 } });
// result.outcome: "errors", "refused", "finished", "panicked", "ended", "budget", or "unable": the host couldn't run it
// result.failures: calls that failed or weren't allowed, though the program may have finished
// explain(result): any of it as text to send back to the model
```

`run(code, { record: true })` keeps a trace of every tool call; `runner.replay(code, result.trace)` runs it again exactly, its answers in the order they came, calling nothing, which is how a failure seen once is seen again. A trace holds whatever your tools returned.

An option that Cairn doesn't know is refused by name, before anything runs. So `aprove` is an error, and not a program that nobody was asked about.

`run(code, { grant, approve })` asks you before each call, with the tool and the arguments as they will be sent: `approve: async ({ tool, arguments: args }) => tool !== "close_issue" || (await askSomeone(tool, args))`. Only `true` is a yes, and a text is a no with that reason, which the program reads. The run's time doesn't run out while someone thinks. Show the arguments as text: a model wrote them, and they are exactly what is sent (a call whose arguments could be read two ways, or hold a number JavaScript can't, isn't made). A program can ask as often as its budget of calls allows, and two of its tasks can ask at once.

A whole example, with a server, a planted instruction and a replay, is [`examples/16-code-mode`](https://github.com/sanjay-bhat/cairn/tree/main/examples/16-code-mode).

A tool's description is the server's word: it is shown to the model as a doc comment and decides nothing. Keep the generated file in your repository and review it; pass the server's list as `live` and a tool whose definition changed since is refused.

## The compiler itself

`cairn-lang/compiler` is the compiler for a page or a script: `await loadCompiler()` gives
`check`, `build` and `format` of one file, and `version` and `loader`, typed in
`compiler.d.mts`. The object also carries the `cairn` command's own requests, which aren't
typed and may change from one version to the next.

## Where it runs

Node 22 or later, with WebAssembly GC, on Linux, macOS and Windows; it says so and stops on
an older Node. A program that waits (`await`), as one that calls a service does, runs on Node
24.20 or later. Deno and Bun run it too (`deno run -A`, `bun`), but aren't promised yet.

A project with a database (SQLite, in a file of its own) needs Node 24.20 or later:
[a program that remembers](https://cairnlang.ing/database/) builds one, tables, tests and backups.

A program can ask a model and get a typed answer: the models, and what a run may spend, are named
in `cairn.toml` ([how](https://cairnlang.ing/spec/ai/#asking-for-typed-output)). `cairn test`
answers from recordings and never asks one, and `cairn eval`
([how](https://cairnlang.ing/spec/ai/#evals)) asks one only with `--live`, which says first the most
it can cost.

- **pnpm, Yarn, Bun or an npm workspace:** a pinned npm module is held to npm's
  `package-lock.json` beside `cairn.toml`, and only that one, for now.
- **Install scripts:** none is needed, by this package or by a pinned module; a starter made
  by `cairn new` has an `.npmrc` with `ignore-scripts=true`.

Not in the package: `cairn lsp`, `mcp`, `why`, `fix`, `init --agent`, and `--release`, which
optimises with wasm-opt. The native `cairn`, from the
[releases](https://github.com/sanjay-bhat/cairn/releases), has them.

## Learning the language, and teaching it to an agent

[Cairn for people who know TypeScript or C#](https://cairnlang.ing/language/) is one page, and is in
this package as `language.md`. [The documentation](https://cairnlang.ing/docs/) has the reference and
every type's members; for a model, [llms.txt](https://cairnlang.ing/llms.txt) says what to read.

A coding agent that works on your project has never seen Cairn. Put this in the file it reads first
(`AGENTS.md`, `CLAUDE.md` or its like), since `cairn init --agent`, which writes a longer one, isn't in
this package:

```md
The `.crn` files are Cairn. Read node_modules/cairn-lang/language.md before you write any.
After every change run `npx --no-install cairn check` and fix what it says, then
`npx --no-install cairn test`. Never add a `uses` clause or a grant to make an error go away: say
what needs it, and let a person decide.
```
