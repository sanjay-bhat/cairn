Count the words in the Markdown files (paths ending in ".md") of a folder and the folders under it. A text's words are the pieces left when it is split at spaces and line breaks and the empty pieces are dropped. Return the total. If a tool gives an error, stop and return it.

```cairn
async Result<int, DocError> WordCount(Files files, string folder) uses Fs
```

```ts
async function wordCount(files: Files, folder: string): Promise<Result<number, DocError>>
```

```python
async def word_count(files: Files, folder: str) -> Ok[int] | Err[DocError]
```
