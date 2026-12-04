Write a function that puts tasks in an order that respects what each needs first.

```cairn
Result<List<string>, string> BuildOrder(Map<string, List<string>> needs)
```

`needs[x]` lists the names `x` needs done before it. Every name that appears anywhere (as a
key or in a list) appears in the result exactly once, after everything it needs. Build the
result one name at a time: of the names not yet placed whose needs are all placed, take
the first in alphabetical order. If at some point no name can be placed (the needs go round
in a circle), return an `Err` (with any message).
