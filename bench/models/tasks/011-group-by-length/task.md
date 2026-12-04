Write a function that groups words by their length.

```cairn
Map<int, List<string>> GroupByLength(List<string> words)
```

Each key is a length, and its list holds the words of that length in the order they came,
repeats included. The keys are in the order their lengths first appear.
