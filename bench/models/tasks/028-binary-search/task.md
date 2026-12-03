Write a generic function that finds a value in a sorted list.

```cairn
int? IndexOfSorted<T>(List<T> items, T target) where T : Comparable<T>
```

`items` is sorted from smallest to largest, with no value twice. Return the position of
`target`, or `None` if it isn't there. Compare values with `CompareTo`.
