# 0151: `cairn audit` says whether your code calls what has the flaw

- Status: accepted (v0); it adds to [0068](0068-lessons-from-javascript-and-python-security.md) and [0147](0147-getting-a-package.md)
- Date: 2026-12-31

## Context

`cairn audit` lists every package with a known flaw, the ones brought by another as well. Most such lists are long, and most of what is on them never runs. People learn to ignore them, and then ignore the one that mattered. Cairn already knows who calls what: `cairn why` follows a call from a binding up to the program, and a package can only be reached through an `extern` or a `using`.

## Options

1. **Leave out what isn't called.** The shortest list. But JavaScript that is loaded has run whatever stands at the top of its files, and an advisory doesn't say in a form a program can read which function is at fault.
2. **Ask for the functions at fault,** as Go's checker does. Its database has them, because people write them down for each flaw. npm's has none.
3. **Say it beside each flaw, and leave nothing out.**

## Decision

**The third.** Under each flaw there is a line, and what your code calls comes first:

| It says | When |
|---|---|
| `` your code calls it from `Pay` (src/pay.crn:6) `` | A binding to it is called by something that runs: the program's own statements lead there, or something `public` does |
| `only your tests call it` | Nothing but a test or an eval leads there |
| `nothing that runs calls it` | A function would, and nothing calls that function |
| `nothing in your code calls it` | No binding to it is called, or there is none |
| `whether your code calls it can't be said` | The code has errors, or can't be read; or it calls JavaScript of the project's own, whose imports nobody follows |

- **It never says that you are safe.** For JavaScript, the last three lines add that a run may load it all the same, and that what is at the top of its files runs then.
- **The exit code doesn't change.** A high or critical flaw ends with 1, called or not. What a build lets pass is for whoever runs it to say, and a tool that decided it from this would be wrong on the day the flaw is at the top of a file.
- **For what only another package needs,** it says who calls the one that brings it. A package that is pinned under two names is called through either.
- **For a package written in Cairn** it is any use of what the package offers, since all of it is there to be read.

## Why

It answers the first question that anybody has about such a list, and it answers it with a place to look at. A tool that said more would be believed.

## Consequences

- `cairn audit` reads the project's code, which it didn't before. Code with an error in it is no reason to stop: the flaws are listed as they were.
- The words may change in a `0.2.x`, as `cairn audit`'s always could ([what v0.2 promises](../promises.md)).

## Open

- **Which function has the flaw.** If npm's advisories ever say, the chain can end at that function.
- **`npm audit` for the JavaScript that JavaScript calls:** from the binding on, nothing here follows it.
