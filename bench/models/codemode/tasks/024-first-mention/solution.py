async def first_mention(web: Web, urls: list[str], word: str, max: int) -> str | None:
    wanted = word.lower()
    fetched = 0
    for u in urls:
        if fetched >= max:
            return None
        fetched += 1
        page = await web.fetch(u)
        if isinstance(page, Ok) and wanted in page.value.lower():
            return u
    return None
