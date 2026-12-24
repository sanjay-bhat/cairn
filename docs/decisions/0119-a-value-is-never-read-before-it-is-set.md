# 0119: A top-level value is never read before it is set

- Status: accepted (v0)
- Date: 2026-12-24

## Context

A program's `public` functions may read its top-level values, and the program's own statements give those their values:

```cairn
let Rate = 300;
public int Price(int hours) => hours * Rate;
```

JavaScript that calls `instantiate()` gets the functions before any statement has run, and `Price(2)` answered **0**. A list read that way was a null pointer. The Vite plugin did the same for `import { Price } from "./pricing.crn"`: it never ran the statements, though decision [0049](0049-npm-and-typescript.md) says an import is ready when they have finished. `cairn check` and `cairn test` both passed, since a test runs the statements first. A newcomer trying v0.1.0's candidate found it on 24 December 2026, and every release with npm's package has it.

A wrong number that nothing complains about is the worst thing this language could do to the program that called it.

## Options

- **Only fix the import.** `instantiate()` would still answer 0.
- **Have `instantiate()` run the statements.** A program's host may want its functions and not its work, one that serves would never return, and every host that calls `call("main")` today would run it twice.
- **Refuse at the call.** The host is told what to do, and a function that needs no such value works as it did.

## Decision

1. **An import runs the program's own statements first**, in a bundler, and is ready when they have finished. What they print goes to the console, and a panic in them fails the import. A program that serves is started and not imported, as 0049 says, so its statements don't run.
2. **A function called before a value it needs is set refuses**, with a `CairnHostError` that names the function, the value and what to do: `await call("main")`, once, first. It is never answered with a zero or a null pointer.
3. **What a function needs is worked out by the compiler**, from everything it can reach: what it calls, through an interface or a function value too. The host is told in the `cairn.exports` section (`reads`), and the program counts the `let`s it has got through (`cairn.set`). So a function that needs none of them can be called at once, and one that needs the first can be called while the program waits on the third.

## Consequences

- A module that has functions to offer and top-level values is a few bytes larger. One that has none of either is unchanged.
- The answer errs on the side of refusing: a function that reads the value only on a path this call wouldn't take is refused too.
- JavaScript that called a function early and took the 0 for an answer gets an error now.
- A constant such as `let Rate = 300` could be written into the code and need no statement, as a project's own files have it already (decision [0039](0039-modules-and-projects.md)). That is worth doing later and changes no answer.
