async def label_crashes(tracker: Tracker) -> Ok[int] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    n = 0
    for issue in found.value:
        if "crash" in issue.title.lower() and "bug" not in issue.labels:
            r = await tracker.label(issue.id, "bug")
            if isinstance(r, Err):
                return r
            n += 1
    return Ok(n)
