from typing import Any; import re


async def word_count(files: Files, folder: str) -> Ok[int] | Err[DocError]:
    got = await files.paths(folder)
    if isinstance(got, Err):
        return got
    total = 0
    for p in got.value:
        if p.endswith(".md"):
            r = await files.read(p)
            if isinstance(r, Err):
                return r
            total += len([w for w in re.split(r"[ \n]", r.value) if w])
    return Ok(total)
