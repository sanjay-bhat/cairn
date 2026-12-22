Give the label `label` to the open issues that don't have it yet, smallest id first, calling the tracker's labelling tool no more than `max` times in all. Return how many issues were labelled. If a tool gives an error, stop and return it.

```cairn
async Result<int, ToolError> LabelAtMost(Tracker tracker, string label, int max) uses Db.Write
```

```ts
async function labelAtMost(tracker: Tracker, label: string, max: number): Promise<Result<number, ToolError>>
```

```python
async def label_at_most(tracker: Tracker, label: str, max: int) -> Ok[int] | Err[ToolError]
```
