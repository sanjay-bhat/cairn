async def count_open(tracker: Tracker) -> Ok[int] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    return Ok(len(found.value))
