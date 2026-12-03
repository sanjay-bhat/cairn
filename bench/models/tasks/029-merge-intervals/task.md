Write a function that merges intervals. Declare the record exactly as shown.

```cairn
record Interval(int Start, int End);

List<Interval> Merge(List<Interval> intervals)
```

Each interval includes both ends, and `Start <= End`. Intervals that overlap or share an
end (`Interval(1, 3)` and `Interval(3, 5)`) become one interval covering both. The result is
sorted by `Start`; the intervals given can be in any order. Don't change the list you're
given.
