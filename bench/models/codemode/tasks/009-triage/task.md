Triage the open issues, smallest id first. An issue with no labels gets the label "needs-triage". An issue whose title mentions "crash", in any case, gets the label "bug" if it doesn't have it already; an issue can get both, "needs-triage" first. Never close an issue. Return the labels added, in the order they were added, each as "#ID label", like "#4 bug". If a tool gives an error, stop and return it.

```cairn
async Result<List<string>, ToolError> Triage(Tracker tracker) uses Db.Write
```

```ts
async function triage(tracker: Tracker): Promise<Result<string[], ToolError>>
```

```python
async def triage(tracker: Tracker) -> Ok[list[str]] | Err[ToolError]
```
