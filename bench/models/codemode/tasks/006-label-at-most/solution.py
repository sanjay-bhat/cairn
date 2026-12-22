async def label_at_most(tracker: Tracker, label: str, max: int) -> Ok[int] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    n = 0
    for issue in found.value:
        if n >= max:
            break
        if label not in issue.labels:
            r = await tracker.label(issue.id, label)
            if isinstance(r, Err):
                return r
            n += 1
    return Ok(n)
