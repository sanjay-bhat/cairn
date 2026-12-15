# 0066: Twelve ideas from C++

- Status: accepted (v0); item 6 changed by [0067](0067-ideas-from-php-and-laravel.md), which makes it an error
- Date: 2026-12-07

## Context

The maintainer asked an independent research agent what qualities of C++ Cairn can adopt. Its report is kept as it was handed back, in [docs/research/2026-12-07-cpp.md](../research/2026-12-07-cpp.md), with a row for each proposal in [docs/research/README.md](../research/README.md). It knew what Cairn had already taken from C++ (default comparisons, 0050; `[Deprecated]`, 0055; `Map`, `AndThen` and `OrElse`; scoped buffers, 0023; contracts on the roadmap) and proposed twelve more, ranked, with a list of what it declined and five things in Cairn that C++'s experience says are mistakes.

Three of its claims about Cairn were checked against the compiler the day it came back, and each held:

- `[MaxLenght(3)]`, `[Rnage(0, 1)]` and `[Tol]` check with no errors and no warnings, so a misspelt schema limit is silently not there.
- `s.Trim();` and `s.ToUpper();` as statements get no warning, though strings never change and the call does nothing.
- A list grows inside its own `foreach`: adding to `[1, 2, 3]` in the loop prints `[1, 2, 3, 11, 12]`. And `"n = " + 5` compiles, which chapter 2's "numbers never convert implicitly" and an open question in the spec's README both stand against.

## Decision

Chosen by the project's owner: **all twelve are adopted**, each in the phase below. **Six small ones are built now, in Phase 4**, as one piece of work, because agents meet them today: the four high-confidence proposals the report ranked for Phase 4, and two of the mistakes it found.

### Built in Phase 4, now

1. **An attribute the compiler doesn't know is an error** (report item 1), with the nearest known names as the fix, as for an emoji's name (decision 0053). Every attribute the language has is in one table, and a new one is added there. `[Obsolete]`'s own error (C0255) stays, as the one with a fix that is certain.
2. **A result that changes nothing and is thrown away is a warning** (item 3): a statement that is only a call to a member that returns a new value and changes nothing, such as every member of `string`, `with`, and `Where`, `Select`, `Slice`, `Distinct`, `Zip`, `Map` and `AndThen`. `let _ =` drops one on purpose, as it does a `Result` (decision 0037). A dropped `Option` from anything else stays quiet, as 0037 says. **`[MustUse("why")]`** puts the same warning on a type or a function of the program's own, with the reason in the message.
3. **The order of evaluation is in the spec** (item 9): left to right; a member call's receiver before its arguments; in `a[i] = f()`, `a` and `i` before `f()`; in `x += f()`, `x` is read before `f()` runs. That is what the compiler already does, and what constants (`consts.rs`), replay and the fuzzer assume. A corpus program holds it.
4. **`MapErr` on `Result`** (item 10), the one member of `std::expected` Cairn hadn't taken: `LoadUser(id).MapErr(e => AppError.Store(e))?`. Added to `docs/stdlib.md` under decision 0051's rule.
5. **A list changed inside its own `foreach` is a warning** (the report's mistake 4): a loop over a list whose body calls `Add`, `InsertAt`, `RemoveAt`, `Clear` or `Sort` on that same list, named the same way. The loop still follows the list as decision 0018 says; the warning says it does, and suggests looping over a copy. A map's loop keeps its snapshot (decision 0020).
6. **`+` between a string and a number is a warning** (the report's mistake 2), with a certain fix that writes the interpolation (`"n = " + n` becomes `$"n = {n}"`). It still compiles, so no program stops building; this settles the spec README's open question in favour of interpolation.

Each gets its code, its row in `docs/errors.md`, a corpus program and a fix where the fix is certain.

### Adopted for later phases

7. **`Std.Time` without bare numbers** (item 2): every time in the library is a `Duration`, and the clock that never goes backwards and the wall clock give different types, so they can't be subtracted from each other. Milestone 6 builds `Std.Time`; its design, names included, is settled when that piece starts.
8. **Contracts at a trust boundary are always checked** (item 4): a `requires` on a `[Tool]` function or on a `public` function of a package is checked in release builds too, since a model or another package is the caller; a contract's condition may use no capability and assign nothing. This changes the roadmap's Phase 7 item, which said "checked in tests and debug builds".
9. **A warning for arguments that look swapped** (item 5): two values of the same type passed where their names match the other parameter's, as in `Transfer(to, from, cents)`, with a certain fix that names the arguments. Built in Phase 4 after its false alarms are counted on the corpus and the examples; if they are many, it waits for Phase 8's `[lints]`.
10. **Quantities** (item 6): a record of one number that implements a `Quantity` interface adds and subtracts with its own type, multiplies and divides by a number, and sorts, as `Tokens` and money need, with no general operator overloading (decision 0002). Phase 5, with budgets; it answers research proposal A-S9 and must agree with `decimal` (decision 0052).
11. **A chain of list calls built as one loop** (item 7): `people.Where(...).Select(...).First()` with no lists in between, when every lambda in it uses nothing and assigns nothing outside itself. Nothing a program writes changes. After decision 0064's server benchmark shows where time goes, or in Phase 8.
12. **`using` for any resource** (item 8): an interface whose `Dispose` runs at the end of the block on every way out, with a warning for one made in a block and neither disposed, returned nor stored. Phase 5 or 6, when the first such handle (a socket, a subscription) arrives.
13. **A suppression gives its reason** (item 11): `[Suppress("C0238", why: "...")]`, with Phase 8's `[lints]`; and the pull-request report (decision 0045) lists new suppressions and new `let _ =` drops of a `Result` beside new `Unwrap` sites, in Phase 4.
14. **Constants that are records, tuples, enum cases and lists** (item 12), before the roadmap's pure functions worked out while compiling: Phase 8, or with that work after v0.1.

### Not adopted here

What the report declined stays declined, for the reasons it gives. Its fifth mistake, a `using` buffer returned already freed with no warning, was already open in decision 0023; its row stays open for Phase 4.

## Why

- **Each of the six built now is a slip an agent makes today and the compiler doesn't mention.** A misspelt attribute removes a limit a product relies on; `name.Trim();` reads as if it changed `name`; a list grown in its own loop never ends; `"n = " + 5` is the one place a number turns into text without being asked. Each warning or error comes with a fix, so an agent that meets one is told what to write.
- **The order of evaluation is a promise already kept and never written.** Replay and constants rest on it.
- **C++ has spent decades on each of the later ones.** The lessons the report draws (time with its unit in its type; a check at a trust boundary that can't be switched off; an escape hatch that is narrow and visible) cost little to take now and a lot to retrofit.

## Consequences

- Phase 4 gains a piece of work beside milestone 6: an error and three warnings with codes of their own, `[MustUse]`, `MapErr`, a paragraph in chapter 1, and their corpus programs. It changes what `cairn check` says about existing programs: the corpus and the examples are checked for new warnings, and any they produce is fixed or blessed with the change.
- The roadmap's Phase 7 contracts item changes; Phases 5, 6 and 8 each gain an item.
- `docs/research/README.md` gains report C's rows, each linked here.

## Open

- The codes: given when each is built, outside C0270 onwards, which the bindings use.
- Whether a thrown-away pure result should one day be an error rather than a warning.
- Report C's sources that the agent took from search results or memory are read before the item that rests on them is built.
