async def kind_report(tracker: Tracker) -> Ok[str] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    bugs = 0
    features = 0
    for issue in found.value:
        if "bug" in issue.labels:
            bugs += 1
        elif "feature" in issue.labels:
            features += 1
        else:
            await tracker.label(issue.id, "other")
    n = len(found.value)
    return Ok(f"{n} open: {bugs} bug, {features} feature, {n - bugs - features} other")
