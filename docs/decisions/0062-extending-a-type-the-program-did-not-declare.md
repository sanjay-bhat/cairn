# 0062: `extend` on a type the program didn't declare

- Status: accepted (v0)
- Date: 2026-12-07

## Context

The grammar has always let `extend` name any type: `extend int { ... }`, `extend List<int> { ... }`. Since Phase 2 the checker read the bodies of such a block and nothing else. Its members were "not visible to callers yet" (Phase 2's known gaps), and so that a call to one wasn't an error, one such block anywhere made the checker stop asking whether a member of any standard type existed. The build refused every call (C0301).

Building the `uses` check (decision 0061) made that worse than untidy: a call the checker doesn't resolve is charged nothing, so a method that reads a database could be called from a function that declares nothing. Decision 0061 first recorded it as a gap, held by a corpus program. The fuzzer then broke the promise "a program with no errors builds" from that very program (seed 28): `3.Via(...)`, with `Via` deleted from the block, passed the check.

The fix is to build what the grammar promised. What follows is the builder's to decide: it settles what the spec left unsaid, and takes the stricter reading where there were two.

## Decision

- **An `extend` block for a type the program didn't declare adds its methods and properties to that type.** `extend int { int Twice() => this * 2; }` makes `3.Twice()` a call like any other: its arguments are checked, named and default ones work, it may be generic, `async` or `static` (`int.Zero()`), and it compiles. Any type can be named: a number, `bool`, `string`, a list, a map, an optional (`extend int?`), a tuple.
- **The type is the one written, exactly.** `extend List<int>` adds to `List<int>` and not to `List<string>`. A block has no type parameters of its own, so there is no `extend List<T>`; a generic function does that work.
- **A block adds members and can't replace one.** A member the language already gives the type (`ToString`, `Count` on a list, `Unwrap` on an optional) is C0211 in such a block, as a second declaration is. A call always reaches the language's own.
- **Nothing else gets softer.** A member neither the language nor a block gives is C0203, with or without `extend` blocks in the program.
- **The `uses` check holds these methods to their clauses** like any method: a call needs what the method declares, and a function parameter with no clause is borrowed.
- **Inside such a block, another of its members is reached through `this`**: `this.Twice()`. The bare name is C0202, and the fix writes `this.`. (In an `extend` of the program's own type the bare name works, as it does in the type itself.)
- **A block's interfaces are still not implemented for such a type.** `extend int : Display` adds the methods; `int` is not a `Display` for a bound or an interface value (C0229, C0204, as before). That waits for numbers, strings and lists as interface values (Phase 2's known gaps).
- **A method used as a value** (`let f = 3.Twice;`) checks and isn't compiled yet, as for every method (C0301).

## Why

- **The gap was a soundness hole in a security check**, and the honest ways to close it were two: refuse `extend` on these types, or resolve it. The grammar, chapter 1 and the bodies already being checked all say the feature exists, and the code generator's methods were already keyed by type, so resolving it was the smaller lie to stop telling.
- **Exact types** keep the lookup a comparison. `extend List<T>` needs a block with type parameters, which is syntax nobody has asked for.
- **No replacing** is the stricter choice, and the safe one: `ToString` and `CompareTo` are called by the language itself (decision 0061), and a program that could change what `3.ToString()` means for every file would be a surprise at a distance.
- **`this.` for a sibling** is a limit of the build and not a design: the checker finds a bare name's type by the name of the type it is in, and these types have none. The fix makes it one keystroke.

## Consequences

- Chapter 1 says what `extend` does for a type the program didn't declare.
- `docs/errors.md`: C0211 and C0202 gain a case each.
- Corpus: `run/extend-standard-types.crn`, `errors/C0203-extend-no-member.crn`, `errors/C0211-extend-has-member.crn`, `errors/C0202-extend-sibling.crn`, and `errors/C0261-uses-through-extend.crn`, which was decision 0061's gap in `valid/` and is now an error.
- Decision 0061's gap about `extend` is closed. Phase 2's known gap narrows to interfaces.

## Open

- Bare names for siblings inside such a block.
- Interfaces for these types, with numbers, strings and lists as interface values.
