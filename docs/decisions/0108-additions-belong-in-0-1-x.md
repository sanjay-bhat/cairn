# 0108: additions belong in 0.1.x, and the promises say what they leave out

- Status: accepted (v0); it changes what [0104](0104-what-v0-1-promises.md) says a new feature does to the version
- Date: 2026-12-23

## Context

Days before v0.1.0, an independent review compared Cairn with Rust 1.100, TypeScript 7.1 and Bun 1.5, and asked what v0.1 should take from them. It found no feature that v0.1 needs. It did find places where [the promises](../promises.md) would be regretted, and it is cheap to change a promise only before it is made:

1. **Any new feature made a `0.2`, and only the latest release gets fixes.** The first thing after v0.1 is a database, a feature. So "stay on `0.1.x`" would have become, within weeks, "stay without security fixes".
2. The two exceptions were about programs that *build*. A fix like Bun's of 2026, which made its servers and requests stricter, would have broken the promise.
3. Nothing said what a project without a `cairn` line is written for. Cargo has to read a missing edition as 2015 for good.
4. "Node 22 or later" was tested on 22 and 24. Node 26 is a long-term release.
5. Some output that tools can read was neither promised nor named as unpromised.

## Options

For the first:

**A. Keep it, and say so.** Honest, and it leaves people on `0.1` alone.

**B. Fix `0.1` for some months after a `0.2`.** What large projects do. It means releases from a second branch, by one maintainer.

**C. Let additions into `0.1.x`,** and keep `0.2` for what breaks a program.

## Decision

The maintainer chose all six of the review's items on 23 December 2026.

1. **Option C.** While Cairn is at 0.x, `feat:` moves the patch number and only `!` or `BREAKING CHANGE:` the minor. From 1.0, a feature moves the minor as usual.
2. **An addition is what can't break a program that builds:** a namespace, a type, a function, a command, an option, syntax that was an error. The program's own names win over the library's, which was tried for types, functions and static classes.
3. **Some additions can, and wait for `0.2`:** a member on a type that exists, since a program may have added one of that name with `extend` (C0211); a case in a library's enum, since a `match` that was complete isn't; a field in a library's record; a reserved word.
4. **A security fix may change what a running program may do or accepts,** and a release may warn about more. Both are said on the page.
5. **No `cairn` line means `0.1`.** `cairn new` writes its whole version, since a later `0.1.x` may add what the project uses.
6. **CI runs the code-mode runner, a server, requests and the quick start on Node 26.**
7. **The page names the output that isn't promised,** and claims that weren't true today are corrected: model calls as a reason to pick Cairn, "every fix" as something Rust lacks, and Deno and Bun as promised hosts.

## Why

- **The latest `0.1.x` stays the one that gets fixes,** with no second branch to keep.
- **It is what the ecosystem does.** npm and Cargo both take a `0.1.x` to be safe to move to, whatever is new in it.
- **Being strict about members now can be loosened later,** and the other way round can't.

## Consequences

- The database can ship as a `0.1.x`, if it breaks nothing.
- Whoever writes a commit decides whether an addition breaks: `CONTRIBUTING.md` lists the four that do.
- 0104's plan to run v0.1.0's corpus against every later `0.1.x` matters more now.

## Open

- **A program's own member winning over a new one of the library's** would let members into `0.1.x` too. It needs a design: which one is called has to be plain from the code.
- **Enums a library may add cases to,** as Rust marks `ErrorKind`. Wanted before `HttpError` needs one.
