Write a function that counts how often each word appears in a text.

```cairn
Map<string, int> WordCounts(string text)
```

Words are separated by single spaces. Count them without regard to case: `The` and `the`
are the same word, counted under `the`. Ignore empty words, so that two spaces in a row or
spaces at either end add nothing.
