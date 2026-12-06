# 0050: Tuples, records and enums sort themselves, field by field

- Status: accepted (v0)
- Date: 2026-12-06

## Context

`Sort()`, `Min()`, `Max()`, the keys of `SortBy`, `MinBy` and `MaxBy`, and `<` work on numbers and strings. `Sort()` also works on a type that declares `CompareTo`. Anything else is C0229 or C0204: a list of `(score, title)` pairs can't be sorted without writing a key that is itself a number or a string, and a list of records can't be sorted at all without a `CompareTo` written by hand.

Decision 0033 accepted, from C++'s default comparisons, that tuples, records and enums be put in order field by field. Milestone 3 builds it, and this record says how.

Equality already works this way: two records are equal when their fields are (decision 0015), with no word written to ask for it.

## Options

1. **Automatic, field by field.** A tuple, record or enum whose parts all sort can be sorted, compared with `<`, and used in `Min` and `Max`, comparing its fields in the order they are declared. Like equality. Cost: moving a record's fields changes how it sorts, with nothing else changed.
2. **Opt in with `: Ordered`.** Tuples sort; a record or an enum sorts only if it says so. Rust's `#[derive(PartialOrd)]` and C++'s `= default` are opt-in. Explicit, and one more word for a model to remember.
3. **Tuples only.** A record sorts by a key written out: `picks.SortBy(p => (p.Score, p.Title))`. The smallest change; `Sort()` on a list of records stays an error.

## Decision

Option 1, chosen by the maintainer.

### What sorts

A type **sorts** when it is:

- a number, a `string` or a `bool` (`false` before `true`);
- a tuple, a record or an enum whose fields all sort, including `Option<T>` and `Result<T, E>`;
- any type that declares `CompareTo`, which is then its order.

A class, a list, a map, a set, a buffer, an interface's value and a function don't, unless they declare `CompareTo`. A recursive enum sorts if its fields do, counting itself as one that does.

### The order

- **A tuple or record**: its first field, then on a tie its second, and so on, in the order they are declared.
- **An enum**: the case that comes first in the declaration comes first; two values of one case go by their fields. `Some(x)` comes before `None` and `Ok(x)` before `Err(e)`, because that is the order they are declared in: a list of `int?` sorted ascending ends with its `None`s, as Postgres puts `NULL` last.
- **Numbers** as a sort already ordered them: a NaN counts as the largest, and equal to itself; `-0.0` and `0.0` are equal. That is the order of a sort, of `Min` and `Max`, of `CompareTo`, and of a number inside a tuple, record or enum. `<` between two numbers on their own stays the machine's, where a NaN is neither smaller nor larger. **Strings** by their UTF-16 units (decision 0042), which is the host's own order.
- **A type that declares `CompareTo`** is ordered by it wherever it is a field.

The order agrees with `==`: two values compare as equal exactly when they are equal, NaN apart.

### Where it is used

- `Sort()`, `Min()`, `Max()`, and the keys of `SortBy`, `MinBy` and `MaxBy`.
- `<`, `<=`, `>` and `>=` between two values of one type that sorts.
- `a.CompareTo(b)`, a negative number, zero or a positive one, on any type that sorts.
- A `where T : Comparable` bound is met by any type that sorts.

A type that doesn't sort is C0229 at `Sort()` and C0204 at `<`, as today, and the message names the field that doesn't: "`Pick` can't be put in order: its field `Poster` is a `Bytes`".

## Why

- **It is what `==` already does.** A record that is compared field by field but can't be sorted that way is a surprise, and a model writing `picks.Sort()` expects it to work, as it does in Python and in C#'s tuples.
- **The cost is visible.** Moving fields changes the order, and also the printed interface (decision 0040), so the change shows in the diff of a pull request that makes it.
- **No new word.** `: Ordered` would be one more thing to remember, for a safety the interface's diff already gives.
- **`Some` before `None` follows from the rule**, rather than being an exception to it. A rule with one exception for `Option` would be harder to state than the result is to accept.

## Consequences

- C0229's and C0204's messages change: they name the field that doesn't sort.
- Code that wrote a key only to sort a tuple (`SortBy(p => p.Item1)` style) can drop it.
- The code generator makes one compare function for each type that is sorted, as it makes one for `==`.
- The checker's rule for `Comparable` bounds grows to match.

## Open

- Lists in order, element by element, as Python and Rust put them.
- Sorting descending without a key: `SortDescending()`, or `Sort(descending: true)`, with the standard library's list.
