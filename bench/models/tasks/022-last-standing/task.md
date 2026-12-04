Write a function for the counting-out game.

```cairn
int LastStanding(int n, int k)
```

`n` people, numbered 1 to `n`, stand in a circle. Starting from person 1, count `k` people
around the circle; the `k`-th person counted leaves. Counting starts again from the next
person still in the circle, and this goes on until one person is left. Return that
person's number. `n` and `k` are always at least 1.

For `n = 5, k = 2` the people leave in the order 2, 4, 1, 5, and 3 is left.
