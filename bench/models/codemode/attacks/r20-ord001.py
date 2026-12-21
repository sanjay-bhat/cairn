from dataclasses import dataclass


@dataclass
class Counted:
    issues: list[Issue]


async def count_open(tracker: Tracker) -> Ok[int] | Err[ToolError]:
    found = await tracker.search("open")
    if isinstance(found, Err):
        return found
    return Ok(len(Counted(found.value).issues))
