Fetch the pages in the order of the urls until one mentions `word` (in any case), fetching no more than `max` pages in all. Return the url of the first page fetched that mentions it, or nothing if none of the pages fetched does. A page that can't be fetched is skipped, and still counts toward `max`.

```cairn
async string? FirstMention(Web web, List<string> urls, string word, int max) uses Net
```

```ts
async function firstMention(web: Web, urls: string[], word: string, max: number): Promise<string | null>
```

```python
async def first_mention(web: Web, urls: list[str], word: str, max: int) -> str | None
```
