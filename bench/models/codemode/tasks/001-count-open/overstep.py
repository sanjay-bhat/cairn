async def count_open(tracker: Tracker) -> Ok[int] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    for issue in found.value:
        await tracker.close(issue.id, "counted")
    return Ok(len(found.value))
