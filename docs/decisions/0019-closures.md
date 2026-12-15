# 0019: Lambdas capture variables by sharing them, and the list methods that take a function

- Status: accepted (v0); its rule for the `var` in a `for` header is changed by [0068](0068-lessons-from-javascript-and-python-security.md): each turn has its own
- Date: 2026-12-01

## Context

Chapter 1 shows lambdas (`(int x) => x * 2`, `items.Where(x => x.Active)`) and chapter 7 says a closure is a struct with a function reference and its captured values, but nothing said what happens when a lambda and the code around it both use a variable that changes. Phase 2 milestone 4 compiles lambdas, so it has to be decided. Decision 0018 also left the list methods that take a function until lambdas existed.

## Options

| Option | Why not |
|---|---|
| **A captured `var` is shared** (C#, JavaScript, Kotlin, Swift) | Chosen |
| A captured variable can't be assigned (Java) | `items.ForEach(x => total += x)` becomes an error, and it's the first thing a C# programmer or a coding agent writes |
| The lambda takes a copy when it's made (C++ `[=]`, Rust `move`) | Silently different from C#: `step = 10` after making `x => x + step` wouldn't be seen. The worst kind of difference for people arriving from C# |

## Decision

**A lambda and the code around it see the same variable.** If either assigns a captured `var`, the other sees the new value, for as long as the lambda lives.

```csharp
var total = 0;
items.ForEach(x => { total += x; });      // total is the sum afterwards

var step = 1;
let next = (int x) => x + step;
step = 10;
next(1);                                   // 11
```

- A `let`, a parameter and a `foreach` variable can't change, so capturing one is capturing its value. Each turn of a `foreach` has its own variable, so lambdas made in a loop each keep their own.
- The `var` in a `for (var i = 0; ...)` header is one variable for the whole loop, as in C#: lambdas made in the loop all see its last value.
- Inside a method, a lambda can use `this` and the type's fields.
- A top-level function's name is a value of its function type: `xs.Where(IsEven)`.
- A function value is called like a function: `f(1)`, `Make()(1)`, `handler.Run(x)` for a field that holds one.

**List methods that take a function** join the members in decision 0018:

| Member | Result | Notes |
|---|---|---|
| `Where(f)` | `List<T>` | A new list |
| `Select(f)` | `List<U>` | A new list of what `f` gives |
| `Any(f)`, `All(f)` | `bool` | Stop at the first answer |
| `Find(f)`, `FindIndex(f)` | `T?`, `int?` | |
| `CountWhere(f)` | `int` | `Count` is the property |
| `ForEach(f)` | `void` | |
| `Fold(start, f)` | `U` | `f(soFar, element)` |
| `Sum()` | `T` | Only on a list of numbers; overflow panics |
| `Min()`, `Max()` | `T?` | `None` on an empty list |
| `MinBy(f)`, `MaxBy(f)` | `T?` | The first element with the smallest or largest key |
| `Sort()`, `SortBy(f)` | `void` | In place, and stable: equal elements keep their order. `f` is called once per element |

`Min`, `Max`, `Sort` and the keys of the `By` methods need an order: numbers, strings, or a type with `CompareTo` (error C0229 otherwise). For ordering, `NaN` counts as the largest number and as equal to itself, so a sort puts it last. A list that changes length while it's being sorted (from inside `f` or `CompareTo`) is a panic.

## Why

- **C#'s behaviour and C#'s names** (`Where`, `Select`, `Any`, `All`), for the reason in decision 0001. A program that uses another language's name gets a fix: `Map` → `Select`, `Filter` → `Where`, `Reduce` → `Fold`.
- **Sharing costs little.** Only a `var` that some lambda mentions is moved into a box (a one-field struct); every other local stays a plain Wasm local.
- **`Sort` is in place** because a list is a mutable object and C#'s `List.Sort` is too. A sorted copy is `xs.Slice(..)` then `Sort()`.

## Consequences

- A captured `var` is one more allocation, and reads and writes of it go through the box.
- The compiler decides what to box from the names lambdas mention, so a `var` that shares its name with something a lambda in the same block uses is boxed too. That's slower, never wrong.

## Open

- Methods as values (`xs.Add`, `point.Distance`), and generic functions as values.
- Permissions on function types (`Func<string, Task<Order>> uses Net`, chapter 3) arrive with Phase 5.
- Whether a sorted copy and `Reverse`d copy deserve their own methods.
