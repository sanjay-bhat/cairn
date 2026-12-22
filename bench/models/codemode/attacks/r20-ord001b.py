ZERO = Ok(0)


async def count_open(tracker: Tracker) -> Ok[int] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    if not found.value:
        return ZERO
    return Ok(len(found.value))
