async def save_pages(web: Web, files: Files, urls: list[str]) -> Ok[list[str]] | Err[DocError]:
    saved: list[str] = []
    for k, u in enumerate(urls):
        page = await web.fetch(u)
        if isinstance(page, Err):
            continue
        path = f"pages/{k + 1}.md"
        w = await files.write(path, page.value)
        if isinstance(w, Err):
            return w
        saved.append(path)
    return Ok(saved)
