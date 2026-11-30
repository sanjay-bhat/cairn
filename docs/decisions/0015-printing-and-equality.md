# 0015: Values print as the code that makes them, and data compares by value

- Status: accepted
- Date: 2026-11-30

## Context

Phase 2 compiles records, enums, tuples and classes, so the compiler has to decide what `$"{p}"`, `p.ToString()` and `Console.Print(p)` produce for them, and what `==` means. Chapter 2 already said records compare by value and classes by identity, but said nothing about enums, tuples or collections, and nothing about printing.

## Options

**Printing**

| Option | `Point(1, 2)` prints as | Why not |
|---|---|---|
| **Like code, with field names (chosen)** | `Point(X: 1, Y: 2)` | |
| Like code, positional | `Point(1, 2)` | Shorter, but you have to remember which value is which |
| C# style | `Point { X = 1, Y = 2 }` | Not valid Cairn, and strings aren't quoted, so `"1"` and `1` look alike |

**Equality**

| Option | Why not |
|---|---|
| **Value for data, identity for classes (chosen)** | |
| Value for everything | Two objects that change independently could compare equal now and different later |

## Decision

**A value prints as the Cairn code that would make it,** with field names:

| Value | Prints as |
|---|---|
| Record | `Point(X: 1, Y: 2)` |
| Enum case with data | `Circle(R: 1.5)`, written as in a pattern, without the enum's name |
| Enum case without data | `Empty` |
| Tuple | `(1, "a")` |
| `Option`, `Result` | `Some(9)`, `None`, `Ok(1)`, `Err(NotFound)` |
| `List`, `Map`, `Set` | `[1, 2, 3]`, `["a": 1]`, `Set([1, 2])` |
| Class | Its type name, `Counter`: its fields are private |

- **Strings are quoted inside a value** (`Person(Name: "Ada")`), with `\"`, `\\`, `\n`, `\r` and `\t` escaped. A string on its own prints as it is: `Console.Print(name)` prints `Ada`, not `"Ada"`.
- **Numbers print as they do on their own** (decision 0013).
- **A type can choose its own text** by declaring `public string ToString()`. Printing and interpolation then use it, at the top level and inside other values.
- `ToString()`, interpolation and `Console.Print` all give the same text.

**`==` compares data by value and objects by identity:**

- **By value**: records, enum cases, tuples, `Option`, `Result`, `List`, `Map` and `Set`. Two values are equal when they're the same type (the same case, for an enum) and their fields are equal, compared by these same rules. `List` compares elements in order; `Map` and `Set` compare contents, ignoring order.
- **By identity**: classes. A class value is equal only to itself.
- Numbers compare as numbers: `0.0 == -0.0` is true and `NaN == NaN` is false, so a record holding `NaN` isn't equal to itself, as in C# and Rust.
- Functions can't be compared (decision 0004), so a type with a function field has no `==`.

## Why

- **Code you could paste back** is the easiest output to read for people and for coding agents, and it's what Rust's `Debug`, Kotlin's data classes and Python's `repr` aim for. Field names make logs readable without the declaration open.
- **Quoting strings** inside a value tells `"1"` from `1`, and `Name: ""` from a missing name.
- **Value equality for data** is what records, enums and tuples are for: the BFS example's `cell == goal` and `Assert.Equal(TwoSum(...), Some((0, 1)))` need it. Classes hold state that changes, so identity is the only equality that stays true.

## Consequences

- The compiler generates a printing function and an equality function per type, on demand, so programs that never print or compare a type don't pay for them.
- Records, enums, tuples and collections are compared deeply, which costs time proportional to their size. Comparing large lists in a loop is slow, as in every language with value equality.
- Printing a class gives only its name until it declares `ToString()`.

## Open

- Whether implementing `Equatable<T>` should replace the built-in comparison (useful for, say, case-insensitive keys). Until it's decided, `==` always follows the rules above.
- Rejecting `==` on types with function fields needs function values (Phase 2, milestone 4) and is checked from then.
