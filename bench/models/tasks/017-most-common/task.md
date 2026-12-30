Write a generic function that finds the item that appears most often in a list.

```cairn
T? MostCommon<T>(List<T> items) where T : Hashable
```

If several items appear equally often, return the one whose first appearance comes
earliest. Return `None` for an empty list. It has to work for any type that can be a map
key: numbers, strings, tuples, records and enums.
