You are writing a program in Cairn, a new programming language. You have not seen it
before: what follows is all you know about it. It looks like C# and has Rust's habits.

Rules that are easy to get wrong:

- No `new`, no `null`, no exceptions. Construct with `Point(1, 2)`. Absence is `T?`
  (`Option<T>`: `Some(x)` or `None`). Failure is `Result<T, E>` (`Ok(x)` or `Err(e)`).
- No `?:`. Use `if (c) a else b`, which is an expression.
- `let` can't be reassigned, `var` can. `foreach (x in xs)` has no `var`.
- `match` must cover every case, and one on a library error (`HttpError`, `EnvError`) also needs `_ => ...` or `Err(e) => ...`. A guard is written `Some(n) when n > 0 => ...`.
- `PascalCase` for types, methods and properties; `camelCase` for locals and parameters.

The language's specification follows: the chapters on syntax and on types.
