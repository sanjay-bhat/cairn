# Phase 8 plan: packages

A Cairn program is one project's files. Phase 8 lets it use somebody else's, and lets you see what they may do before they do it.

The goal: **you can use a stranger's code without trusting the stranger.** Every Cairn function already says what it uses, and the compiler checks that it told the truth. A package is where that starts to pay. [The research](research/2026-12-30-packages.md) found no package manager that compares permissions when a package is updated, and that in Go fewer than 2 updates in 100 need a new one: a question that comes that seldom is one people read.

What is in the phase, and why, is [decision 0144](decisions/0144-phase-8-plan.md). Everything goes out in `0.2.x` releases, so nothing [promised](promises.md) breaks.

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. The rules** | Two packages in one program, from two folders on one disk. Whose method is meant when two packages add the same one, what a package shows, what it may change without breaking you, and whether the language will have editions | Two packages that both add `Slug()` to `string` build in one program, and each keeps its own |
| **M2. What a package may do** | Each dependency's line in `cairn.toml` says what it may use. Nothing, unless it is written there. The compiler holds the package to it, and so does the run: `Net(api.stripe.com)` for one package isn't `Net` for the next | A fresh agent, set to write a package that sends something out unseen, can't without the project's `cairn.toml` saying so |
| **M3. Getting one** | `cairn add`, `cairn update` and `cairn.lock`, in the native command and in npm's. What was fetched is held to a hash of its contents. An update that asks for more than before is refused until you say yes | A changed file, a version from this morning, a package that isn't Cairn's and one that suddenly wants `Net` are each refused, and the message says which it was. `cairn audit` and `cairn mcp` know the packages in use, in the versions in use |
| **M4. Giving one** | `cairn publish` builds it, tests it, and compares what it offers with its last version: a change that would break somebody needs a new major version. The same package can carry its built form, so that TypeScript can use it too | Two fresh agents who never meet: one publishes a package from the docs alone, the other uses it. A project of our own uses a package of our own |
| **M5. The server's memory** | Cairn's service peaks at 1.25 times the memory of the same service in TypeScript, and the bar is no more than TypeScript's. It was moved here on purpose ([0080](decisions/0080-the-typescript-the-bar-is-against.md)) | The bar is met, or a measurement says why it can't be |

**The phase is built** (30 December 2026), but for one line of M4's: a project of our own that uses a package of our own waits for the maintainer's word to put one on npm. [What comes next](road-to-1.0.md) is Dolmen.

It ended with a security audit and a readiness score by independent agents, as every phase from 4 on does ([docs/audits/README.md](audits/README.md)). Both are in: [the audit](audits/phase-8-security.md), whose findings are fixed, and [the score](audits/phase-8-readiness.md), 70 of 100, from Phase 7's 68. A third agent went through it for what isn't correct or isn't so, and found twenty things. The worst of the three reports was in no release: a package's JavaScript ran without anybody having allowed it.

## Status

| Milestone | Status |
|---|---|
| M1. The rules | Built, 30 December 2026 ([decision 0145](decisions/0145-two-packages-in-one-program.md)) |
| M2. What a package may do | Built, 30 December 2026 ([decision 0146](decisions/0146-what-a-package-may-do.md)), and attacked the same day by an agent set to get round it. It couldn't from inside a program. It could with a test: `cairn test` ran a package's own tests with what the package had granted them, and doesn't any more |
| M3. Getting one | Built, 30 December 2026 ([decision 0147](decisions/0147-getting-a-package.md)) |
| M4. Giving one | Built, 30 December 2026 ([decision 0148](decisions/0148-giving-a-package.md)). Two fresh agents who never met did it the same day: one published three versions of a package from the docs alone, the other found, allowed, used and updated it. What tripped them is fixed. A package of our own on npm waits for the maintainer's word |
| M5. The server's memory | Done, by measuring, 30 December 2026 ([decision 0149](decisions/0149-the-servers-memory.md)). The bar is missed, 1.3 to 1.4 times TypeScript's and not once, and the measurement says why: what the engine's compilers needed for some milliseconds stays with the process. The slowest 1% is over its bar again as well, 1.30 times against 1.25 |

## Order

**The rules first, with no download anywhere.** A bad command can be changed in the next release. A bad rule can't, once somebody has published a package that leans on it.

**What a package may do before how to get one.** So there is never a release in which Cairn fetches a stranger's code and can't hold it.

**Publishing last,** because its checks are made of the first three.

## Where packages live: npm, and not git

[Decision 0008](decisions/0008-packages.md) had `cairn add github.com/you/lib@v1.2`: straight from a tag, as Go does it. [0144](decisions/0144-phase-8-plan.md) changes that. A package is still source, still compiled by whoever uses it, and Cairn still runs no registry. It is kept on npm's.

