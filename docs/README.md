# Documentation

In the order they are worth reading. Every page is on the website under <https://cairnlang.ing/docs/>, and each is there as plain Markdown too, for a model: <https://cairnlang.ing/llms.txt> lists those.

## Learn it

| Page | What it is for |
|---|---|
| [Quick start](quick-start.md) | From an empty folder to a model's program running under a grant and a budget, in ten minutes |
| [Your own program](your-own-program.md) | A program that calls a service with a key it can't read; then files, arguments and piped input, and [what a program can't do yet](your-own-program.md#what-a-program-cant-do-yet) |
| [A program that remembers](database.md) | A web service with a database, from an empty folder: tables, tests, changing a table, backups |
| [Cairn for people who know TypeScript or C#](language.md) | The language in one page: what you would write, and what Cairn writes |
| [Playground](https://cairnlang.ing/play/) | The compiler in your browser, with nothing to install |
| [Packages](packages.md) | Write one, use it, publish it, change it without breaking anybody, and take somebody else's without trusting them |
| [Sample programs](../examples/) | Whole programs, from hello world to a chat server, each with its tests |

## Look it up

| Page | What it is for |
|---|---|
| [The language reference](../spec/README.md) | Every rule, in eight chapters, with what isn't built yet marked |
| [The built-in types](stdlib.md) | Every member of `string`, `List`, `Map`, `Set`, `Option`, `Result`, the numbers and `Console` |
| [The standard library](standard-library.md) | What a `using` opens: HTTP, settings and secrets, JSON, time, randomness, hashes, the page |
| [Error codes](errors.md) | What each one means, and what the compiler offers to do about it |
| [Exit codes](commands.md) | What each command ends with, for scripts and CI |

## Put it to work

| Page | What it is for |
|---|---|
| [In a TypeScript project](../npm/cairn-lang/README.md#in-a-bundler) | The npm package: the Vite and Rollup plugin, the types it keeps, and pinned modules |
| [Coding agents](agents.md) | What to tell an agent about Cairn, `cairn mcp`, and holes for code that isn't written yet |
| [Editors](editors.md) | The language server and the editor packages |
| [Deploying](deploying.md) | A service: what you ship, how to start it, its memory, its logs, and how it stops |

## Decide whether to trust it

| Page | What it is for |
|---|---|
| [What v0.2 promises](promises.md) | What stays as it is in every 0.2.x release, what may change, and how to come from 0.1 |
| [The road to 1.0](road-to-1.0.md) | What comes before a version that doesn't break your programs, and what `0.2` will break |
| [The threat model](threat-model.md) | What a run of somebody else's program guarantees, what that rests on, and what it doesn't claim |
| [The roadmap](roadmap.html) | What is built, what is next, and what is a long way off |

## For people working on Cairn itself

| Where | What |
|---|---|
| [guide.md](guide.md) | Setting up, how the work is done, every phase step by step |
| [decisions/](decisions/README.md) | Why each thing is the way it is: the design decision records |
| [history/](history/README.md) | How Cairn got here, told three ways, with a search over everything at <https://cairnlang.ing/history/> |
| [phase-8.md](phase-8.md) | The phase being built, packages: milestones, status, and what left it. How the ones before it went is in `phase-1.md` to `phase-7.md`; what comes next is in [the road to 1.0](road-to-1.0.md) |
| [../site/](../site/index.html) | The website's home page; built by `scripts/build-site.py` |
| [../brand/](../brand/BRAND.md) | Logo, colours and usage rules. Logo sheet at <https://cairnlang.ing/brand/> |
