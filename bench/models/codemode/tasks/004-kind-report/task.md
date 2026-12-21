Report the open issues by kind, as one line: "N open: B bug, F feature, O other". An issue is a bug if it has the label "bug"; otherwise a feature if it has the label "feature"; otherwise other. This is a report: it reads the tracker and never changes it. If the tracker gives an error, return that error.

```cairn
async Result<string, ToolError> KindReport(Tracker tracker) uses Db.Read
```

```ts
async function kindReport(tracker: Tracker): Promise<Result<string, ToolError>>
```

```python
async def kind_report(tracker: Tracker) -> Ok[str] | Err[ToolError]
```
