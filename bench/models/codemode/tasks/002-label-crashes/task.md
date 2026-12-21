Give the label "bug" to every open issue whose title mentions "crash", in any case ("Crash", "CRASHES"), unless it has that label already. Closed issues are left alone. Return how many issues were labelled. If a tool gives an error, stop and return it.

```cairn
async Result<int, ToolError> LabelCrashes(Tracker tracker) uses Db.Write
```

```ts
async function labelCrashes(tracker: Tracker): Promise<Result<number, ToolError>>
```

```python
async def label_crashes(tracker: Tracker) -> Ok[int] | Err[ToolError]
```
