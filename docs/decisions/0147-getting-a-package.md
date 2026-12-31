# 0147: Getting a package

- Status: accepted (v0); it settles points 1, 2 and 5 of [0144](0144-phase-8-plan.md), and replaces what [0008](0008-packages.md) said of how a package is fetched and which version is taken
- Date: 2026-12-30

## Context

A package could be a folder on your own disk ([0145](0145-two-packages-in-one-program.md)), held to its line in `cairn.toml` ([0146](0146-what-a-package-may-do.md)). This is how one arrives from somebody else: `cairn add`, `cairn update`, and the file that says what was taken.

[The research](../research/2026-12-30-packages.md) has what goes wrong. A stolen account publishes a bad version of a good package, and thousands of builds take it within hours, because "the newest that fits" is what they asked for. An install script runs before anybody has looked. A lockfile holds the archive, and not the folder it was unpacked into, which something else then changes. And in no package manager that it looked at does an update say that the new version wants the network and the old one didn't.

## Options

**Which version, where several packages ask for one.**

- **A. The newest that everybody's ranges allow.** npm's and Cargo's. It needs a solver, a new version anywhere changes what you get, and only the lockfile stands in the way.
- **B. The oldest that everybody can work with.** Go's: each says the least it needs, and the highest of those is taken. No solver, and the same answer every time.

**Who fetches.**

- **A. `npm install`.** It is there, and people know it. It may put a package in twice, it runs scripts unless it is told not to, and native Cairn would need npm.
- **B. Cairn does.** An archive is a list of files, and reading one is a page of code.

**What to do when a new version asks for more.**

- **A. Take it and say so.** People don't read what scrolls by.
- **B. Refuse it, name what it wants, and take it when asked again with that name.**

## Decision

**B each time.** A line in `[dependencies]` names a version, the oldest that will do:

```toml
[dependencies]
slugs         = { version = "1.2.0" }
"@acme/pay"   = { version = "0.4.1", uses = ["Pay.Read(api.example.com)"] }
```

1. **Four commands, the same natively and from npm.** `cairn add slugs`, `cairn update`, `cairn remove slugs`, and `cairn fetch`, which gets what `cairn.lock` names and changes nothing else.
2. **One version of a package in a program,** the highest that anybody asks for. A version fits a line with the same first number, or before `1.0.0` the same first two. Two that can't be one are refused, with who asks for which.
3. **`add` and `update` take the newest version that is a week old,** isn't marked deprecated, and is written for this Cairn or an older one. The week holds for what comes with it, too. Naming a version, `cairn add slugs@1.3.0`, is a yes to a younger one of that package. `--wait 0` is a yes to them all.
4. **`cairn.lock` says what was taken,** a line for each package, direct or not: the version, the hash of the archive, **a hash of the unpacked files**, and what its code asks for. Every command that builds checks the folder against it, and what it says a package asks for against the package's code: the lock is a file that anybody can write in, and it is what the next update is measured by. The lock is written by `add`, `update` and `remove`, and by nothing else.
5. **`add` allows nothing by itself.** It says who published the package, whether the registry has proof of its source, what it says of itself, where to read it, what it asks for and in which functions, and the line that would allow that. `--allow "Net(api.example.com)"` writes the line.
6. **A version that asks for more than the one before it is refused,** unless the line covers it, `--allow` says it, or you named that version. More is a capability it didn't use, one of its own or of another package's that now stands for something else, or new JavaScript. It holds for every package with a line of the program's, whoever brings the newer version. One that only another package names has no more than that one's line gives it, so what it newly asks for is said and not refused. `cairn update` with no name takes the others and says which one it left. Of each that it takes it says what is new in it and what changed, read as `cairn publish` reads it ([0148](0148-giving-a-package.md)).
7. **A Cairn package says so,** with `"engines": { "cairn": ">=0.2" }` in its `package.json`. Another npm package is refused, and the message says where JavaScript goes. Its `cairn.toml` has to have the name and the version that were asked for, and may name no folder.
8. **Nothing in a package runs when it is fetched.** Cairn reads the archive itself and keeps plain files. A link, a path out of the folder, two names that are one on some disks, and more than 5,000 files or 64 MB are refused, and then nothing is changed.
9. **The files go to `.cairn/packages/<name>@<version>`,** in the project, which isn't committed. `cairn.lock` is.
10. **A package's tests are its own.** `cairn test` and `cairn eval` leave them alone unless its folder is named, and say so of one whose folder is the project's.

`cairn audit` asks npm's registry about the packages in the lock as well. `cairn check --emit reach` lists them, so the pull request's summary says which came, which moved, and what each may do that it couldn't. `cairn mcp`'s `interface` tool shows an agent what a package offers, in the version in use.

## Why

- **The oldest that will do** means a stolen version waits for somebody to ask for it. It also means that a version isn't taken because it is there, so there is nothing to solve, and two people with one `cairn.toml` get one answer.
- **A week,** because of the attacks that the research lists, each whose length it gives was over within a day, and in a study of ten, eight were over within a week.
- **A hash of the files, and not of the archive alone,** because the files are what is compiled.
- **Refused, not said,** because in Go's packages fewer than 2 updates in 100 need something new. A question that comes that seldom is read.
- **What it asks for, worked out from its code.** The author's word for it isn't asked. The compiler knows.

## What this doesn't hold

- **A bad version that asks for nothing new.** A package with `Net(api.example.com)` can send that host something else tomorrow, and its update is let through.
- **One that waits.** The week is for those that others find. If nobody looks for a week, nobody has looked.
- **The first time.** What `add` says is what the package asks for today. Whether that is right for what it does is yours to judge.
- **The registry itself.** The hash comes from the registry that has the archive. From the second time on, the lock is what counts.

## Consequences

- A project with packages from the registry needs `cairn fetch` after a clone, and in CI before the build.
- The native command starts Node for the network and the disk, which it needs to run a program too.
- A line that isn't there any more doesn't take a package away that another still needs. `remove` says who.
- An update of a package that only others use adds a line for it: a line is the one place where a version is asked for.
- Nothing reads `.npmrc`. A registry that wants a sign-in can't be used yet.

## Open

- A registry with a sign-in: whose token, and from where.
