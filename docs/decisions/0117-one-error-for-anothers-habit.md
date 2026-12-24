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

## Consequences

- The habits are about 5,900 lines of the compiler, tests aside, each a small piece in `syntax/habits/`. They are the part of the compiler that is safest to be wrong in: they only run on a program that is already refused.
- 27 programs of habits gave 93 errors and give 32. 1,188 programs that checked clean, from the project and from earlier tests, give exactly what they gave.
- Cairn still has no operators on bits, no exceptions and no `static void Main`. The errors say so.
