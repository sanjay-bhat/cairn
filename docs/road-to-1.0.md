# The road to 1.0

Where Cairn is on the way to a version that doesn't break your programs. [Decision 0138](decisions/0138-the-road-to-1-0.md) has the reasons; this page is kept up to date. There is no date on it, on purpose.

## The order

| | Step | Where it stands |
|---|---|---|
| 1 | Finish [Phase 7](phase-7.md): files, traces, evals and a real application | Now. Both closing reviews are in: [68 of 100](audits/phase-7-readiness.md), and [what the audit found](audits/phase-7-security.md) is fixed. What is left is that its maintainer uses the film shop |
| 2 | `0.2`: everything that has to break, in one release | The list is below |
| 3 | Packages, their rules first, and people outside the project using Cairn | Not begun |
| 4 | [Dolmen](decisions/0130-phase-9-is-dolmen.md), the framework, then `0.3` with what it shows to be wrong | Not begun |
| 5 | Two weeks in which nothing breaks, then `1.0` | |
| 6 | Apps for phones and TVs | After 1.0 |

## What is settled before 1.0

| | Today |
|---|---|
| The library can grow without breaking a program that added a member of the same name | No: a new method on `List` would stop such a program from building (C0211), so new methods wait for `0.2` |
| Nothing is accepted and then ignored | No: see the list |
| Packages have their rules, and can say that an enum may grow | No: Phase 8 |
| A way to change the language later (an edition), or a decision that there is none | No |
| Every push builds older releases' programs, and they do what they did | Yes, since 29 December 2026: `scripts/test-older-programs.mjs` tries the corpus, the examples, the film app and the guides' code as each `0.1.x` had them |
| Two security audits in a row find no new High | Not yet |

## What `0.2` has to break

Each was checked on 29 December 2026, by running it or in the spec. Add to the list when something turns up; what a `0.1.x` can fix without breaking a program doesn't belong on it.

- **The standard interfaces are taken at their word.** A record or a class with a `public Equals` of its own builds, and `==` never calls it. A class that is `Hashable` still can't be a key of a `Map`, and no `foreach` goes over one that is `Iterable`. An empty class may say that it is any of them, or `Comparable`. Each has to work or be refused.
- **A `ToString` without `public` counts when it is called and not when the value is printed,** so `p.ToString()` and `$"{p}"` differ. The compiler warns of it (C0322, [0139](decisions/0139-a-tostring-that-printing-doesnt-use.md)), and `0.2` has to make the two agree, or refuse it. A `CompareTo` without `public` does count. And a record that holds a function can't be printed, unless it has a `ToString`, even one that printing doesn't use.
- **`extend string : Anything { }` builds** when there is no interface called `Anything`.
- **`Db.Write` includes reading, and `Fs.Write` doesn't.** One word, two meanings.
- **`Json.Write` writes a `double` that isn't a number as `null`,** and `Json.Read<double>` then refuses it.
- **Type arguments that do nothing are a warning** (C0318, `xs.Contains<string>(2)`), and should be an error.
- **The library's enums that aren't errors, and its records, can't gain a case or a field.** Whoever uses one has to be told which may grow, as is done for errors ([0110](decisions/0110-the-librarys-errors-may-grow.md)).
