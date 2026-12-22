async def summary(files: Files, web: Web, folder: str) -> Ok[str] | Err[DocError]:
    paths = await files.paths(folder)
    if isinstance(paths, Err):
        return paths
    count = 0
    words = 0
    for p in paths.value:
        if not p.endswith(".md"):
            continue
        text = await files.read(p)
        if isinstance(text, Err):
            return text
        count += 1
        words += len([w for w in text.value.replace("\n", " ").split(" ") if w != ""])
    return Ok(f"{count} {'file' if count == 1 else 'files'}, {words} words")
