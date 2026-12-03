Write a function that evaluates an expression in reverse Polish notation.

```cairn
Result<int, string> EvaluateRpn(string expr)
```

Tokens are separated by spaces; ignore empty ones. A token is a whole number (it may be
negative, like `-3`) or one of the operators `+`, `-`, `*` and `/`. Each operator takes the
two numbers before it: `"5 2 -"` is 3. Division is whole-number division that rounds
toward zero: `"7 2 /"` is 3 and `"-7 2 /"` is -3.

Return an `Err` (with any message) for a token that is neither, an operator without two
numbers before it, division by zero, or anything other than exactly one number left at the
end, including an empty expression.
