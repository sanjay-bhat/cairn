# What v0.2 promises

Every young language says "things may change". Fair, but useless: which things? This page is the list. It counts from v0.2.0, and takes over from the list that `0.1` had.

The short version: **stay on `0.2.x` and your programs keep building and keep meaning the same thing. Moving to `0.3` is your decision, and may take some work.**

## Coming from 0.1

`0.2` is where everything that had to break broke, all at once, so that it doesn't have to again. [The list](road-to-1.0.md#what-02-breaks) has 28 lines, and this is how to find the ones that are yours:

- **Run `cairn check`.** A program that has to change is refused, with what to write instead, and `cairn fix` writes the plain ones for you (it is in the native command, not npm's).
- **What no compiler can see** is in the release's notes, first thing: a value that prints another way, an answer that was `Ok` and is a failure now.
- **What you paid for comes along.** The model answers recorded with a `0.1.x`, and the conversations it saved, are read as they are.
- **Scripts that read a command's JSON** find some fields [under other names](commands.md#what---format-json-says).

## What holds in every 0.2.x

- **A program that builds keeps building, and does the same.** A `0.2.x` release fixes things, and may add some: a library, a type, a function, a command, an option. Your own names win over new ones, so what is added can't get in your way, and anything that could (a new reserved word, say) waits for the next `0.x`.
- **The library grows round you.** A type of its may gain a method, a record a field and an enum a case, and Cairn has you ready for each before it comes. If you gave the type a method of that name, yours is the one your code calls (a warning says so, `C0324`). A new field is the last and may be left out, and you read a library's record by name, `e.Path`. A `match` on a library's enum has a catch-all. `Option`, `Result` and `Patch` never gain a case.
- **What a package promises is its author's to say,** in its version: `cairn publish` refuses a number that says less than what changed ([the table](packages.md#5-change-it-without-breaking-anybody)).
- **The command line:** the commands `cairn --help` lists, the options `cairn <command> --help` does, and [what an exit code means](commands.md).
- **What tools read:** the fields of `cairn check --format json`, `cairn test --format json` and `cairn eval --format json`. [The names are listed](commands.md#what---format-json-says). A field may be added; none goes away or changes its meaning.
- **`cairn.toml`:** `name`, `namespace`, `version` (three numbers, `1.2.3`), `cairn`, `description`, `license` and `repository` under `[package]`; a package a line under `[dependencies]`, with `path` or `version`, `uses` and `modules`; `grant` under `[run]` and `[test]`; `[run.secrets]`; `[modules]`; `model`, `key`, `url`, `calls`, `tokens`, `every` and `price` under each `[llm.<name>]`; `dialect`, `file` and `seconds` under `[database]`; `release` and `crumbs` under `[log]`. [Chapter 6](../spec/06-modules-and-packages.md) says what each does, and anything else in the file is an error.
- **`cairn.lock`.** Every `0.2.x` reads the one that an older one wrote, and gets the same files by it.
- **A model's recorded answers.** You paid for them, so every `0.2.x` reads the files that `cairn test --record` and `cairn eval --live` wrote in an older one or in any `0.1.x`, and the lines you wrote yourself. A question your program still asks the same way still finds its answer, and so does a judge's, whose own words stay as they are. ([Chapter 5](../spec/05-ai.md#tests-with-recorded-model-calls) says what is in one.)
- **A saved conversation.** Every `0.2.x` opens the text that `chat.Save()` gave in an older one or in any `0.1.x`. ([Chapter 5](../spec/05-ai.md#a-conversation) says where to keep it.)
- **"No errors" means it builds.** What `cairn check` passes, `cairn build` builds.
- **The npm package's typed parts:** `cairn-lang/codemode`, `cairn-lang/vite` and the typed part of `cairn-lang/compiler`. What isn't in their type files isn't promised. How a run of code mode ended (`outcome`), why a program was refused (`reason`) and which limit it reached (`limit`) may each have a value more: take one you don't know for a run that didn't finish. An option that code mode, the Vite plugin or a built program doesn't know is refused, never passed over.

**There are three exceptions,** and the release's notes name each one:

- A fix may refuse a program that built before, if it built only because of a bug in Cairn.
- A fix may refuse one if letting it build was a security hole.
- A security fix may change what a running program may do, or what it accepts: a request that went out may be refused, a limit may get lower. A hole isn't a feature, even if somebody was using it.

## What holds after 0.2 too

- **A package never gets more than its line in your `cairn.toml` allows,** and none is moved to a version that wants more without a yes from you.
- **A program never gets more than it was granted.** Not in a fix, not in a new version. If that ever fails, it is a security bug, and gets treated as one: [the threat model](threat-model.md) says what is covered and what isn't.
- **An error code never changes its meaning,** and a retired one is never used for something else.

## What may change in any release

- **The words of a message.** Read the code (`C0261`), not the sentence.
- **Warnings.** A release may warn about something it let pass before. A warning alone never fails a build, and the exit code stays 0.
- **Output this page doesn't name.** It is there to be used, and its shape isn't settled: `cairn check --emit ...`, `cairn why --format json`, `cairn audit`, the fields of a log record, the lines of `cairn run --trace`, and the tools and answers of `cairn mcp`.
- **How many steps a program takes.** A better compiler makes fewer. Leave room in a budget; don't set it to the exact count.
- **The files a build writes.** Their size and bytes change, and the `.wasm` and the `.mjs` beside it belong together: always deploy both from the same build.
- **Code mode's traces.** A trace replays with the Cairn that recorded it, and any other refuses it by name. Keep the version with the trace, or record again.
- **The text that teaches a model Cairn** (the primer). It is improved whenever models do better with other words.

## What may change in 0.3

Any of it: syntax, names in the standard library, the interfaces above. The plan is that little does, since `0.3` is for what the first framework written in Cairn shows to be wrong. Each change that can break a program is listed in the release's notes with what to write instead. What comes between here and 1.0 is in [the road to 1.0](road-to-1.0.md).

## Say which Cairn a project is for

One line under `[package]` in `cairn.toml`:

```toml
cairn = "0.2"
```

**No line means `0.1`.** Every Cairn takes such a project, and if a later one ever has to know which rules it was written for, it goes by 0.1's.

The line is the oldest Cairn the project works with. An older one stops there and says so, before it trips over something it has never heard of. A newer one carries on. `"0.2.1"` works too, for a project that uses something 0.2.1 added or fixed. `cairn new` writes the version it is, which is the oldest you know works.

It doesn't choose a version for you: npm does that. Install an exact one (`npm install --save-dev --save-exact --ignore-scripts cairn-lang`), and everyone on the project gets the same.

## What isn't promised

- **Fixes for old versions.** Only the latest release gets them, security fixes too. `0.1` gets no more, now that `0.2` is out. Additions go into `0.2.x`, so that staying on it is staying on the latest, until there is a `0.3`. Cairn is one person's project, with AI doing much of the typing.
- **Places it isn't tested as a promise:** Deno and Bun run the npm package today, and nothing here says they will tomorrow. Node 22 or later is the promise, and Node 24.20 for a program that waits (`await`): the earlier 24s can't pause one.
- **That it is finished.** [The roadmap](roadmap.html) says what isn't there. What the compiler can't build yet is refused by name, with code `C0301`, never built wrong on purpose.
