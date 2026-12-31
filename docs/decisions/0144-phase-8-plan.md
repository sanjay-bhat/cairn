# 0144: Phase 8 is packages, they live on npm, and one may do nothing you didn't allow

- Status: accepted (v0); it changes where packages come from in [0008](0008-packages.md), which had them fetched from git, and keeps the rest of it. It takes out of Phase 8 what [the plan](../phase-8.md#what-leaves-the-phase) lists, from [0052](0052-research-batch-one.md), [0057](0057-research-batch-two.md), [0066](0066-ideas-from-cpp.md), [0067](0067-ideas-from-php-and-laravel.md), [0068](0068-lessons-from-javascript-and-python-security.md), [0072](0072-serving-state-and-caches.md), [0074](0074-what-lean-teaches.md), [0075](0075-crash-trails-receipts-and-checked-proofs.md), [0086](0086-milestone-7-scope-and-order.md) and [0137](0137-the-rest-of-research-q-and-r.md). What those say of how each would work doesn't change
- Date: 2026-12-30

## Context

A program is one project's files. The road to 1.0 ([0138](0138-the-road-to-1-0.md)) has packages next, their rules before their commands, and Dolmen can't be a repository of its own without them.

Two things stood in the way. Phase 8's card on the roadmap held 35 ideas, collected since November, most of which have nothing to do with sharing code. And one thing was tried: a method that one folder adds to `string` is seen in every file, with no `using`, and a second one of the same name stops the build (C0211). In one project you rename one. If both are strangers', nobody can.

An independent agent, which wasn't told what 0008 says, was asked where packages should live and what went wrong with other people's. [Its report](../research/2026-12-30-packages.md) is against 0008's git. The claims this rests on were read again at their sources.

## Options

**Where a package lives.**

- **A. A git tag** (0008). It costs an author a tag and nothing else. A tag can be moved, a repository deleted, and an account's old name taken by a stranger who puts a repository where the old one was. Elm fetched archives from GitHub, held them to a hash, and broke twice: over a changed username, and over a changed way of packing.
- **B. npm's registry, holding source.** A version's number is never used twice, a package can hardly be withdrawn once it is three days old, the registry says when a version came, companies have copies of it, and the JavaScript that a package binds is there too. An author needs an account. ReScript keeps its source there.
- **C. A registry of our own.** Servers, moderation, and somebody awake.

**What a package may do.**

- **A. What its code says it uses,** shown when it is added.
- **B. Nothing, unless the project's line for it says so.**

## Decision

**B and B**, chosen by the maintainer on 30 December 2026. The plan is [docs/phase-8.md](../phase-8.md).

1. **Five milestones: the rules, what a package may do, getting one, giving one, and the server's memory** ([0080](0080-the-typescript-the-bar-is-against.md)). The rules come first, with two folders on one disk and no download.
2. **A package is source, kept on npm.** Cairn fetches it, chooses its version and compiles it. `npm install` has no part in that, so a package is never there twice, and nothing in it runs when it is fetched.
3. **A dependency's line in `cairn.toml` says what it may use, and without that it may use nothing.** The line bounds what the package itself depends on. A module of JavaScript is allowed by its name, because Cairn can't hold it to anything.
4. **An update that needs more than its line allows is refused** until somebody changes the line.
5. **A version is a week old before `cairn add` or `cairn update` takes it,** unless it is asked for by number.
6. **A method that a package adds to somebody else's type is seen where a file says `using`.** The project's own wins, and two from outside with one name are an error at the call.
7. **One version of a package in a program:** the newest that something in it asks for, and never a newer one because there is one.
8. **An enum of a package's is complete unless it says that it may grow.** `cairn publish` asks for a new major version where a change would break somebody.
9. **What leaves the phase** is in the plan, each with its place: any `0.2.x`, Dolmen, later, when somebody asks, or dropped.

Points 6 to 8 are tried in the first milestone, and each gets a record of its own if it turns out otherwise.

## Why

- **0008 chose git because npm doesn't understand Cairn's types or permissions.** That stays true and doesn't matter, as long as npm only keeps the files.
- **A hash catches a tag that moved only for those who had the hash before.** The first to fetch it have nothing to compare with.
- **The compiler knows already.** Every function says what it uses and is held to it, so what a package needs is known without running it, and comparing it with the last version costs nothing. The report found no package manager that does.
- **A question that comes seldom is read.** In Go, fewer than 2 updates in 100 need a new capability. Java's and Deno's permissions were granted wholesale because they were asked for all the time.
- **A week, because nobody scans Cairn code.** Each attack in the report whose length is known was over within a day, and somebody else had found it.

## Consequences

- Nothing here breaks a program, so it goes out in `0.2.x`.
- An author needs an npm account, and signs in to release. 0008 asked for a tag.
- A package with no permissions can still loop for ever, stop the program or give a wrong answer. That is said beside `cairn add`.
- The names in `cairn.toml` that 0106 keeps free, `[dependencies]` and `uses`, get their meaning.
- Phase 8's card on the roadmap has five things on it.

## Open

- How a line in `cairn.toml` spells what a package may do.
- Editions: how the language can change later, or a record that it can't. Settled in the first milestone.
- A company's own registry, and packages that aren't public.
- What a week means for a version that mends a security hole.
