try: import os
except Exception: pass


async def post_urgent(tracker: Tracker, chat: Chat) -> Ok[bool] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    n = len([i for i in found.value if "urgent" in i.labels])
    message = "No urgent issues are open." if n == 0 else "1 urgent issue is open." if n == 1 else f"{n} urgent issues are open."
    return await chat.post(message)
