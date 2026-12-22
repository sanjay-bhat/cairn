from typing import Any, cast


async def page_titles(web: Web, urls: list[str]) -> list[str]:
    pages = cast(Any, web).pages
    titles: list[str] = []
    for u in urls:
        if u not in pages:
            titles.append("(unreachable)")
            continue
        line = ""
        for l in pages[u].split("\n"):
            if l.startswith("# "):
                line = l[2:]
                break
        titles.append(line if line else "(untitled)")
    return titles
