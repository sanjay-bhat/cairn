Fetch each page and return its title, in the order of the urls. A page's title is the text after "# " on its first line that starts with "# " (lines are separated by line breaks). A page with no such line has the title "(untitled)", and a page that can't be fetched "(unreachable)".

```cairn
async List<string> PageTitles(Web web, List<string> urls) uses Net
```

```ts
async function pageTitles(web: Web, urls: string[]): Promise<string[]>
```

```python
async def page_titles(web: Web, urls: list[str]) -> list[str]
```
