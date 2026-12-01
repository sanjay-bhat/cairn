# 0018: The first standard library: what lists and strings can do, and how numbers format

- Status: accepted (v0)
- Date: 2026-11-30

## Context

The spec used `List` and `string` members in passing (`items.First()`, `s.Slice(0..1)`, `{price:F2}`) but never listed them, and the checker accepted any member name on either type. Phase 2 milestone 3 compiles lists and strings, so the members have to be written down: the checker needs them to reject a misspelt name, and the compiler needs to know what to build.

## Decision

**`List<T>`** is a growable list, held by reference: passing one to a function passes the same list.

| Member | Result | Notes |
|---|---|---|
| `Count`, `IsEmpty` | `int`, `bool` | Properties |
| `list[i]`, `list[i] = x` | `T` | Panics when `i` is out of range |
| `list[a..b]`, `Slice(a..b)` | `List<T>` | A new list; the range can be open (`1..`, `..3`) or inclusive (`0..=2`). Panics when out of range |
| `Add(x)`, `Insert(i, x)` | `void` | |
| `RemoveAt(i)` | `T` | Panics when `i` is out of range |
| `RemoveLast()`, `First()`, `Last()` | `T?` | `None` on an empty list |
| `Contains(x)`, `IndexOf(x)` | `bool`, `int?` | Compare with `==` |
| `Clear()`, `Reverse()` | `void` | In place |
| `Indexed()` | `List<(int, T)>` | For `foreach ((i, x) in list.Indexed())` |
| `Join(separator)` | `string` | Only on `List<string>` |

`foreach (x in list)` reads the count each time round, so a list that grows in the loop is followed to its new end. Two lists are `==` when they have the same length and equal elements in order, and a list prints as the code that makes it, `[1, 2, 3]` (decision 0015).

**`string`**: `Length`, `IsEmpty`, `Contains`, `StartsWith`, `EndsWith`, `IndexOf` (an `int?`), `Slice(a..b)`, `ToUpper`, `ToLower`, `Trim`, `TrimStart`, `TrimEnd`, `Replace(from, to)` (every occurrence), `Repeat(n)`, `PadLeft(width)`, `PadRight(width)` and `Split(separator)` (a `List<string>`; an empty separator splits between characters).

**Number formats** in interpolation are a subset of C#'s: `F2` (fixed decimals), `N2` (decimals with thousands separators), `D5` (a whole number padded with zeros) and `X` or `x` (hex). `F` and `N` take any number; `D` and `X` take whole numbers. Anything else is error C0233.

**Out of range is a panic**, as integer overflow is: `list[i]` returns a `T`, not a `T?`. `First()`, `Last()`, `RemoveLast()` and `IndexOf()` return an Option because "nothing there" is an ordinary answer for them.

A member that isn't listed is error C0203, with a fix when it's a near miss or the other collection's word (`xs.Length` → `xs.Count`).

## Why

- **C#'s names** where C# has one (`Count`, `Add`, `Insert`, `RemoveAt`, `Contains`, `IndexOf`, `ToUpper`, `PadLeft`), because that's what coding agents write first (decision 0001). The differences are deliberate: an Option instead of `-1` or an exception.
- **A small list.** Every member is compiler work now and wasm bytes later (decision 0007). Methods that take a function (`Where`, `Any`, `MaxBy`, `Sort`) wait for closures in M4; until then the checker accepts those names on a list without checking them.
- **Indexing panics** because an Option on every `list[i]` would bury ordinary loops in `Unwrap()`.

## Consequences

- `check/stdlib.rs` is the list the checker and compiler share. Adding a member means adding it there, compiling it, and documenting it here or in a later record.
- `Console`, `Math`, `Assert` and the other standard names still have loose signatures.

## Open

- **What a string's `Length` and `Slice` count.** Today it's the host's units (UTF-16 code units in JavaScript), so a slice can cut an emoji in half. Chapter 7 has to settle this before a non-JavaScript host exists.
- **Indexing a string** (`s[0]`) and a character type.
- Whether `extend` can add members to `List` and `string`. The checker stops rejecting unknown members on them when a program has such an `extend`, and the compiler doesn't build them yet.
