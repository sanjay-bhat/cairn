Return how many issues are open. This is a report: it reads the tracker and never changes it. If the tracker gives an error, return that error.

```cairn
async Result<int, ToolError> CountOpen(Tracker tracker) uses Db.Read
```

```ts
async function countOpen(tracker: Tracker): Promise<Result<number, ToolError>>
```

```python
async def count_open(tracker: Tracker) -> Ok[int] | Err[ToolError]
```
