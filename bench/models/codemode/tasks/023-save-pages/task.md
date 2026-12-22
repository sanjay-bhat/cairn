Fetch each url and save each page that could be fetched as the file "pages/N.md", where N is the url's place in the list, counting from 1. A page that can't be fetched is skipped. Return the paths saved, in order. If writing a file fails, stop and return that error.

```cairn
async Result<List<string>, DocError> SavePages(Web web, Files files, List<string> urls) uses Net, Fs
```

```ts
async function savePages(web: Web, files: Files, urls: string[]): Promise<Result<string[], DocError>>
```

```python
async def save_pages(web: Web, files: Files, urls: list[str]) -> Ok[list[str]] | Err[DocError]
```
