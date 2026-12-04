# 0041: Questions and promises: how a library function fails, and how the v0.1 list is set

- Status: accepted (v0)
- Date: 2026-12-04

## Context

Cairn has no exceptions. A function that can't do what it was asked either returns an `Option` or a `Result`, or panics. The standard library grew example by example (decisions 0018, 0020, 0021), and which of the two a function does was decided each time: `list[i]` panics, `list.First()` returns an Option, `map[key]` panics, `map.Get(key)` returns an Option, `list.Insert(i, x)` panics. Each choice has a reason. No rule says them all, so a model has to guess, and a wrong guess is a crash at run time.

Decision 0033 asked for two things in Phase 4: one naming rule, so that from a function's name alone it is clear how it fails; and the v0.1 standard library written down as one surface, set by an application the project builds in Cairn for itself.

## Options

1. **Questions and promises.** A named function returns an Option or a Result when it can fail. Only a short, closed list panics, and each item on it can be seen where it is written.
2. **Plain names panic, `OrNone` asks** (C#, Kotlin): `First()` panics on an empty list, `FirstOrNone()` returns an Option. It matches C# habit exactly. But the shortest name becomes the unsafe one, which is the one a model reaches for, and it reverses decisions 0018 and 0021: every existing program changes.
3. **No named function panics.** Only operators do; `RemoveAt` and `Slice` return a Result. The purest rule, and it buries ordinary code in `?` and `Unwrap()`, which decision 0018 rejected for `list[i]` on the same grounds.

## Decision

Option 1, chosen by the maintainer.

### The rule

**A question returns an `Option` or a `Result`, and never panics.** Anything that looks for what may not be there, or reads what may not be valid, is a question: `First`, `Last`, `Find`, `IndexOf`, `Get`, `Parse`, `MaxBy`, `Min`, `RemoveLast`. Its return type says so.

**A promise panics when it is broken, and there are four kinds, each visible where it is written:**

| Promise | Written as | Panics when |
|---|---|---|
| A position | `x[i]`, `x[a..b]`, a name ending in `At` (`RemoveAt`, `InsertAt`, `CodeAt`), `Slice` | The index or range is out of bounds, or the key isn't there |
| Arithmetic | `+` `-` `*` `/` `%` on whole numbers, and a conversion such as `int(x)` | It overflows, divides by zero, or doesn't fit |
| `Unwrap` | `value.Unwrap()` | There is no value |
| Saying so | `Assert`, `panic`, `todo` | Always their job |

**Nothing else in the standard library panics.** A bad argument that has a harmless answer gets it: `"ab".Repeat(-1)` is `""`, and `xs.Take(100)` is all of a shorter `xs`. One that has none makes the function a question.

**Every position has its question beside it: `Get`.** `x[k]` promises the element is there. `x.Get(k)` asks, and returns an Option. That holds for every type with brackets: `Map` has it today, and `List`, `string`, `Deque`, `Bytes` and `Buffer` gain it.

`Unwrap`'s questions are the language's own: `??`, `?`, `match` and `is`. A panic with a reason is `value ?? panic("the config was loaded at start")`; there is no `Expect`.

### What changes in today's library

| Member | Today | Under the rule |
|---|---|---|
| `list.Insert(i, x)` | Panics out of range | Renamed `InsertAt(i, x)`. `Insert` gets a fix to it |
| `list.Get(i)`, `text.Get(i)`, and on `Deque`, `Bytes`, `Buffer` | Not there | Added: the question for `[i]` |
| `Sort()`, `SortBy(f)` when `f` changes the list | Panics: "the list changed while it was being sorted" | Sorts what the list held when the sort began. No panic |
| `buffer.CopyFrom(other)` when `other` is longer | Panics | Becomes a question. Its exact shape is settled with the list |
| Everything else in decisions 0018, 0020, 0021 and 0022 | | Already fits: stays as it is |

The fixes the compiler already offers for C# habits (`FirstOrDefault` to `First`, `Length` to `Count`) grow to cover this rule: `ElementAt(i)` to `[i]`, `TryGetValue` to `Get`, `Insert` to `InsertAt`.

### Held by a test

Each member in the checker's table (`check/stdlib.rs`) is marked a question, a promise, or neither. A test fails when:

- a member that returns an Option or a Result isn't marked a question;
- a member marked a promise isn't an index, a range, a name ending in `At`, `Slice` or `Unwrap`;
- the written list and the table disagree.

So the rule can't be broken by adding a member in a hurry.

### How the v0.1 list is set

1. **The application goes first.** The maintainer's film recommendation engine (decision 0033's first choice), its plain recommender, is written in Cairn as a project of several files, and checked against the answers of one of its existing versions.
2. **What it reaches for is written down** in `docs/stdlib.md`: each member's signature, whether it is a question or a promise, and whether it is built or which phase brings it.
3. **Two more sources are added to it:** what the model benchmark's failed answers reached for (a C0203 on a library name), and the members already accepted onto the roadmap: `GroupBy`, `Zip`, `Distinct`, `Chunk`, `Partition`, `CountBy` and `SelectMany` on lists; `Map`, `AndThen` and `OrElse` on `Option` and `Result`.
4. **The list is reviewed as one surface**, against this rule and against C#'s names, and accepted in a decision record of its own.
5. **After that, the list changes by changing the list.** A member that isn't on it isn't added in passing.

## Why

- **"Your model writes" (decision 0032).** One rule a primer can state in a paragraph replaces a table a model has to remember.
- **"Your product can safely run."** What can crash a program is a closed list that can be searched for: brackets, `At`, `Unwrap`, arithmetic. A reviewer of an agent's tool, or Phase 6's panic boundary for tools, knows where to look.
- **The safe form is the short, named one.** A model that writes the first name it thinks of gets an Option, and the type checker makes it deal with `None`. The unsafe forms are marked: by brackets, by `At`, by the word `Unwrap`.
- **It keeps what was decided.** Decisions 0018, 0020 and 0021 already made questions of `First`, `Get` and `Parse`. The rule says why, and one rename and two small changes bring the rest into line. Those two were found by listing every panic the compiled library can raise today.
- **`At` and not a new suffix**, because C# already names positions that way (`RemoveAt`, `ElementAt`), so most of the rule is a habit models have.
- **Rust is the precedent** for brackets against `get`: an index that panics beside a `get` that returns an Option.
- **The application decides the list**, because a library designed from a list of nice things grows the wrong way. One real program, and what models actually reach for, are evidence.

## Consequences

- Spec chapter 2 states the rule.
- `docs/stdlib.md` and the test come with the library milestone of Phase 4 (`docs/phase-4.md`), with the rename and the `Get` members.
- The model benchmark's primer gains the rule in a paragraph when the library milestone lands.
- Existing programs that call `Insert` get the fix; the corpus and the benchmark tasks are updated with the rename.

## Open

- Whether the application's Cairn version lives in this repository (`apps/films/` is proposed, so that CI runs it) or beside its other versions.
- Arithmetic that asks (`Math.CheckedAdd` returning an Option), decided with the list.
- Arguments with no harmless answer and no natural question, such as `Chunk(0)`: the list names each one and what it gives.
- Whether the film recommendation engine stays the application, confirmed or replaced before Phase 4 ends (decision 0033).
