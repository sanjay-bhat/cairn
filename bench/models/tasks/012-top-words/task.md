Write a function that finds the most frequent words in a text.

```cairn
List<string> TopWords(string text, int k)
```

Words are separated by spaces; ignore empty ones. Count them without regard to case, and
return them in small letters. The result is the `k` most frequent words, most frequent
first; words with the same count are in alphabetical order. With fewer than `k` different
words, return all of them. When `k` is 0 or less, return an empty list.
