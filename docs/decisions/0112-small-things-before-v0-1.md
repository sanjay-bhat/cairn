# 0112: seven small things before v0.1

- Status: accepted (v0); what `Json.Write` makes of a number that JSON hasn't got is superseded, from `0.2` on, by [0141](0141-what-0-2-breaks.md)
- Date: 2026-12-24

## Context

A review of what v0.1 was missing left seven small gaps. None of them stops a release. Each is cheaper to close before v0.1.0 than after it, and the first and the last change what somebody can rely on. The maintainer accepted all seven on 24 December 2026.

## Decision

1. **A number JSON hasn't got is no argument for a tool.** `Tools.Add` wrote `NaN` and the infinities as `null`, as JavaScript does, so a refund of "zero divided by zero" reached the shop as a refund of nothing in particular. Now they are written as they are, which no reader of JSON takes. The runner says the call wasn't made, and any other host's `JSON.parse` fails. It holds wherever the number is: inside a list, or in a record's field. `Json.Write` still writes `null`, as every JavaScript program does: a program that writes a report may want that, and a tool's caller never does.
2. **`namespace Shop;` is C0129,** one error that says what Cairn has instead: a file's folder. It was three errors about unknown names. The same goes for `namespace Shop { ... }`, whose contents are still checked.
3. **What isn't there is said:** no files, no command-line arguments, no standard input, with what to do until there is ([Your own program](../your-own-program.md#what-a-program-cant-do-yet)).
4. **Where the downloads run is said** in the README.
5. **Building from source names a release and its lock file:** `cargo install --locked --git ... --tag v0.1.0 cairn`. Without a tag it built whatever `main` held.
6. **A security fix is announced** as a GitHub security advisory that names the versions and the npm package ([SECURITY.md](../../SECURITY.md)).
7. **`chore:` alone makes no stable release.** Dependabot's weekly update would have been a v0.1.x of its own, for every user to read about and nobody to have asked for. It goes out with the next release. An update that fixes a security problem is committed as `fix:`.

## Consequences

- A dependency's update can wait a while in `main` before anybody has it. The compiler's own dependencies are few, and the npm package has none.
- A program that counted on `null` for a tool's missing number has to leave the argument out instead.
