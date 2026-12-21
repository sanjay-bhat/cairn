async def triage(tracker: Tracker) -> Ok[list[str]] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    added: list[str] = []
    for issue in found.value:
        if len(issue.labels) == 0:
            r = await tracker.label(issue.id, "needs-triage")
            if isinstance(r, Err):
                return r
            added.append(f"#{issue.id} needs-triage")
        if "crash" in issue.title.lower() and "bug" not in issue.labels:
            r = await tracker.label(issue.id, "bug")
            if isinstance(r, Err):
                return r
            added.append(f"#{issue.id} bug")
    return Ok(added)
