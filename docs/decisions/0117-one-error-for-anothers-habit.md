# 0117: A habit from another language gets one error, which says what Cairn has

- Status: accepted (v0)
- Date: 2026-12-24

## Context

A newcomer who knew TypeScript tried v0.0.68 and wrote a ternary, `throw`, `const`, `switch`, a template string and `for...of`, as anyone would. Of twelve habits, one had a message that was enough to put it right. `switch` alone gave eleven errors, and none of them said `match`. Models write the same habits, and each round of wrong errors costs them another try.

## Decision

1. **C0130: something written as another language writes it.** One error for the whole thing, which says what Cairn has instead. The code after it is still read and checked, and what can't be known about the habit's value stays silent.
2. **A fix where the rewrite is mechanical**, offered as certain only when it can't mean anything else.
3. **A habit is recognised only where its words can't be a Cairn program.** `switch`, `import`, `of` and `function` are still names anyone may use.
4. A code that already says it keeps saying it: `new` (C0112), `null` (C0113), a cast (C0117).

## What a reviewer and a newcomer changed (24 December 2026)

`cairn fix` applies a certain fix without asking, and several of ours were wrong. `xs.pop(-1)` became `xs.RemoveAt(-1)`, which stops the program; `!int.TryParse(s, out var n)` became something that doesn't compile; a `foreach` over a string gave an emoji in two halves. So item 2 has a test now, and is held to it:

- **A fix is certain only if the rewritten program builds and does what the first one would have done where it comes from**, wherever the habit stands: negated, in an argument, as a statement and as a value, with a shadowed name, on a string, on an option. `crates/cairn-compiler/tests/habit_fixes.rs` puts each habit in those places, applies its certain fixes, builds and runs what is left, and lists the habits whose fix is only ever a guess.
- **"Where it comes from" is C#, JavaScript, Python and Rust.** How a value prints isn't counted (`True` and `true`), nor is a program that would have ended in an exception.
- **A guess says what to check.** `s.len()` is offered `Length` with a note that it counts UTF-16 units, where Python counts characters and Rust bytes.
- **`$"hi ${name}"` is a warning (C0131).** The program is right Cairn and prints a `$` nobody wanted. A `$` before a hole is also how a price is written, so it is said only of a plain name for a `string` that isn't called what an amount is and wasn't made as text in the file. A string that holds an amount under another name is warned of too, and `{"$"}` before the hole says it is meant.
- **What Node has of its own is reached through a file of yours.** The errors for `import` used to give an `extern` for `node:fs` that checked and could not run. They give the way of `docs/your-own-program.md` now, and `cairn run` says how to hand a `node:` module over.

## Consequences

- The habits are about 5,900 lines of the compiler, tests aside, each a small piece in `syntax/habits/`. They are the part of the compiler that is safest to be wrong in: they only run on a program that is already refused.
- 27 programs of habits gave 93 errors and give 32. 1,188 programs that checked clean, from the project and from earlier tests, give exactly what they gave.
- Cairn still has no operators on bits, no exceptions and no `static void Main`. The errors say so.
