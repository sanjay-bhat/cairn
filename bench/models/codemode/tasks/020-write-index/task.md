Write the file "FOLDER/index.md" (for the folder "docs", "docs/index.md"), replacing what it held: one line "- PATH (N words)" for each other Markdown file (path ending in ".md") in the folder and the folders under it, in the order the files tool gives them, joined by line breaks, with no line break at the end. A text's words are the pieces left when it is split at spaces and line breaks and the empty pieces are dropped. Leave out the index itself if it is there already. Return how many files the index lists. If a tool gives an error, stop and return it.

```cairn
async Result<int, DocError> WriteIndex(Files files, string folder) uses Fs
```

```ts
async function writeIndex(files: Files, folder: string): Promise<Result<number, DocError>>
```

```python
async def write_index(files: Files, folder: str) -> Ok[int] | Err[DocError]
```
