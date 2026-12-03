# 0035: One answer on what never finishes, and on open types

- Status: accepted (v0)
- Date: 2026-12-03

## Context

The compiler's first promise is that a program with no errors builds (decision 0034). The fuzzer, run at full size (60,000 changed programs a seed), kept finding programs that broke it, and four rounds of fixing what each round found did not converge: 9 kinds of break, then about 15, then 6, then 3, and still 4 on new seeds. Two further rounds made things worse and were set aside.

Nearly every break came from two questions the compiler answered in two places, with rules written separately:

- **Does this code stop before it produces a value?** `todo()`, `panic(...)`, `return`, `break` and an endless loop never finish, and neither does anything that needs their value first: `[1, todo(), 3]`, `F(return)`. The checker worked this out from types and some forty special cases; the builder worked it out again from the shape of the code.
- **Is every type fully known?** `[]` is a list of what, `None` an Option of what. The checker complained only at certain uses (printing, asking for a member, a statement on its own); the builder refused any value whose type had a gap, wherever it stood.

Wherever the two disagreed, a program checked and then didn't build. Each fix made them agree on one more shape.

## Options

**A. Keep fixing each shape.** No design cost. Four rounds say it doesn't end.

**B. The checker decides both, once, and the builder reads the answer.** More work in the middle of the compiler, and some unusual programs that checked before now get an error asking for a type.

**C. Refuse a `todo()` whose type isn't written.** Much simpler. But `let path = todo();` is what an outline written top-down is made of, and decision 0031 accepts it for that reason; and it does nothing for `panic` and `return` inside a value.

## Decision

**B.**

### What never finishes

Once a file has been checked, one pass (`check/settle.rs`) marks every expression that never finishes. An expression never finishes when:

- its type is `never`: `panic("x")`, `return`, `break`, an endless loop. (A type that only mentions `never` is not enough: a function that returns `T?` can be called with `T` unknown and still return.)
- it is a `todo()` that nothing gives a type;
- it reads a name whose value never arrived;
- a part of it that always runs never finishes: an argument, an operand, an item of a list, the condition of an `if`, what a `match` looks at, the first statement of a `for`. The right-hand side of `&&`, `||` and `??` runs only sometimes, and doesn't count;
- every way through it ends so: both branches of an `if`, every arm of a `match`, or a statement of a block.

The builder reads the mark (`Types::diverges`): its own two functions for the question are gone, and a block ends where the mark says. For such an expression it builds the parts that run before the one that never finishes, then stops. One thing the mark can't say is left to the builder: in a generic function, a call of a `Func<T>` never finishes in the copy made for a `T` that is `never`, and only the builder makes copies. (The helpers for lists, maps and strings still stop when a part they just built turned out never to finish; that is the builder following its own output, not a second opinion.)

**"Never finishes" is a mark, not a type.** `(panic("x"), 2)` keeps the type of a tuple and is also marked. The first attempt at this decision gave the unfinished value the type `never` instead; that lost the types of the names declared beside it, and `never` would have had to be taught to each of the forty places that let an unknown type pass.

**A name whose value never arrives.** After `let x = todo();`, or `let (a, b) = (panic("x"), 2);`, reading `x` or `a` never finishes. What uses the name is let pass, as decision 0031 already said for a hole, because none of it runs. This holds for a top-level `let` read from a function, and for the variable of a `for`.

### Open types

After that, and only in a file with no errors so far, the same pass looks at every value the program would make. A value takes what the code around it says. The checker notes what each place wants as it goes (`wants`): the type written on a `let`, a parameter once the call's type parameters are settled, the other side of `==`, what the other `return`s of a lambda give, and what a built-in method has to give for the type its result is wanted as. The pass adds what follows from the shape of the code: a branch takes the type the branches agree on, an item the type of its list, what `Some(...)` wraps the inside of the whole, the left of `??` an Option of the right. If its type still has a gap, that is an error where the value is written:

```
error[C0234]: can't tell the full type of this value: it's `List<_>`
 --> step.crn:4:18
  |
4 |         false => [],
  |                  ^^ nothing here says the rest
  = note: give it a type first, as in `let xs: List<int> = [];`
```

Three things are left alone:

- **Code that never runs**: what follows the part that never finishes, inside an expression, a block, or the top-level statements.
- **A name**: its type was settled, or complained about, where it was declared.
- **A value with a part from a later phase's module** (`(1, Http.Get(url))`): the builder says which phase brings it.

It runs only when there are no other errors because an open type is often the result of one, and saying both would say the same thing twice.

### A type parameter can't be worked out to be `never`

`Try(false, () => panic("boom"))` says nothing about `T` except that no value of it ever arrives. A copy of `Try` made for that has nothing to put in its fields and lists, and some such programs built and others didn't. It is an error now, at the call (C0234), and the fix is to write the type: `Try<int>(false, () => panic("boom"))`. The standard library's own methods already refused a function that never returns (C0204).

### What doesn't change

Decision 0031 stands as written: a hole has the type wanted where it stands, an untyped hole is accepted, and the three places that need the type written (a top-level `let` of a bare hole, a pattern, a lambda whose result is only a hole) still do. The checks that complain about an open type at a particular use stay, because they point at the use.

## Why

- **One answer can't disagree with itself.** The fuzzer finds disagreements; this removes the second opinion.
- **A mark, because the type is still wanted.** The names beside a value that never arrives, and the code that reads them, are checked with the types they have.
- **After checking, not during it**, because a function can read a top-level name declared below it, and whether that name ever gets a value isn't known until the whole file has been read.
- **An error for what can't be built, where it is written.** "Give it a type" at the `[]` is something an agent can act on. A refusal from the builder with no errors from the checker is not.

## Consequences

- Some programs that checked and didn't build now have an error instead. None of the repository's examples, corpus or benchmarks needed changing.
- Two kinds of program that built before are errors now, on purpose: a type parameter worked out to be `never`, and a name declared from a value that never arrives is no longer of type `never` (so `a + 1` after `let (a, b) = (panic("x"), 2);` passes, where it used to be "can't apply `+` to `never` and `int`").
- The independent review of the first version found it wrong in both directions: a call that finishes marked as never finishing, and fourteen ordinary programs refused because the pass didn't know every way code says a type. Both are fixed and in the corpus (`run/open-types-filled`, `run/never-arrives-uses`, `errors/C0234-never-type-argument`). The pass is only as good as its list of ways; a missing one shows as an error asking for a type the code already says.
- The builder's own rules for the question are gone (`bare_never`, `cut_short` read the mark); a value of open type reaching it is now a bug in the checker.
- A new way of making a value in the language has to say, in `settle.rs`, what its parts are wanted as, and in `walk::operands`, which of its parts always run.
- The fuzzer's `fuzz` workflow goes back on its daily timer once several full-size rounds in a row are clean. Two were (seventeen seeds of 60,000, none with a break), and it is daily from this change on.

## Open

- Whether the three places of decision 0031 still need the type written, now that a name can stand for a value that never arrives.
- A generic function of the program's own takes nothing from the type its result is wanted as: `let a: List<int> = Empty();` asks for `Empty<int>()`. The built-in methods do.
- The checker's own rule for `let x = [];` still fires in code that never runs.
