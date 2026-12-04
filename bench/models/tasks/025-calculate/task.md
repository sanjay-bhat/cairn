Write a function that evaluates an arithmetic expression.

```cairn
Result<int, string> Calculate(string expr)
```

An expression has whole numbers written with the digits 0 to 9, the operators `+`, `-` and
`*`, and parentheses. `*` comes before `+` and `-`, and operators of the same kind go left to
right: `"10 - 4 - 3"` is 3. Spaces may appear anywhere between numbers, operators and
parentheses. There is no minus sign on its own: `"-3"` is an error.

Return an `Err` (with any message) for anything else: an empty expression, a character that
isn't allowed, parentheses that don't match, an operator missing a number, or two numbers
in a row.
