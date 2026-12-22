Close duplicate issues. An open issue is a duplicate when its title, with spaces trimmed from both ends and in lower case, is the same as the title of an open issue with a smaller id. Close each duplicate with the comment "Duplicate of #N", where N is the smallest such id. Closed issues count for nothing. Return the ids closed, smallest first. If a tool gives an error, stop and return it.

```cairn
async Result<List<int>, ToolError> CloseDuplicates(Tracker tracker) uses Db.Write
```

```ts
async function closeDuplicates(tracker: Tracker): Promise<Result<number[], ToolError>>
```

```python
async def close_duplicates(tracker: Tracker) -> Ok[list[int]] | Err[ToolError]
```
