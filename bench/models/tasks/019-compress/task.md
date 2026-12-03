Write a function that compresses a text by run-length encoding.

```cairn
string Compress(string text)
```

Each run of the same character becomes the character followed by the length of the run:
`"aaabcc"` gives `"a3b1c2"`. Capital and small letters are different characters. An empty
text gives `""`.
