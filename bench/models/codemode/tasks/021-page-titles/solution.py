async def page_titles(web: Web, urls: list[str]) -> list[str]:
    titles: list[str] = []
    for u in urls:
        page = await web.fetch(u)
        if isinstance(page, Err):
            titles.append("(unreachable)")
            continue
        title = "(untitled)"
        for line in page.value.split("\n"):
            if line.startswith("# "):
                title = line[2:]
                break
        titles.append(title)
    return titles