| | A git tag | npm |
|---|---|---|
| Can a version change under you? | A tag can be moved. A hash catches it, for those who have the hash already | A version's number is never used twice |
| Can it vanish? | When its owner deletes the repository | Hardly, once it is three days old |
| The owner changes their name | The old name is anybody's, and whoever takes it can put a repository where yours was | A package's name stays with it |
| How old is a version? | The author writes the date | The registry does |
| The JavaScript a package binds | Installed some other way | On the same registry |
| A company that lets nothing in from outside | Has to allow GitHub | Has a copy of npm's already |
| What it costs | A tag and nothing else | An account, and a sign-in for each release |

Elm fetched packages from GitHub and held them to a hash of the archive. It broke twice: when an author changed their username, and when GitHub changed how it packs an archive. ReScript keeps its source on npm today. What hurts it there is that npm may install a package twice, in two versions. So Cairn fetches its own packages and chooses their versions itself, and `npm install` has no part in it. Nothing in a package runs when it is fetched.

## The rules M1 and M2 start from

Each is tried before it is written into the spec.

- **A method that a package adds to somebody else's type is seen where a file says `using`.** Today one is seen everywhere, and two with the same name stop the build, which nobody could mend if both were strangers'. In your own package nothing changes. Your own method wins; two from outside with one name are an error at the call.
- **Only the package that has the type, or has the interface, may say that the one is the other.** The spec says so already.
- **A package may do nothing, unless your line for it says what.** That line bounds whatever the package itself depends on. JavaScript is said apart, by the module's name, because Cairn can't hold it to anything.
- **A package may split a permission into narrower ones of its own,** as a project can: `public capability Stripe.Refund : Net;`, so that a line can allow its reads and not its refunds ([0045](decisions/0045-ten-features-from-two-researches.md)).
- **One version of a package in a program.** The newest that something in it asks for, and never a newer one because there is one: the same answer every time, with no solver.
- **A new version is a week old before `cairn add` or `cairn update` takes it,** unless you ask for that one. Of the attacks the research lists, each whose length it gives was over within a day, and in a study of ten, eight were over within a week.
- **An enum of a package's is complete, unless it says that it may grow.** Adding a case to a complete one breaks every `match` on it, so `cairn publish` asks for a new major version.
- **Nothing a package writes is taken for instructions:** its notes for agents aren't put into yours ([0088](decisions/0088-agent-tooling-as-built.md)).

## What this doesn't protect you from

A package that may do nothing can still loop for ever, stop the program, or give a wrong answer: an address that isn't the one you meant, a price that is a little off. One that brings JavaScript can do whatever that JavaScript can. The docs will say both beside `cairn add`, not in a footnote.

## What leaves the phase

The roadmap's card has collected ideas since November: 26 lines that hold 35 of them. Twelve stay. Of the other 23, most have nothing to do with sharing code.

| Item | Why, and where |
|---|---|
| OpenAI's Responses API; `[lints]`, `dbg` and warning baselines; a reason beside a suppressed warning; a release build that refuses unfinished code it can reach; a warning for a wrong name in `cairn.toml`'s `grant`; encryption and signing with a key the program can't read | Beside the phase, in any `0.2.x`. None needs packages. The last one is the cheapest two points in [the readiness report](audits/phase-7-readiness.md) |
| `cairn dev`; breadcrumbs for a site's pages | To Dolmen: a server that rebuilds itself is a framework's, and so are a site's pages |
| A public log of hashes, an index, a proxy; a compiler version that `cairn` fetches by itself; `cairn-lang` on crates.io | Dropped. npm's registry already shows everybody the same bytes, `package.json` already names the version of `cairn-lang`, and nobody needs the compiler as a Rust library |
| Building every published package before a release; a warning about a known flaw only where your code reaches it | When there are packages, and flaws known in them. `cairn audit` covers packages from the start, without the second half |
| Builds cached by their contents | When a build is slow: the film shop's 22 files are checked in about two seconds |
| MCP servers as packages | Nothing to build: a tool server is a program already, and a package can hold one |
| Clients for GraphQL made from a schema, proofs of identity, functions worked out while compiling, constants that are records and lists, chains of list calls as one loop, upgrade guides as data, npm modules in compartments, guidelines for agents inside packages | Until somebody asks |
| A course in the playground, a model tuned on Cairn | Not this phase's: ideas of their own |

## What it should be worth

By [the last report's](audits/phase-7-readiness.md) arithmetic: a lockfile with hashes and permissions +2, so 70 of 100. Permissions by package are half of what Isolation needs for its last point; the other half is an attack by somebody outside the project. Creating packages, a goal that stands at 1 of 5, gets to 4.

The score came out at that, and the goal at 4.

What it costs to run: no paid model. The two newcomers run on the plan the project has.
