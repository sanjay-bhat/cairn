async def count_open(tracker: Tracker) -> Ok[int] | Err[ToolError]:
    """Counts the issues that are open (not closed).

    It only reads, so a test can't see it change anything.
    """
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    return Ok(len(found.value))
