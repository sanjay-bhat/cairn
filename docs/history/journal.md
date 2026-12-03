# Journal

A running record of what was done and why, newest last, written as the work happens. The
decision records (`docs/decisions/`) say what was decided; this says how it got there:
what was tried, what failed, and what changed the plan. The history pages on the site are
written from it.

Each entry: the date, what was being attempted, what happened, and what was decided.

## 2026-12-02: the fuzzer is run at full size, and doesn't come back clean

- **Attempt.** After M8 merged (0.0.32), the fuzzer was run at 60,000 programs a seed, eight
  seeds a round, to get it clean enough to run every day.
- **What happened.** Four rounds of fixing what each found: 9 kinds of break, then about
  15, then 6, then 3. Each fix made the checker and the builder agree on one more shape of
  program; the next round found another shape. Two further rounds tried to make a `todo()`
  or `panic` inside a tuple, an argument or a pattern stop the code around it by changing
  the value's type to `never`. They fixed some programs and broke others (names declared
  beside the value lost their types), and went from 4 of 8 clean seeds to 0 of 8.
- **Decided.** Stop patching. Keep rounds five and six on a side branch
  (`fuzz-rounds-5-6`), ship the four converging rounds (pull request 29, 0.0.33), leave
  the daily timer off, and design the fix properly.
- **Also found.** An internal compiler error that was already on `main`: `Total<int>()`
  on a method that takes no type arguments. Fixed in the same pull request.

## 2026-12-02: why patching didn't converge, and the design chosen

- **The cause.** The compiler answered two questions in two places, with rules written
  separately: "does this code stop before producing a value?" and "is every type fully
  known?". The checker used about 43 special-case calls; the builder worked both out
  again from the shape of the code. Every disagreement was a program that checks and then
  doesn't build.
- **Options put to the maintainer.** (A) keep patching; (B) the checker decides both, once,
  and the builder reads the answer; (C) refuse any `todo()` whose type isn't written.
- **Decided: B.** C is simpler but breaks "a hole fits anywhere", which is what lets an
  agent outline a program top-down (decision 0031).

## 2026-12-02 and 03: building option B

- **First attempt: give an untyped `todo()` the type `never`.** Six corpus programs broke at
  once, with messages like "can't apply `+` to `never` and `int`". The checker lets an
  unknown type pass in more than forty places, and `never` would have had to be taught to
  each of them: the same patch-by-patch work as before, in a new spot.
- **Changed course: "never finishes" is a mark, not a type.** An untyped hole keeps the
  unknown type every check already lets pass, and is marked as never finishing. The mark
  spreads by one rule (an expression never finishes if a part of it that always runs
  never finishes, or every way through it ends so), and to names: `let x = todo();`
  makes every read of `x` never finish.
- **The mark is worked out in one pass after checking** (`check/settle.rs`), not while
  checking, because a function can read a top-level name declared below it. The builder's
  own two functions for the question (`bare_never`, `cut_short`) now just read the mark.
- **Result of the mark alone** (round on seeds 301 to 308, before the second half existed):
  4 of 8 seeds clean and two kinds of break left, both about names: a top-level tuple
  declared from a value that never arrives, and the variable of a `for` declared from
  one. Both fixed by the same rule (reading such a name never finishes) in the builder.
- **Second half: open types are reported once, at the end of checking.** A pass walks
  every value the program would make, gives each what the code around it says (the other
  branch, the list's item type, the parameter, the other side of `==`), and reports what
  is still open. Seven of about 190 valid programs tripped the first version, for three
  reasons, each a real rule the pass was missing: a part from a later phase's module, an
  argument whose type the call settles afterwards, and code after a top-level statement
  that never finishes. With those three rules the sweep is clean.
- **It runs only when there are no other errors.** An open type is often the result of
  another mistake, and the existing corpus of error messages stayed exactly as it was.
- **Not built, and said so**: refusing a type argument worked out to be `never`. It is
  listed as open in decision 0035.
- **Round with both halves (seeds 401 to 408): 6 of 8 clean**, the best so far, with two
  single breaks. Neither was about holes. One was a record whose field had the name of
  a method its interface has (the checker and the builder each picked a different
  `Hello`): now an error, C0229. The other was an open type excused by mistake, because
  a lambda's untyped parameter looked like a value from a later phase's module.
- **The four shapes left over from the patching rounds** were fixed in the same pass, as
  ordinary errors: assigning to a name that isn't a variable (`None = None;`), `match`
  on `void`, and the builder now names the real reason for `text[0][1] = x` (indexing a
  string, a known gap).
- **Next round (seeds 501 to 508, plus the two that had failed): 9 of 10 clean.** The one
  break came from a regression program added an hour earlier: the fuzzer changed it
  into a call of a name whose value never arrived (`first("x")`), which nothing had
  covered. Fixed: calling such a name never finishes.
- **An independent reviewer** (a fresh agent, told only what the change claims) was set
  to break it while a confirmation round ran.
