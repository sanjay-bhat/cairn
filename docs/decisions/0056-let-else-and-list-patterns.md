# 0056: `let ... else`, and list patterns whose `..` binds nothing

- Status: accepted (v0)
- Date: 2026-12-06

## Context

Decision 0052 adopted two proposals from the second research (B-S3 and B-S4), to be decided in a record before milestone 5 and built with milestone 4:

- **A guard that binds.** Models write guard clauses all the time: look something up, leave if it isn't there, go on with it. Today that is a `match` or an `if (x is Some(v)) { ... }` that nests the rest of the function inside it.
- **List patterns.** Chapter 2's patterns had no list form, so code that takes a list apart by its shape (parsers, recursive functions) had to count and index by hand.

## Options and decision

**The guard.** The maintainer chose Rust's form.

| Option | Cost |
|---|---|
| C# 9's `is not`: `if (x is not Some(user)) return ...;` and `user` is bound after the `if` when its branch always leaves | Familiar to C# writers and models; the name is declared inside a negated test and used outside it, a scoping rule of its own |
| **Rust's `let ... else`** (chosen): `let Some(user) = x else { return ...; };` | Rust's syntax in a language that reads like C#; the name is declared where it starts to exist, and the `else` is checked to leave |
| Both | Two ways to write one thing |

**The rest of a list.** The maintainer chose `..` binding nothing.

| Option | Cost |
|---|---|
| `..rest` binds a copy, as C# 11's `.. var rest` does on an array | Recursing that way copies the list at every step, quadratic, with nothing in the code to show it |
| **`..` binds nothing** (chosen): `[first, ..]`, then `xs[1..]` | A recursive function is a little longer, and the copy is written where it happens |
| `..rest` is a view sharing the list | No copy, but a new type to design now |

## The rules

**`let ... else`**

```cairn
let Some(user) = users.Get(id) else {
    return Err(NotFound(id));
};
Send(user);
```

- `let` or `var`, a pattern, an optional type, `=`, a value, then `else` and a block. The pattern's names are bound after the statement, as a `let`'s are.
- **The `else` has to leave**: `return`, `break`, `continue`, or a call that never returns, such as `panic(...)`. One that can reach its end is C0256, since the names after it would have no value. It is checked before the pattern's names exist, so it can't use them.
- **A pattern that can't fail** makes the `else` dead: warning C0257, with a certain fix that removes it.
- A `let` without `else` whose pattern can fail stays C0226; its note now shows the `else`.

**List patterns**

```cairn
string Shape(List<string> xs) => match xs {
    [] => "empty",
    [only] => $"just {only}",
    [first, .., last] => $"{first} to {last}",
};
```

- `[]` matches an empty list, `[a, b]` a list of exactly two items, `[first, ..]` at least one, `[.., last]` at least one counted from the end, `[first, .., last]` at least two. Each item is a pattern, so `["a", ..]` and `[Some(x), ..]` test the items too.
- **`..` appears at most once** (C0124) and **binds nothing** (C0125, whose fix removes the name). The rest of the list is a slice, `xs[1..]`, which copies it where the code says so.
- List patterns work wherever patterns do: `match`, `is`, `let ... else`. A list pattern in a plain `let` can fail, so it is C0226 there.
- **Exhaustiveness** counts lengths: `match xs { [] => ..., [_] => ... }` is C0209, missing `[_, _, ..]`. A list is reduced to an empty case and a "first item, then the rest" case, which follows `[]`, `[a, b]` and `[first, ..]` exactly. Items after `..` are counted from the end, which that reduction can't follow, so a pattern like `[.., "z"]` covers nothing for certain and needs another arm for the lists it doesn't match; one like `[.., last]`, whose items after `..` can't fail, counts as "at least one".

## Why

- **The name exists where it is declared.** `let Some(user) = ... else` declares `user` in a statement of its own, read top to bottom; `is not` declares it inside a test that is false when the code goes on. The maintainer weighed the C# familiarity against that and chose the form whose scope needs no rule to explain.
- **No hidden cost.** A pattern that silently copies a list makes a natural recursive function quadratic. With `..` binding nothing, the copy is a slice the reader sees.
- **Errors that teach the form.** C0125 answers both Rust's `..rest` and C#'s `.. var rest`, and C0226's note shows `else`, so code written with another language's habits is told the Cairn way, as decision 0045 wants for other languages' names.

## Consequences

- The parser, the checker, exhaustiveness, the code generator and the formatter know both; so do the tree-sitter grammar and the editors' tests. The TextMate grammar needed nothing new.
- Errors C0124, C0125, C0256 and C0257 are new, each with a corpus program; C0209 shows a list's missing lengths.
- A program in `tests/corpus/run/` uses both, and its output is checked.
- Chapter 1 shows `let ... else` and lists both under "Differences from C#"; chapter 2 describes list patterns.

## Open

- A view of the rest of a list that doesn't copy, if recursion over lists turns out to matter more than a slice's cost.
- List patterns on strings and other sequences.
- Exhaustiveness that follows items counted from the end.
