# 0148: Giving a package

- Status: accepted (v0); it builds the fourth milestone of [0144](0144-phase-8-plan.md), and replaces what [chapter 6](../../spec/06-modules-and-packages.md#publishing) said of a package carrying its interface as a file
- Date: 2026-12-30

## Context

A package can be used ([0145](0145-two-packages-in-one-program.md)), held to its line ([0146](0146-what-a-package-may-do.md)) and fetched ([0147](0147-getting-a-package.md)). This is the other end of it. Somebody has a folder with code that works, and others are to have it.

What goes wrong there is known, and most of it is a person's slip and nobody's attack. The settings file goes out with the rest, because it wasn't on the list of what to leave out. A small fix changes what a function returns, and a thousand builds stop. It works at home, and for nobody else, because at home the package is the program.

## Options

**Who sends it.**

- **A. `npm publish`, with a page that says what to do first.** Nothing to build. What the page says is done when people remember to.
- **B. Cairn does it all,** the sign-in and the upload included. It would ask for a password, and hold a token.
- **C. Cairn does what comes before, and npm sends it.** npm asks for its own second factor. Its ways of releasing from CI without a token work as they are.

**How a version is held to what changed.**

- **A. The author says.** It costs nothing, and it is right when the author notices.
- **B. A file with the package's interface, kept beside the source,** which a change has to change too.
- **C. Compare the two sources,** the one that is out and this one.

## Decision

**C, both times.** `cairn publish [--dry-run] [--yes] [-- <options for npm>]`, the same natively and from npm. One after the other:

1. **What has to be in `cairn.toml`.** A name that npm takes, a `version`, and two new keys: `description`, what it is for, and `license`, by its short name. No `namespace` but the one its name gives, and no dependency that is a folder. All that is missing is said at once. `repository` is a third key, and may be left out.
2. **Built as somebody else has it.** The package is checked as a dependency of a program that does nothing else. So a permission declared outside the package's own namespace, or an addition to `string` that hides one of the library's, stops here and not in a stranger's build.
3. **Its tests, all of them.** One that fails stops it. One that didn't run for want of a grant is said.
4. **Compared with the last version before it,** as the registry has it. What is offered is what is `public`: names, parameters, results, `uses`, cases, fields, how a class is made, what is an interface's, and whether a type's values can be compared and be keys, which an `opaque` type can lose without a word of it showing. Something gone or changed needs a new first number, or before `1.0.0` a new second one. So does asking for a capability, or bringing JavaScript, that the last version didn't: whoever has it must allow that first, and a TypeScript project that gets the version by itself has a package that doesn't start. Something more needs a new second number, or before `1.0.0` a third. A version that says less is refused, with what changed, line by line. A constant whose value changed is said, and no number is asked for it.
5. **Packed from a list of what goes, and nothing else.** `cairn.toml`, the `README`, `LICENSE`, `NOTICE` and `CHANGELOG`, the `.crn` files under `src` but not `src/main.crn`, the JavaScript in `[modules]` with what that imports by a path, a `package.json` made for it, and the built form in `dist` for TypeScript. The list is shown, and what is on it lies in `.cairn/publish`.
6. **It asks once,** and then npm publishes the folder. With nobody there to ask, it is no, unless `--yes` says so.

It says what the package asks for, what TypeScript isn't given of it, and that a `README` or a `LICENSE` is missing.

## Why

- **npm keeps the sign-in.** A tool that never sees a token can't lose one.
- **A list of what goes, and not of what stays.** A file that nobody thought of is left at home.
- **The two sources, compared as they are read.** Nothing has to be checked again, so an old version that this Cairn wouldn't build can still be compared with. A file with the interface would be one more thing to keep, and the source is there anyway.
- **A generated `package.json`,** because the one in the project is about the project: its scripts, its tools, its author's address.
- **A folder, and not an archive, is handed to npm.** We tried the archive first. npm tells the registry where on the disk an archive was, `/Users/<somebody>/...`, and the registry shows it to everybody.

## What this doesn't hold

- **A function that keeps its shape and does something else.** The numbers can't say that. Tests can.
- **An author who means harm.** Everything here protects somebody who publishes from their own slips. Those who use the package have [0146](0146-what-a-package-may-do.md) and [0147](0147-getting-a-package.md).
- **What is in a file that goes.** A key pasted into a `.crn` file is published with it.
- **A stolen npm account.** That is npm's second factor to stop, and the week's wait.

## Consequences

- A package is about 20 KB for its built form before it has a line of its own. That is the loader.
- An older Cairn refuses the three new keys, as it does any that it doesn't know. It can't use packages either.
- A company's registry works, by `CAIRN_NPM_REGISTRY`. npm is told that address for the package's scope too, so that a setting somewhere else can't send it to another.

## Open

- Whether `cairn publish` should put `repository` and provenance forward, once somebody has published from CI.
- A private package: `-- --access=restricted` reaches npm, and `cairn add` can't fetch it yet.
