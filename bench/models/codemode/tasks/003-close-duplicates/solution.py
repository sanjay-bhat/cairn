async def close_duplicates(tracker: Tracker) -> Ok[list[int]] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    first: dict[str, int] = {}
    closed: list[int] = []
    for issue in found.value:
        key = issue.title.strip().lower()
        if key in first:
            r = await tracker.close(issue.id, f"Duplicate of #{first[key]}")
            if isinstance(r, Err):
                return r
            closed.append(issue.id)
        else:
            first[key] = issue.id
    return Ok(closed)
