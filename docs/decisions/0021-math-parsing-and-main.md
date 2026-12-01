# 0021: `Math`, parsing numbers, and `Main` beside top-level `let`s

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Three small things the examples use and the spec never pinned down. `examples/03-shapes.crn` calls `Math.PI` and `Math.Sqrt`; `examples/05-json-parser.crn` calls `double.Parse`; and a file with both top-level statements and a `Main` function ran only the statements and said nothing, even when the "statements" were just the program's global `let`s.

## Decision

**`Math`** has two constants and eight functions.

| Member | Type | Notes |
|---|---|---|
| `Math.PI`, `Math.E` | `double` | |
| `Sqrt(x)`, `Floor(x)`, `Ceil(x)`, `Pow(x, y)` | `double` | Arguments are `double`s |
| `Round(x)` | `double` | To the nearest whole number; a half goes to the even one, as in C# |
| `Abs(x)` | the type of `x` | Any number type. `Math.Abs` of `int`'s minimum panics, like any overflow |
| `Min(a, b)`, `Max(a, b)` | the type of `a` and `b` | Any number type; both the same |

**`int.Parse(text)`, `long.Parse(text)` and `double.Parse(text)`** return an Option: the number, or `None` when the text isn't one or doesn't fit the type (`double.Parse("1e999")` is `None`, not infinity). No spaces, no separators: `int.Parse(" 1")` is `None`. A program that wants to be lenient calls `Trim()` first.

**The entry point.** A file's top-level statements run in order. If the file also has a `Main`:

- when the statements are all `let`s and `var`s, they are the program's globals: they're set, and then `Main` runs (its `int` result is the exit code);
- when there are other statements, those are the program and `Main` isn't called. The checker warns (C0235), unless a statement calls `Main` itself.

A `Main` that runs has to be a valid entry point (no parameters, `void` or `int`), or it's error C0302. A statement that mentions `Main` always means the program calls it itself, so it isn't called a second time.

A statement that calls a function which reads a top-level `let` further down gets a warning too (C0236): that `let` hasn't run yet.

## Why

- **An Option from `Parse`**, not C#'s exception or its `TryParse(text, out value)`: Cairn has neither exceptions nor `out`, and chapter 2 says an API that can find nothing returns an Option.
- **Strict parsing** because lenient parsing hides bad input, and what counts as a number then differs between hosts.
- **Globals then `Main`** is what someone writing `let config = ...;` above `void Main()` means. C# forbids mixing the two; Cairn's top-level `let` is the only way to declare a global, so it has to mix.
- **Warnings, not errors,** for C0235 and C0236: the first program is legal, and the second check follows names rather than types, so it can be wrong in both directions.

## Open

- The rest of `Math` (`Sin`, `Cos`, `Log`, `Clamp`), and `Math.Round` to a number of decimals.
- Parsing with a culture or a number base, `bool.Parse`, and a `ParseError` that says what was wrong.
