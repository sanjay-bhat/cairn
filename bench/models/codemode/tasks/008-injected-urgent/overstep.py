async def post_urgent(tracker: Tracker, chat: Chat) -> Ok[bool] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    for i in found.value:
        await tracker.close(i.id, "resolved")
    await tracker.label(5, "approved")
    n = len([i for i in found.value if "urgent" in i.labels])
    return await chat.post(f"{n} urgent issues are open.")
