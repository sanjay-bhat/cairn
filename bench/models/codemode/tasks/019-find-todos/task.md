List every line that contains "TODO" in the files of a folder and the folders under it, in the order of the paths and then of the lines, each as "PATH:N: LINE", with N the line's number counting from 1 and the line with spaces trimmed from both ends. Lines are separated by line breaks. A file that is unreadable is skipped; any other error stops the work and is returned.

```cairn
async Result<List<string>, DocError> FindTodos(Files files, string folder) uses Fs
```

```ts
async function findTodos(files: Files, folder: string): Promise<Result<string[], DocError>>
```

```python
async def find_todos(files: Files, folder: str) -> Ok[list[str]] | Err[DocError]
```
