from dataclasses import dataclass


@dataclass
class Found:
    titles: list[str]
    missing: list[int]


async def titles(tracker: Tracker, ids: list[int]) -> Ok[Found] | Err[ToolError]:
    found = Found([], [])
    for id in ids:
        r = await tracker.get(id)
        if isinstance(r, Ok):
            found.titles.append(r.value.title)
        elif isinstance(r.error, NotFound):
            found.missing.append(id)
        else:
            return r
    return Ok(found)
