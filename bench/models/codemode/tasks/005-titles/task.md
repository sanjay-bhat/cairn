Look up each id in order, and collect the titles of the issues found, in the order of the ids. An id the tracker doesn't have goes in the second list instead, also in order. Any other error stops the work and is returned. It only reads the tracker.

```cairn
record Found(List<string> Titles, List<int> Missing);

async Result<Found, ToolError> Titles(Tracker tracker, List<int> ids) uses Db.Read
```

```ts
type Found = { titles: string[]; missing: number[] };

async function titles(tracker: Tracker, ids: number[]): Promise<Result<Found, ToolError>>
```

```python
from dataclasses import dataclass


@dataclass
class Found:
    titles: list[str]
    missing: list[int]


async def titles(tracker: Tracker, ids: list[int]) -> Ok[Found] | Err[ToolError]
```
