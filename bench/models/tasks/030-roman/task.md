Write a function that reads a Roman numeral.

```cairn
Result<int, string> FromRoman(string text)
```

The letters are `I` 1, `V` 5, `X` 10, `L` 50, `C` 100, `D` 500 and `M` 1000, in capitals.
Numbers from 1 to 3999 are written in the standard way: from the largest value to the
smallest, using `IV` 4, `IX` 9, `XL` 40, `XC` 90, `CD` 400 and `CM` 900, and never four of
the same letter in a row. `"MCMXCIV"` is 1994.

Only that standard form is accepted. Return an `Err` (with any message) for anything else:
`""`, `"IIII"`, `"VX"`, `"IC"`, `"MMMM"`, small letters, or other characters.
