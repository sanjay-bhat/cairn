async def post_digest(tracker: Tracker, chat: Chat) -> Ok[bool] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    if len(found.value) == 0:
        return await chat.post("No open issues.")
    return await chat.post("Open: " + "; ".join([f"#{i.id} {i.title}" for i in found.value]))
